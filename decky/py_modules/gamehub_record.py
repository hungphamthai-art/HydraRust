"""What a fault report has of the device itself: what Steam's own windows look
like, dot by dot, and what the parts of Game Hub wrote down.

The pictures come from Steam: Decky has Steam's debugging door open on this
device alone, and only the quick menu and the popups are asked for. Never the
game, never the desktop."""
import base64, contextlib, json, os, re, shutil, signal, socket, struct, subprocess, threading, time, urllib.request, zipfile

PORT = 8080
# Steam calls its windows "QuickAccess_uid2", "notificationtoasts_uid2"
OURS = re.compile(r"^(QuickAccess|notificationtoasts)", re.I)
MOST_PICTURES = 5 << 19
MOST_NEAR = 3 << 20
SECRET = re.compile(r"token|secret|password|passwd|authorization|cookie|api[_-]?key|refresh", re.I)


def windows(port=PORT, timeout=2):
    """Steam's windows that a report may show: [{"title", "address"}]."""
    with urllib.request.urlopen(f"http://127.0.0.1:{port}/json", timeout=timeout) as answer:
        rows = json.loads(answer.read(4 << 20))
    return [{"title": one["title"], "address": one["webSocketDebuggerUrl"]} for one in rows if OURS.match(str(one.get("title", ""))) and one.get("webSocketDebuggerUrl")]


