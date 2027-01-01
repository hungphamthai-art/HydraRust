"""The Game Hub that runs on the PC: met once with six digits, then known by
its certificate. Everything goes over one encrypted line, home first, then
Tailscale. It can ask for what the PC lets this device do, and nothing else."""
import contextlib
import hashlib
import hmac
import http.client
import json
import os
import secrets
import socket
import ssl
import time

PORT = 48123
PART = 2 << 20


class PcError(Exception):
    """What went wrong, as a word the page has a sentence for."""


def digits(ours, theirs, device, pc):
    """The same sum as at the PC: see pair.rs there."""
    whole = hashlib.sha256(b"gamehub pair 1" + ours + theirs + device.encode() + pc.encode()).digest()
    return f"{int.from_bytes(whole[:8], 'big') % 1_000_000:06d}"


class Line(http.client.HTTPConnection):
    """`pin`: the print of the PC's certificate. None: nobody is known yet,
    and only the first meeting may go over such a line."""

    def __init__(self, address, pin, folder, seconds):
        super().__init__(address, PORT, timeout=seconds)
        self.pin, self.folder = pin, folder

    def connect(self):
        raw = socket.create_connection((self.host, self.port), timeout=min(self.timeout, 4))
        try:
            context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
            context.minimum_version = ssl.TLSVersion.TLSv1_3
            # no authority knows either of them: the print is compared instead
            context.check_hostname = False
            context.verify_mode = ssl.CERT_NONE
            context.load_cert_chain(os.path.join(self.folder, "device.crt"), os.path.join(self.folder, "device.key"))
            self.sock = context.wrap_socket(raw)
            self.seen = hashlib.sha256(self.sock.getpeercert(binary_form=True) or b"").hexdigest()
            if self.pin is not None and not hmac.compare_digest(self.seen, self.pin):
                raise PcError("other-pc")
            self.sock.settimeout(self.timeout)
        except BaseException:
            raw.close()
            raise


