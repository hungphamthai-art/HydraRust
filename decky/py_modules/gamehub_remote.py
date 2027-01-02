"""The PC that is paired in Moonlight: whether it answers and by which way,
waking it, and what Steam is to run for a stream. Moonlight and Sunshine do
the streaming; nothing of theirs is changed here, and Moonlight's own key is
never read.

What this relies on was read in their sources: moonlight-qt f84445e (the
`stream`, `quit`, `pair` and `list` actions, where the hosts are kept) and
Sunshine 2659 (what /serverinfo says)."""
import contextlib
import csv
import glob
import hashlib
import io
import ipaddress
import json
import os
import re
import shlex
import shutil
import socket
import ssl
import subprocess
import time
import urllib.request

APP = "com.moonlight_stream.Moonlight"
CONF = "Moonlight Game Streaming Project/Moonlight.conf"
HTTP_PORT = 47989
WAIT = 2.5
SHORTCUT = "Game Hub: Remote PC"


MOON = "Moonlight-6.2.0-x86_64.AppImage"
MOON_HASH = "787b0dcbd42ae90620e76fb8d77d7c441ba6473a91c2d7fc3a0fc2466f992437"

def bundled_client(path, folder):
    """Prefer the packaged executable. Restore its execute bit via a private copy if needed."""
    import tempfile
    with open(path,"rb") as f:
        if hashlib.file_digest(f,"sha256").hexdigest()!=MOON_HASH:
            return None
    if os.access(path,os.X_OK):
        return path
    os.makedirs(folder,mode=0o700,exist_ok=True)
    target=os.path.join(folder,MOON)
    with tempfile.NamedTemporaryFile(dir=folder,delete=False) as tmp:
        name=tmp.name
    try:
        shutil.copyfile(path,name)
        os.chmod(name,0o700)
        os.replace(name,target)
        return target
    finally:
        with contextlib.suppress(FileNotFoundError):
            os.unlink(name)

def clients(home):
    """Every Moonlight there is here, with where it keeps its hosts."""
    out = []
    for root in ("/var/lib/flatpak", os.path.join(home, ".local/share/flatpak")):
        if os.path.isdir(os.path.join(root, "app", APP)):
            out.append({"kind": "flatpak", "run": ["/usr/bin/flatpak", "run", APP], "conf": os.path.join(home, ".var/app", APP, "config", CONF)})
            break
    own = os.path.join(home, ".config", CONF)
    for name in ("moonlight", "moonlight-qt"):
        path = shutil.which(name)
        if path:
            out.append({"kind": "system", "run": [path], "conf": own})
            break
    for path in sorted(sum((glob.glob(os.path.join(home, folder, "[Mm]oonlight*.AppImage")) for folder in ("Applications", "AppImages", "Downloads", ".local/bin")), [])):
        if os.access(path, os.X_OK):
            out.append({"kind": "appimage", "run": [path], "conf": own})
            break
    return out


def _plain(value):
    """A value of QSettings' own text form, as bytes."""
    value = value.strip()
    if len(value) > 1 and value[0] == value[-1] == '"':
        value = value[1:-1]
    out, at = bytearray(), 0
    short = {"n": 10, "r": 13, "t": 9, "a": 7, "b": 8, "f": 12, "v": 11, "0": 0, '"': 34, "\\": 92, "'": 39, "?": 63}
    while at < len(value):
        one = value[at]
        if one != "\\" or at + 1 >= len(value):
            out += one.encode()
            at += 1
            continue
        after = value[at + 1]
        if after == "x":
            digits = re.match(r"[0-9a-fA-F]+", value[at + 2:])
            if digits:
                number = int(digits[0], 16)
                out += bytes([number]) if number < 256 and "@ByteArray(" in value else chr(number).encode()
                at += 2 + len(digits[0])
                continue
        if after in short:
            out.append(short[after])
        at += 2
    if out.startswith(b"@ByteArray(") and out.endswith(b")"):
        return bytes(out[11:-1])
    return b"" if out.startswith(b"@Invalid") else bytes(out)