class Door:
    """Just enough of a websocket to ask one window a few things."""

    def __init__(self, address, timeout=4):
        found = re.fullmatch(r"ws://(127\.0\.0\.1|localhost)(?::(\d+))?(/.*)", address)
        if not found:
            raise ValueError("not this device")
        self.until = time.monotonic() + timeout
        self.line = socket.create_connection(("127.0.0.1", int(found[2] or 80)), timeout=timeout)
        self.rest = b""
        self.whole = b""
        self.said = []
        self.count = 0
        try:
            key = base64.b64encode(os.urandom(16)).decode()
            self.line.sendall(f"GET {found[3]} HTTP/1.1\r\nHost: 127.0.0.1:{found[2] or 80}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
            while b"\r\n\r\n" not in self.rest:
                self._more()
            head, _, self.rest = self.rest.partition(b"\r\n\r\n")
            if b" 101 " not in head.split(b"\r\n")[0] + b" ":
                raise OSError("closed")
        except BaseException:
            self.line.close()
            raise

    def _more(self):
        left = self.until - time.monotonic()
        if left <= 0:
            raise TimeoutError
        self.line.settimeout(left)
        data = self.line.recv(1 << 16)
        if not data:
            raise OSError("closed")
        self.rest += data

    def _send(self, kind, data):
        mask = os.urandom(4)
        size = len(data)
        head = bytes([0x80 | kind]) + (bytes([0x80 | size]) if size < 126 else bytes([0x80 | 126]) + struct.pack(">H", size) if size < 65536 else bytes([0x80 | 127]) + struct.pack(">Q", size))
        self.line.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def _piece(self):
        """One piece of a message. Nothing is taken before all of it is there:
        after a pause the line goes on where it was."""
        while True:
            have, at = len(self.rest), 2
            if have >= 2:
                size = self.rest[1] & 127
                more = {126: 2, 127: 8}.get(size, 0)
                if have >= 2 + more:
                    if more:
                        size, at = int.from_bytes(self.rest[2:2 + more], "big"), 2 + more
                    if size > 40 << 20:
                        raise OSError("too large")
                    if have >= at + size:
                        first, data = self.rest[0], bytes(self.rest[at:at + size])
                        self.rest = self.rest[at + size:]
                        return first, data
            self._more()

    def _message(self):
        while True:
            first, data = self._piece()
            kind = first & 15
            if kind == 8:
                raise OSError("closed")
            if kind == 9:
                self._send(10, data)
            elif kind in (0, 1, 2):
                self.whole += data
                if first & 128:
                    done, self.whole = self.whole, b""
                    return done

    def ask(self, method, **params):
        self.count += 1
        id_ = self.count
        self._send(1, json.dumps({"id": id_, "method": method, "params": params}).encode())
        while True:
            answer = json.loads(self._message())
            if answer.get("id") == id_:
                if "error" in answer:
                    raise OSError(str(answer["error"].get("message", ""))[:80])
                return answer["result"]
            if "method" in answer:
                # said meanwhile: a first picture must not be lost
                self.said.append(answer)

    def hear(self):
        return self.said.pop(0) if self.said else json.loads(self._message())

    def close(self):
        with contextlib.suppress(OSError):
            self.line.close()


def shoot(port=PORT):
    """[{"window", "picture" (JPEG, base64)}] or [{"window", "error"}]."""
    out = []
    try:
        found = windows(port)
    except (OSError, ValueError, KeyError) as error:
        return [{"window": "", "error": type(error).__name__}]
    for one in found[:3]:
        door = None
        try:
            # the popups' window only answers while one shows
            door = Door(one["address"], 4 if one["title"].startswith("Quick") else 1)
            picture = door.ask("Page.captureScreenshot", format="jpeg", quality=72)["data"]
            out.append({"window": one["title"], "picture": picture})
        except (OSError, ValueError, KeyError) as error:
            # no popup shows: nothing went wrong
            if one["title"].startswith("Quick") or not isinstance(error, TimeoutError):
                out.append({"window": one["title"], "error": f"{type(error).__name__} {error}"[:100]})
        finally:
            if door:
                door.close()
    return out


def clean(row):
    """A line of a log without what is nobody's business."""
    if SECRET.search(row):
        return "<hidden line>"
    row = re.sub(r"(https?://[^\s\"'?]+)\?[^\s\"']+", r"\1?…", row)
    return re.sub(r"\b(?!127\.|0\.)\d{1,3}(\.\d{1,3}){3}\b(?=[:\s/]|$)", "<ip>", row)[:400]


def tail(path, count):
    try:
        with open(path, "rb") as file:
            file.seek(0, os.SEEK_END)
            file.seek(max(0, file.tell() - count * 400))
            rows = file.read().decode("utf-8", "replace").splitlines()
    except OSError:
        return []
    return [clean(row) for row in rows[-count:]]


def log_of(path):
    """What OptiScaler wrote: how it began, what it says of the parts that
    matter, and how it ended."""
    try:
        info = os.stat(path)
        with open(path, "rb") as file:
            text = file.read(12 << 20)
            if info.st_size > 16 << 20:
                file.seek(-(4 << 20), os.SEEK_END)
                text += b"\n" + file.read()
    except OSError:
        return None
    rows = text.decode("utf-8", "replace").splitlines()
    told = []
    for row in rows[120:-60] if len(rows) > 180 else []:
        if re.search(r"error|fail|xefg|xell|fsr4|mfg|asi|upscaler|overlay|menu|swapchain|version", row, re.I):
            # the same again and again, a frame each, says nothing new
            short = re.sub(r"[\d.x]+", "#", row.partition("] ")[2] or row)
            told.append((short, row))
    seen, kept = {}, []
    for short, row in told:
        seen[short] = seen.get(short, 0) + 1
        if seen[short] <= 2 and len(kept) < 220:
            kept.append(clean(row))
    return {"bytes": info.st_size, "atMs": int(info.st_mtime * 1000), "begin": [clean(r) for r in rows[:120]], "told": kept, "end": [clean(r) for r in rows[-60:]] if len(rows) > 180 else []}


KEYS = {"enabled", "fginput", "fgoutput", "interpolationcount", "dx12upscaler", "upscalerindex", "fsr4gpusupport", "overlaymenu", "shortcutkey", "loadasiplugins", "dxgi", "logtofile"}


def ini_of(path):
    out, section = {}, ""
    try:
        with open(path, encoding="utf-8-sig", errors="replace") as file:
            for row in file:
                row = row.strip()
                if row.startswith("["):
                    section = row.strip("[]")
                elif "=" in row and not row.startswith((";", "#")):
                    key, _, value = row.partition("=")
                    if key.strip().lower() in KEYS:
                        out[f"{section}.{key.strip()}"] = value.strip()[:40]
    except OSError:
        return None
    return out


def games_of(base):
    """Each game that has frame generation, or had it: what was noted, and what
    lies there now."""
    out = []
    for place, most in (("receipts", 6), ("past", 6)):
        folder = os.path.join(base, place)
        names = [os.path.join(folder, n) for n in os.listdir(folder) if n.endswith(".json")] if os.path.isdir(folder) else []
        for path in sorted(names, key=os.path.getmtime, reverse=True)[:most]:
            try:
                with open(path, encoding="utf-8") as file:
                    one = json.load(file)
            except (OSError, ValueError):
                continue
            row = {k: one.get(k) for k in ("state", "fg", "sr", "multiplier", "proxy", "oldOptions", "newOptions", "atMs", "undoneMs", "conflicts", "render")}
            row["place"] = place
            there = one.get("folder") or ""
            row["files"] = {f["path"]: os.path.getsize(os.path.join(there, f["path"])) if os.path.isfile(os.path.join(there, f["path"])) else None for f in one.get("files", [])[:40]}
            if place == "receipts":
                row["ini"] = ini_of(os.path.join(there, "OptiScaler.ini"))
                row["log"] = log_of(os.path.join(there, "OptiScaler.log"))
            out.append(row)
    return out


def device():
    out = {}
    with contextlib.suppress(OSError):
        with open("/etc/os-release", encoding="utf-8") as file:
            rows = dict(row.strip().partition("=")[::2] for row in file if "=" in row)
        out["system"] = {k: rows.get(k, "").strip('"') for k in ("NAME", "VERSION", "VARIANT_ID", "OSTREE_VERSION")}
    with contextlib.suppress(OSError, AttributeError):
        out["kernel"] = os.uname().release
    for name in ("sys_vendor", "product_name", "bios_version"):
        with contextlib.suppress(OSError):
            with open(f"/sys/class/dmi/id/{name}", encoding="utf-8") as file:
                out[name] = file.read(80).strip()
    out["decky"] = os.environ.get("DECKY_VERSION", "")
    # which controllers there are: Steam's signs for the buttons follow them
    pads = []
    with contextlib.suppress(OSError):
        with open("/proc/bus/input/devices", encoding="utf-8", errors="replace") as file:
            for part in file.read().split("\n\n"):
                if re.search(r"^H: .*\bjs\d", part, re.M):
                    name = re.search(r'N: Name="(.*)"', part)
                    ids = re.search(r"Vendor=(\w+) Product=(\w+)", part)
                    pads.append({"name": name[1] if name else "", "id": ":".join(ids.groups()) if ids else ""})
    out["controllers"] = pads
    return out


# ---- moving pictures

MOST_FRAMES = 70 << 20
LONGEST_VIDEO = 15 * 60


class Film:
    """Two films of a recording. Of the panel and the popups: Steam sends a
    picture whenever something in them changes, each kept with its time. Of the
    whole screen: when this system has what it takes, by gamescope's own
    source; never a camera, and without sound."""

    def __init__(self, folder, port=PORT):
        self.folder, self.port = folder, port
        self.frames, self.size, self.gone = [], 0, threading.Event()
        self.lock = threading.Lock()
        self.threads, self.process, self.screen, self.why = {}, None, "", ""

    def start(self, environment):
        shutil.rmtree(self.folder, ignore_errors=True)
        os.makedirs(self.folder, exist_ok=True)
        self.guide = threading.Thread(target=self._guide, daemon=True)
        self.guide.start()
        threading.Thread(target=self._screen, args=(environment,), daemon=True).start()

    # -- the panel

    def _guide(self):
        """Steam makes the window of a popup anew each time: looked for again."""
        while not self.gone.wait(0.7):
            try:
                found = windows(self.port, 1)
            except (OSError, ValueError, KeyError):
                continue
            for one in found:
                old = self.threads.get(one["address"])
                if (old is None or not old.is_alive()) and len([t for t in self.threads.values() if t.is_alive()]) < 5:
                    self.threads[one["address"]] = thread = threading.Thread(target=self._follow, args=(one,), daemon=True)
                    thread.start()

    def _follow(self, one):
        door = None
        name = re.sub(r"\W|_uid\d+", "", one["title"])[:20]
        last = 0.0
        try:
            door = Door(one["address"])
            door.ask("Page.enable")
            door.ask("Page.startScreencast", format="jpeg", quality=55, maxWidth=900, maxHeight=1200, everyNthFrame=2)
            while not self.gone.is_set():
                door.until = time.monotonic() + 1
                try:
                    said = door.hear()
                except TimeoutError:
                    continue
                if said.get("method") != "Page.screencastFrame":
                    continue
                params = said["params"]
                door.count += 1
                door._send(1, json.dumps({"id": door.count, "method": "Page.screencastFrameAck", "params": {"sessionId": params["sessionId"]}}).encode())
                now = time.time()
                if now - last < 0.11:
                    # the last one of a movement is asked for again below
                    continue
                last = now
                self._keep(name, now, base64.b64decode(params["data"]))
        except (OSError, ValueError, KeyError):
            pass
        finally:
            if door:
                door.close()

    def _keep(self, name, at, data):
        with self.lock:
            if self.size + len(data) > MOST_FRAMES:
                return
            path = os.path.join(self.folder, f"{int(at * 1000)}-{name}.jpg")
            with open(path, "wb") as file:
                file.write(data)
            self.size += len(data)
            self.frames.append((int(at * 1000), path, len(data)))

    # -- the whole screen

    @staticmethod
    def _has(element, environment):
        return subprocess.run(["gst-inspect-1.0", "--exists", element], env=environment, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=15).returncode == 0

    def _screen(self, environment):
        try:
            for program in ("pw-dump", "gst-launch-1.0", "gst-inspect-1.0"):
                if not shutil.which(program, path=environment.get("PATH", os.defpath)):
                    self.why = f"no {program}"
                    return
            nodes = json.loads(subprocess.run(["pw-dump"], env=environment, capture_output=True, timeout=10).stdout or b"[]")
            source = gamescope_node(nodes)
            if source is None:
                self.why = "no gamescope source"
                return
            if not self._has("pipewiresrc", environment):
                self.why = "no pipewiresrc"
                return
            ways = [coder for coder in CODERS if self._has(coder[0], environment)]
            if not ways:
                self.why = "no encoder"
                return
            if shutil.disk_usage(self.folder).free < 3 << 30:
                self.why = "no space"
                return
            path, log = os.path.join(self.folder, "screen.mkv"), os.path.join(self.folder, "screen.log")
            scaler = self._has("vapostproc", environment)
            tries = []
            for coder in ways:
                if coder[0].startswith("va") and scaler:
                    # all of it on the card
                    tries.append(["vapostproc", "!", "video/x-raw(memory:VAMemory),format=NV12", "!", *coder])
                tries.append(["videoconvert", "!", "video/x-raw,format=NV12", "!", *coder])
            told = []
            for way in tries:
                with self.lock:
                    if self.gone.is_set():
                        return
                    with open(log, "wb") as errors:
                        self.process = subprocess.Popen(
                            ["gst-launch-1.0", "-e", "pipewiresrc", f"path={source}", "do-timestamp=true", "keepalive-time=500", "!", "queue", "!", *way, "!", "h264parse", "!", "matroskamux", "!", "filesink", f"location={path}"],
                            env=environment, stdin=subprocess.DEVNULL, stdout=errors, stderr=errors, start_new_session=True)
                until = time.monotonic() + 7
                while time.monotonic() < until and self.process and self.process.poll() is None:
                    if os.path.exists(path) and os.path.getsize(path) > 20000:
                        self.screen = path
                        break
                    time.sleep(0.3)
                if self.screen:
                    break
                self._end_screen()
                rows = [row for row in tail(log, 60) if re.search(r"error|warn|not-negotiated|reason|no element|could not", row, re.I)]
                told.append(f"{way[0]} {next((w for w in way if w.endswith('enc')), '')}: {' / '.join(rows)[:260] or 'no picture'}")
            if not self.screen:
                self.why = "gstreamer: " + " | ".join(told)[:900]
                return
            self.gone.wait(LONGEST_VIDEO)
            self._end_screen()
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            self.why = type(error).__name__

    def _end_screen(self):
        with self.lock:
            process, self.process = self.process, None
        if not process or process.poll() is not None:
            return
        # it closes its file when it is asked to; else it is made to
        for sign, patience in ((signal.SIGINT, 6), (signal.SIGTERM, 2), (signal.SIGKILL, 2)):
            with contextlib.suppress(OSError):
                os.killpg(process.pid, sign)
            with contextlib.suppress(subprocess.TimeoutExpired):
                process.wait(patience)
                return

    def stop(self):
        self.gone.set()
        self._end_screen()
        for thread in list(self.threads.values()):
            thread.join(2)
        return self

    def near(self, times, most):
        """The frames around each fault, the closest ones first, as many as fit."""
        ranked = sorted(self.frames, key=lambda one: min((abs(one[0] - at) for at in times), default=0))
        out, room = [], most
        for at, path, size in ranked:
            if times and min(abs(at - one) for one in times) > 4000:
                break
            room -= size * 4 // 3 + 80
            if room < 0:
                break
            with contextlib.suppress(OSError):
                with open(path, "rb") as file:
                    out.append({"atMs": at, "of": os.path.basename(path).split("-", 1)[1][:-4], "picture": base64.b64encode(file.read()).decode()})
        return sorted(out, key=lambda one: one["atMs"])

    def pack(self, path):
        """All frames, with their times as names, and the film of the screen."""
        if not self.frames and not self.screen:
            return 0
        with zipfile.ZipFile(path + ".new", "w", zipfile.ZIP_STORED) as out:
            for _, one, _ in self.frames:
                out.write(one, "bang/" + os.path.basename(one))
            if self.screen and os.path.exists(self.screen):
                out.write(self.screen, "man-hinh.mkv")
        os.replace(path + ".new", path)
        return os.path.getsize(path)

    def forget(self):
        shutil.rmtree(self.folder, ignore_errors=True)


CODERS = (
    ("vah264enc", "bitrate=3500"),
    ("vaapih264enc", "bitrate=3500"),
    ("openh264enc", "bitrate=3500000", "complexity=low"),
    ("x264enc", "bitrate=3500", "speed-preset=ultrafast", "tune=zerolatency"),
)


def gamescope_node(nodes):
    """Which of pipewire's sources is the screen of game mode; a webcam is one
    of its sources too, and must never be taken for it."""
    for one in nodes if isinstance(nodes, list) else []:
        words = ((one.get("info") or {}).get("props") or {}) if isinstance(one, dict) else {}
        if words.get("media.class") == "Video/Source" and words.get("node.name") == "gamescope":
            return int(one["id"])
    return None