class Pc:
    """All of it for the plugin. `places(uuid)`: the addresses of that PC,
    nearest first, as [(way, address)]."""

    def __init__(self, home, places, make_key):
        self.folder = os.path.join(home, ".config/gamehub/pc")
        self.places, self.make_key = places, make_key
        self.near = {}
        self.meeting = None
        self.moving = {}

    # ---- who is known

    def _file(self):
        return os.path.join(self.folder, "known.json")

    def known(self):
        try:
            with open(self._file(), encoding="utf-8") as file:
                out = json.load(file)
            return out if isinstance(out, dict) else {}
        except (OSError, ValueError):
            return {}

    def _keep(self, all_):
        os.makedirs(self.folder, mode=0o700, exist_ok=True)
        with open(self._file() + ".new", "w", encoding="utf-8") as file:
            json.dump(all_, file)
        os.chmod(self._file() + ".new", 0o600)
        os.replace(self._file() + ".new", self._file())

    def own(self):
        """The print of this device's own certificate."""
        path = os.path.join(self.folder, "device.crt")
        if not os.path.exists(path):
            os.makedirs(self.folder, mode=0o700, exist_ok=True)
            # half of one is none
            with contextlib.suppress(OSError):
                os.remove(os.path.join(self.folder, "device.key"))
            self.make_key(self.folder)
        with open(path, encoding="ascii") as file:
            return hashlib.sha256(ssl.PEM_cert_to_DER_cert(file.read())).hexdigest()

    # ---- asking

    def _talk(self, address, pin, what, body, seconds=8, raw=None, heads=None):
        line = Line(address, pin, self.folder, seconds)
        try:
            data = raw if raw is not None else json.dumps(body or {}).encode()
            line.request("POST", "/v1/" + what, data, {"Content-Type": "application/json", **(heads or {})})
            answer = line.getresponse()
            kind, data = answer.getheader("Content-Type", ""), answer.read(16 << 20)
            if kind.startswith("application/octet-stream"):
                return data
            out = json.loads(data)
            if out.get("error"):
                raise PcError(str(out["error"]))
            return out
        finally:
            line.close()

    def ask(self, uuid, what, body=None, **more):
        """Asks the PC by the way that answered last, else by each in turn. A
        thing that was done is never sent twice: only when no line came to be
        is another way tried."""
        pin = (self.known().get(uuid) or {}).get("pin")
        if not pin:
            raise PcError("not-paired")
        places = self.places(uuid)
        last = self.near.get(uuid)
        places.sort(key=lambda one: one != last)
        trouble = "silent"
        for one in places:
            line = Line(one[1], pin, self.folder, 3)
            try:
                line.connect()
            except PcError as error:
                trouble = str(error)
                continue
            except (OSError, ValueError):
                continue
            finally:
                line.close()
            self.near[uuid] = one
            try:
                return self._talk(one[1], pin, what, body, **more)
            except PcError as error:
                if str(error) == "not-paired":
                    # the PC's user took it away
                    all_ = self.known()
                    all_.pop(uuid, None)
                    self._keep(all_)
                raise
            except (OSError, ValueError, http.client.HTTPException):
                self.near.pop(uuid, None)
                raise PcError("line-broke") from None
        raise PcError(trouble)

    # ---- the first meeting

    def meet(self, uuid, name):
        """{"code"}: shown here, typed in at the PC."""
        own = self.own()
        self.meeting = None
        places = self.places(uuid)
        trouble = "no-app"
        for way, address in places:
            ours = secrets.token_bytes(32)
            try:
                line = Line(address, None, self.folder, 6)
                line.connect()
                pin = line.seen
                line.close()
                # from here on it has to be that very one
                told = self._talk(address, pin, "hello", {})
                if told.get("app") != "gamehub-pc":
                    continue
                if told.get("paired"):
                    continue_ = self.known()
                    if (continue_.get(uuid) or {}).get("pin") == pin:
                        return {"paired": True}
                theirs = bytes.fromhex(self._talk(address, pin, "pair/begin", {"name": name, "promise": hashlib.sha256(ours).hexdigest()})["number"])
                self._talk(address, pin, "pair/reveal", {"number": ours.hex()})
            except PcError as error:
                trouble = str(error)
                break
            except (OSError, ValueError, KeyError, http.client.HTTPException):
                continue
            self.meeting = {"uuid": uuid, "pin": pin, "place": (way, address), "until": time.monotonic() + 120}
            return {"code": digits(ours, theirs, own, pin)}
        raise PcError(trouble)

    def met(self):
        """"waiting", "accepted", "refused" or "over"."""
        now = self.meeting
        if not now or time.monotonic() > now["until"]:
            return {"stage": "over"}
        try:
            stage = self._talk(now["place"][1], now["pin"], "pair/wait", {})["stage"]
        except (OSError, ValueError, http.client.HTTPException):
            return {"stage": "waiting"}
        if stage == "accepted":
            all_ = self.known()
            all_[now["uuid"]] = {"pin": now["pin"], "atMs": int(time.time() * 1000)}
            self._keep(all_)
            self.near[now["uuid"]] = now["place"]
        if stage in ("accepted", "refused", "over"):
            self.meeting = None
        return {"stage": stage}

    def part(self, uuid):
        """Forgets the PC, and asks it to forget this device."""
        with contextlib.suppress(PcError):
            self.ask(uuid, "bye")
        all_ = self.known()
        all_.pop(uuid, None)
        self._keep(all_)

    # ---- files

    def fetch(self, uuid, folder, path, to, tell=lambda part: None):
        """From the PC into `to`, and only whole."""
        about = self.ask(uuid, "files/about", {"folder": folder, "path": path}, seconds=600)
        size, name = int(about["size"]), path.rsplit("/", 1)[-1]
        if "/" in name or "\\" in name or name in ("", ".", ".."):
            raise PcError("outside")
        os.makedirs(to, exist_ok=True)
        if os.statvfs(to).f_bavail * os.statvfs(to).f_frsize < size + (64 << 20):
            raise PcError("disk-full")
        goal, part = os.path.join(to, name), os.path.join(to, f".{name}.gamehub-part")
        if os.path.lexists(goal):
            raise PcError("file-there")
        at = os.path.getsize(part) if os.path.exists(part) else 0
        if at > size:
            os.remove(part)
            at = 0
        with open(part, "ab") as file:
            while at < size:
                if self.moving.get("stop"):
                    raise PcError("stopped")
                data = self._again(uuid, "files/read", {"folder": folder, "path": path, "from": at})
                if not data:
                    raise PcError("changed")
                file.write(data)
                at += len(data)
                tell(at / size)
        if _hash(part) != about["sha256"]:
            os.remove(part)
            raise PcError("damaged")
        os.rename(part, goal)
        return goal

    def send(self, uuid, folder, path, source, tell=lambda part: None):
        size, whole = os.path.getsize(source), _hash(source)
        at = self.ask(uuid, "files/begin", {"folder": folder, "path": path})["from"]
        with open(source, "rb") as file:
            while at < size:
                if self.moving.get("stop"):
                    raise PcError("stopped")
                file.seek(at)
                heads = {"X-Folder": folder, "X-Path": path.encode().hex(), "X-From": str(at)}
                at = self._again(uuid, "files/write", None, raw=file.read(PART), heads=heads)["from"]
                tell(at / size)
        if size == 0:
            self.ask(uuid, "files/write", None, raw=b"", heads={"X-Folder": folder, "X-Path": path.encode().hex(), "X-From": "0"})
        self.ask(uuid, "files/finish", {"folder": folder, "path": path, "sha256": whole}, seconds=600)

    def _again(self, uuid, what, body, **more):
        """Parts of a file may be asked for twice: the line comes back."""
        for wait in (1, 2, 4, 8, 0):
            try:
                return self.ask(uuid, what, body, seconds=40, **more)
            except PcError as error:
                if str(error) not in ("line-broke", "silent") or not wait or self.moving.get("stop"):
                    raise
                time.sleep(wait)


def _hash(path):
    whole = hashlib.sha256()
    with open(path, "rb") as file:
        while data := file.read(1 << 20):
            whole.update(data)
    return whole.hexdigest()