def hosts(conf):
    """The paired PCs, from Moonlight's file. Only its list of hosts is taken:
    its own certificate and key stay where they are."""
    try:
        with open(conf, encoding="utf-8", errors="replace") as file:
            text = file.read(8 << 20)
    except OSError:
        return []
    found, inside = {}, False
    for line in text.splitlines():
        if line.startswith("["):
            inside = line.strip() == "[hosts]"
            continue
        key, equals, value = line.partition("=")
        parts = re.split(r"[\\/]", key)
        if not inside or not equals or not parts[0].isdigit():
            continue
        one = found.setdefault(int(parts[0]), {"apps": {}})
        if len(parts) == 2:
            one[parts[1]] = _plain(value)
        elif len(parts) == 4 and parts[1] == "apps" and parts[2].isdigit():
            one["apps"].setdefault(int(parts[2]), {})[parts[3]] = _plain(value)
    out = []
    word = lambda one, name: one.get(name, b"").decode("utf-8", "replace")
    for _, one in sorted(found.items()):
        uuid, mac = word(one, "uuid"), one.get("mac", b"")
        if not uuid:
            continue
        places = []
        for name in ("local", "manual", "remote"):
            address, port = word(one, name + "address"), word(one, name + "port")
            if address and [address, int(port or HTTP_PORT)] not in places:
                places.append([address, int(port or HTTP_PORT)])
        apps = [{"id": int(word(app, "id") or 0), "name": word(app, "name")} for _, app in sorted(one["apps"].items()) if word(app, "name") and word(app, "hidden") != "true"]
        out.append({"uuid": uuid, "name": word(one, "hostname") or "PC", "mac": mac.hex(":") if len(mac) == 6 and any(mac) else "", "places": places, "manual": word(one, "manualaddress"), "cert": word(one, "srvcert"), "paired": bool(one.get("srvcert")), "apps": apps})
    return out


def _tag(text, name):
    found = re.search(rf"<{name}>([^<]*)</{name}>", text)
    return found[1] if found else ""


def ask(address, port, uuid):
    """What the PC at this address says of itself; None: nothing, or another
    PC. The uuid alone proves nothing: see `same`."""
    host = f"[{address}]" if ":" in address else address
    began = time.monotonic()
    try:
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        with opener.open(f"http://{host}:{port}/serverinfo", timeout=WAIT) as answer:
            text = answer.read(65536).decode("utf-8", "replace")
    except (OSError, ValueError):
        return None
    if _tag(text, "uniqueid").lower() != uuid.lower():
        return {"other": True}
    number = lambda name: int(_tag(text, name)) if _tag(text, name).isdigit() else 0
    return {"ms": round((time.monotonic() - began) * 1000), "busy": _tag(text, "state").endswith("_BUSY"), "app": number("currentgame"), "https": number("HttpsPort") or port - 5, "codecs": number("ServerCodecModeSupport"), "version": _tag(text, "appversion")}


def same(address, port, pem):
    """Whether it has the very certificate Moonlight was paired with. Only a
    PC that holds its key gets through the handshake. None: can't be told."""
    if "BEGIN CERTIFICATE" not in pem:
        return None
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    try:
        wanted = hashlib.sha256(ssl.PEM_cert_to_DER_cert(pem[pem.index("-----BEGIN"):pem.index("-----END") + 25])).digest()
        with socket.create_connection((address, port), timeout=WAIT) as raw, context.wrap_socket(raw) as line:
            shown = line.getpeercert(binary_form=True)
        return bool(shown) and hashlib.sha256(shown).digest() == wanted
    except (OSError, ValueError):
        return None


def tailscale(run=subprocess.run):
    """Tailscale's own words on the devices of this network; None: not here."""
    path = shutil.which("tailscale") or next((one for one in ("/usr/bin/tailscale", "/usr/sbin/tailscale") if os.access(one, os.X_OK)), None)
    if not path:
        return None
    try:
        said = json.loads(run([path, "status", "--json"], capture_output=True, text=True, timeout=8).stdout or "{}")
    except (OSError, ValueError, subprocess.SubprocessError):
        return {"on": False, "peers": []}
    peers = [{"name": one.get("HostName") or "", "dns": (one.get("DNSName") or "").split(".")[0], "ips": [ip for ip in one.get("TailscaleIPs") or [] if ":" not in ip], "online": bool(one.get("Online")), "direct": one.get("CurAddr") or "", "relay": one.get("Relay") or ""} for one in (said.get("Peer") or {}).values()]
    return {"on": said.get("BackendState") == "Running", "peers": peers}


def peer_of(host, net):
    """The device of the tailnet this PC can be: by an address Moonlight has
    for it, else by its name. Whether it is the PC is asked of it afterwards."""
    known = {address for address, _ in host["places"]}
    peers = (net or {}).get("peers") or []
    clean = lambda name: re.sub(r"[^a-z0-9]", "", name.lower())
    return next((one for one in peers if known & set(one["ips"])), None) or next((one for one in peers if clean(host["name"]) and clean(host["name"]) in (clean(one["name"]), clean(one["dns"]))), None)


def _is_tail(address):
    with contextlib.suppress(ValueError):
        return ipaddress.ip_address(address) in ipaddress.ip_network("100.64.0.0/10")
    return False


def kind(address):
    low = address.lower().rstrip(".")
    if low.endswith(".ts.net"):
        return "tailscale"
    # a name without a dot, or of this very network
    if re.search("[g-z]", low) and ("." not in low or low.endswith((".local", ".lan", ".home"))):
        return "lan"
    return "tailscale" if _is_tail(address) else "lan" if _is_home(address) else "internet"


def _is_home(address):
    with contextlib.suppress(ValueError):
        one = ipaddress.ip_address(address)
        return one.is_private and not _is_tail(address)
    return False


def ways(host, net, want="auto"):
    """The addresses to try, home first. Only what Moonlight or Tailscale
    knows: no network is searched."""
    out = [{"way": kind(address), "address": address, "port": port} for address, port in host["places"]]
    peer = peer_of(host, net)
    if peer and net["on"]:
        port = host["places"][0][1] if host["places"] else HTTP_PORT
        out += [{"way": "tailscale", "address": ip, "port": port, "new": True} for ip in peer["ips"] if all(one["address"] != ip for one in out)]
    out.sort(key=lambda one: one["way"] != "lan")
    # an address of the open internet is Moonlight's own business
    return [one for one in out if one["way"] != "internet" and want in ("auto", one["way"])]


def look(host, net, want="auto"):
    """How the PC is now. That it doesn't answer is all that is known then:
    it may be off, asleep, or behind a wall."""
    tried = []
    for one in ways(host, net, want):
        said = ask(one["address"], one["port"], host["uuid"])
        if not said or said.get("other"):
            tried.append({"way": one["way"], "why": "other" if said else "silent"})
            continue
        proof = same(one["address"], said["https"], host["cert"])
        if proof is False:
            # it has the number of the PC and not its certificate
            tried.append({"way": one["way"], "why": "false"})
            continue
        peer = peer_of(host, net) if one["way"] == "tailscale" else None
        name = next((app["name"] for app in host["apps"] if app["id"] == said["app"]), "") if said["busy"] else ""
        return {"online": True, **one, **said, "proven": proof is True, "running": name, "relay": (peer["relay"] if peer and not peer["direct"] else ""), "direct": bool(peer and peer["direct"]), "tried": tried}
    return {"online": False, "tried": tried}


def nets(run=subprocess.run):
    """This device's own networks, each with its broadcast address."""
    out = []
    with contextlib.suppress(OSError, ValueError, subprocess.SubprocessError):
        for link in json.loads(run(["ip", "-j", "-4", "addr"], capture_output=True, text=True, timeout=5).stdout or "[]"):
            for one in link.get("addr_info") or []:
                if "broadcast" in one and not _is_tail(one.get("local", "")):
                    out.append(ipaddress.ip_interface(f"{one['local']}/{one['prefixlen']}").network)
    return out


def wake(host, own=None, send=None):
    """Asks the PC's network card to start it. That only works from the
    network it is in."""
    if not host["mac"]:
        return {"error": "no-mac"}
    own = nets() if own is None else own
    home = [address for address, _ in host["places"] if _is_home(address)]
    near = [net for net in own for address in home if ":" not in address and ipaddress.ip_address(address) in net]
    if not near:
        return {"error": "not-home"}
    packet = b"\xff" * 6 + bytes.fromhex(host["mac"].replace(":", "")) * 16
    targets = ["255.255.255.255", *{str(net.broadcast_address) for net in near}, *home]
    sent = 0
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as line:
        line.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
        for target in targets:
            # the usual one, and the one Moonlight sends to as well
            for port in (9, 47009):
                with contextlib.suppress(OSError):
                    (send or line.sendto)(packet, (target, port))
                    sent += 1
    return {"sent": sent} if sent else {"error": "not-sent"}


PROFILES = {
    "picture": {"fps": 60, "bitrate": 50000, "vsync": True, "pacing": True},
    "even": {"fps": 60, "bitrate": 30000, "vsync": True, "pacing": False},
    "fast": {"fps": 120, "bitrate": 40000, "vsync": False, "pacing": False},
    "saving": {"fps": 60, "bitrate": 8000, "vsync": True, "pacing": False},
}
SIZES = ("1280x720", "1600x900", "1920x1080", "2560x1440", "3840x2160")
CODECS = ("auto", "AV1", "HEVC", "H.264")


def for_network(wish,found):
    if wish.get("adaptive") is not True:
        return wish
    limit=wish.get("bitrate") or PROFILES.get(wish.get("profile"),PROFILES["even"])["bitrate"]
    if type(limit) is not int or not 1000<=limit<=150000:
        limit=30000
    delay=found.get("ms") or 0
    cap=8000 if delay>=100 else 15000 if delay>=50 or found.get("way")=="tailscale" else 30000 if delay>=25 else limit
    return {**wish,"bitrate":min(limit,cap)}

def words(where, app, wish):
    """What Moonlight is told: only options its own parser knows. `where`
    None: nothing, it opens as it is, to pair a PC."""
    if where is None:
        return []
    base = PROFILES.get(wish.get("profile"), PROFILES["even"])
    size = wish.get("size") if wish.get("size") in SIZES else base.get("size", "1920x1080")
    fps = wish.get("fps") if wish.get("fps") in (30, 60, 90, 120) else base["fps"]
    bitrate = wish.get("bitrate") if isinstance(wish.get("bitrate"), int) and 1000 <= wish["bitrate"] <= 150000 else base["bitrate"]
    codec = wish.get("codec") if wish.get("codec") in CODECS else "auto"
    return [
        "stream", where, app, "--resolution", size, "--fps", str(fps), "--bitrate", str(bitrate), "--video-codec", codec,
        "--display-mode", "fullscreen",
        # the game goes on when the stream ends, whatever Moonlight was set to
        "--no-quit-after",
        # Sunshine only changes the PC's screen, and back, when this is on
        "--no-game-optimization" if wish.get("wide") else "--game-optimization",
        "--audio-on-host" if wish.get("audio") == "pc" else "--no-audio-on-host",
        "--vsync" if base["vsync"] else "--no-vsync",
        "--frame-pacing" if base["pacing"] else "--no-frame-pacing",
        "--keep-awake",
        "--performance-overlay" if wish.get("overlay") else "--no-performance-overlay",
    ]


def script(folder, run, told):
    """A file for Steam to start: only what Steam starts gets the screen. What
    Moonlight says goes beside it, to be read when the stream is over."""
    os.makedirs(folder, exist_ok=True)
    path, log = os.path.join(folder, "stream.sh"), os.path.join(folder, "stream.log")
    text = f"#!/bin/sh\n# made by Game Hub for the next stream\nexec {shlex.join([*run, *told])} 2>{shlex.quote(log)}\n"
    with open(path + ".new", "w", encoding="utf-8") as file:
        file.write(text)
    os.chmod(path + ".new", 0o700)
    os.replace(path + ".new", path)
    with contextlib.suppress(OSError):
        os.remove(log)
    return path


def after(folder):
    """What Moonlight measured in the last stream. What it didn't say is left
    out; a round trip of the network isn't the time from a button to the picture."""
    try:
        path = os.path.join(folder, "stream.log")
        with open(path, encoding="utf-8", errors="replace") as file:
            file.seek(max(0, os.path.getsize(path) - 400_000))
            text = file.read()
        at = os.path.getmtime(path)
    except OSError:
        return {}
    whole = text.rsplit("Global video stats", 1)[-1] if "Global video stats" in text else ""
    out = {"atMs": int(at * 1000)}
    for key, name in (("fps", r"Incoming frame rate from network: ([\d.]+)"), ("shown", r"Rendering frame rate: ([\d.]+)"), ("lost", r"Frames dropped by your network connection: ([\d.]+)"), ("jitter", r"Frames dropped due to network jitter: ([\d.]+)"), ("network", r"Average network latency: ([\d.]+)"), ("decode", r"Average decoding time: ([\d.]+)")):
        found = re.search(name, whole)
        if found:
            out[key] = float(found[1])
    codec = re.search(r"Video stream: (\d+x\d+) [\d.]+ FPS \(Codec: ([^)]+)\)", whole)
    if codec:
        out["size"], out["codec"] = codec[1], codec[2]
    out["picture"] = "Received first video packet" in text
    out["sound"] = "Received first audio packet" in text
    # which of the PC's addresses it took: only what kind of way that is
    place = re.findall(r'" is now (?:online )?at "\[?([0-9a-fA-F.:]+?)\]?:\d+"', text)
    if place:
        out["way"] = kind(place[-1])
    lost = re.findall(r"Connection terminated: (-?\d+)", text)
    # 0: the PC ended it, as when its game was closed
    if lost and lost[-1] != "0":
        out["fault"] = f"lost {lost[-1]}"
    elif not out["picture"]:
        said = re.findall(r"(?:Failed to|Unknown option|Unable to)[^\n]{0,80}", text)
        if said:
            out["fault"] = re.sub(r"\d{1,3}(?:\.\d{1,3}){3}", "<ip>", said[-1].strip())
    return out


def apps(run, uuid, env):
    """Asks the PC, through Moonlight, what it offers. Opens no window."""
    told = [*run[:2], "--env=QT_QPA_PLATFORM=offscreen", *run[2:]] if run[0].endswith("flatpak") else run
    try:
        done = subprocess.run([*told, "list", uuid, "--csv"], capture_output=True, text=True, timeout=40, env={**env, "QT_QPA_PLATFORM": "xcb" if "--appimage-extract-and-run" in run else "offscreen"})
    except (OSError, subprocess.SubprocessError) as error:
        return {"error": type(error).__name__}
    rows = list(csv.reader(io.StringIO(done.stdout), skipinitialspace=True))
    start = next((n for n, row in enumerate(rows) if row[:2] == ["Name", "ID"]), None)
    if done.returncode or start is None:
        return {"error": "list"}
    return {"apps": [{"id": int(row[1]), "name": row[0]} for row in rows[start + 1:] if len(row) > 4 and row[1].isdigit() and row[4] != "true"]}


class Remote:
    """One of these for the plugin: what is known of each PC, kept in a file of
    its own. No address, no number of a card and no key ever leaves it."""

    def __init__(self, home, env):
        self.home, self.env = home, env
        self.bundled = None
        self.file = os.path.join(home, ".config/gamehub/remote.json")
        self.folder = os.path.join(home, ".local/share/gamehub/remote")
        self.net, self.net_at = None, 0.0

    def kept(self):
        try:
            with open(self.file, encoding="utf-8") as file:
                out = json.load(file)
            return out if isinstance(out, dict) else {}
        except (OSError, ValueError):
            return {}

    def keep(self, uuid, **new):
        all_ = self.kept()
        one = all_.setdefault(uuid, {})
        one.update(new)
        os.makedirs(os.path.dirname(self.file), exist_ok=True)
        with open(self.file + ".new", "w", encoding="utf-8") as file:
            json.dump(all_, file, ensure_ascii=False, indent=1)
        os.chmod(self.file + ".new", 0o600)
        os.replace(self.file + ".new", self.file)
        return one

    def client(self):
        """The Moonlight that has a PC, else the first one there is."""
        found = clients(self.home)
        if self.bundled and os.access(self.bundled, os.X_OK):
            # Keep existing paired clients and put the bundled copy before arbitrary downloads.
            index = next((i for i,c in enumerate(found) if c["kind"]=="appimage"),len(found))
            found.insert(index,{"kind":"bundled","run":["/usr/bin/env","QT_QPA_PLATFORM=xcb",self.bundled,"--appimage-extract-and-run"],"conf":os.path.join(self.home,".config",CONF)})
        return next((one for one in found if hosts(one["conf"])), found[0] if found else None)

    def host(self, uuid):
        client = self.client()
        host = next((one for one in hosts(client["conf"]) if one["uuid"] == uuid), None) if client else None
        if not host:
            raise LookupError("no-pc")
        return client, host

    def tail(self, fresh=False):
        if fresh or time.monotonic() - self.net_at > 20 or not self.net_at:
            self.net, self.net_at = tailscale(), time.monotonic()
        return self.net

    def _shown(self, host, client):
        kept = self.kept().get(host["uuid"], {})
        apps_ = kept.get("apps") or host["apps"]
        at = kept.get("appsMs")
        if not at:
            with contextlib.suppress(OSError):
                at = int(os.path.getmtime(client["conf"]) * 1000)
        peer = peer_of(host, self.net)
        return {
            "uuid": host["uuid"], "name": host["name"], "paired": host["paired"], "apps": apps_, "appsMs": at or 0,
            "canWake": bool(host["mac"]), "tail": {"online": peer["online"]} if peer else None,
            "ways": sorted({one["way"] for one in ways(host, self.net)}),
            "wish": kept.get("wish") or {}, "games": kept.get("games") or {}, "recent": kept.get("recent") or [],
            "woke": kept.get("woke") or {}, "seen": kept.get("seen") or {},
        }

    def state(self):
        client = self.client()
        net = self.tail()
        return {
            "client": client["kind"] if client else None, "tailscale": None if net is None else bool(net["on"]),
            "hosts": [self._shown(one, client) for one in hosts(client["conf"])] if client else [], "last": after(self.folder),
        }

    def look(self, uuid):
        client, host = self.host(uuid)
        want = (self.kept().get(uuid, {}).get("wish") or {}).get("way", "auto")
        found = look(host, self.tail(fresh=True), want)
        if found["online"]:
            self.keep(uuid, seen={"atMs": int(time.time() * 1000), "way": found["way"]})
            # one that asks for an address Moonlight doesn't know yet
            found["unknown"] = bool(found.pop("new", False))
        peer = peer_of(host, self.net)
        found["tail"] = bool(peer and peer["online"])
        found.pop("address", None), found.pop("port", None), found.pop("https", None)
        return found

    def refresh(self, uuid):
        client, host = self.host(uuid)
        found = apps(client["run"], host["uuid"], self.env)
        if not found.get("error"):
            self.keep(uuid, apps=found["apps"], appsMs=int(time.time() * 1000))
        return found

    def wake(self, uuid):
        _, host = self.host(uuid)
        return wake(host)

    def woke(self, uuid, seconds):
        kept = self.kept().get(uuid, {}).get("woke") or {}
        self.keep(uuid, woke={**kept, "lan": {"atMs": int(time.time() * 1000), "seconds": int(seconds)}})

    def choose(self, uuid, wish, app=None):
        """`app`: only for this game; an empty wish takes its own away."""
        self.host(uuid)
        clean = {k: v for k, v in wish.items() if k in ("profile", "size", "fps", "bitrate", "codec", "wide", "audio", "overlay", "way", "away", "adaptive") and isinstance(v, (str, int, bool))}
        if app is None:
            self.keep(uuid, wish=clean)
        else:
            games = self.kept().get(uuid, {}).get("games") or {}
            games.pop(str(app), None)
            if clean:
                games[str(app)] = clean
            self.keep(uuid, games=games)

    def prepare(self, uuid, app, add=False):
        """Everything is looked at once more, then the file Steam starts is
        written. Nothing is started here."""
        client, host = self.host(uuid)
        kept = self.kept().get(uuid, {})
        wish = {**(kept.get("wish") or {}), **((kept.get("games") or {}).get(str(app)) or {})}
        known = kept.get("apps") or host["apps"]
        one = next((one for one in known if one["id"] == app), None)
        if not one:
            return {"error": "no-app"}
        found = look(host, self.tail(fresh=True), wish.get("way", "auto"))
        if not found["online"]:
            return {"error": "silent"}
        if found["busy"] and found["app"] != app:
            return {"error": "busy", "running": found["running"]}
        own = (kept.get("games") or {}).get(str(app)) or {}
        if found["way"] == "tailscale" and wish.get("away") in PROFILES and not own:
            # another way, another picture: its numbers go with the kind
            wish = {**{k: v for k, v in wish.items() if k not in ("size", "fps", "bitrate")}, "profile": wish["away"]}
        where = host["uuid"]
        if found.get("new"):
            # Moonlight puts it down as the address the user gave
            if host["manual"]:
                return {"error": "has-address"}
            if not add:
                return {"error": "new-address"}
            where = f"{found['address']}:{found['port']}"
        told = words(where, one["name"], for_network(wish,found))
        self.keep(uuid, recent=[app, *[n for n in kept.get("recent") or [] if n != app]][:8])
        return {"program": script(self.folder, client["run"], told), "name": one["name"], "way": found["way"]}

    def prepare_quit(self, uuid):
        client, host = self.host(uuid)
        if not look(host, self.tail(), "auto")["online"]:
            return {"error": "silent"}
        return {"program": script(self.folder, client["run"], ["quit", host["uuid"]])}

    def prepare_open(self):
        client = self.client()
        return {"program": script(self.folder, client["run"], [])} if client else {"error": "no-client"}

    def places(self, uuid):
        """[(way, address)] of the PC, home first, as the user set it."""
        _, host = self.host(uuid)
        want = (self.kept().get(uuid, {}).get("wish") or {}).get("way", "auto")
        return [(one["way"], one["address"]) for one in ways(host, self.tail(), want)]

    def last(self):
        return after(self.folder)
