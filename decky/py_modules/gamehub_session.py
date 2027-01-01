"""What a game did to the device while it ran, what a session left behind when
it broke, and whether a game's files are whole. Only reads the game's side."""
import contextlib
import glob
import hashlib
import json
import os
import re
import subprocess
import time

MOST_POINTS, MOST_SESSIONS = 240, 200
KEYS = ("apuWatts", "gpuC", "cpuC", "gpuBusy", "cpuBusy", "battery")
CHECKS = {"sfv": "crc", "md5": "md5", "sha1": "sha1", "sha256": "sha256"}


class Sessions:
    """One file for each time a game was played."""

    def __init__(self, folder):
        self.folder, self.now = folder, None

    def begin(self, title):
        now = int(time.time() * 1000)
        self.now = {"title": title, "startedMs": now, "endedMs": now, "every": 15, "points": []}

    def add(self, numbers):
        """A sample; twice as far apart when there are too many."""
        if not self.now:
            return
        one = self.now
        one["endedMs"] = int(time.time() * 1000)
        one["points"].append([one["endedMs"] - one["startedMs"], *[numbers.get(key) for key in KEYS]])
        if len(one["points"]) > MOST_POINTS:
            one["points"] = one["points"][::2]
            one["every"] *= 2
        self._save()

    def end(self, signs=()):
        if not self.now:
            return
        self.now["endedMs"] = int(time.time() * 1000)
        self.now["signs"] = list(signs)
        self.now["over"] = True
        self._save()
        self.now = None

    def _save(self):
        with contextlib.suppress(OSError):
            os.makedirs(self.folder, exist_ok=True)
            path = os.path.join(self.folder, f"{self.now['startedMs']}.json")
            with open(path + ".new", "w", encoding="utf-8") as file:
                json.dump(self.now, file)
            os.replace(path + ".new", path)
            for old in sorted(glob.glob(os.path.join(self.folder, "*.json")))[:-MOST_SESSIONS]:
                os.remove(old)

    def find(self, title, started, ended):
        """The one that was played then: the clocks of the two that write
        about it differ by a few seconds."""
        best = None
        for path in glob.glob(os.path.join(self.folder, "*.json")):
            with contextlib.suppress(OSError, ValueError, KeyError, TypeError):
                at = int(os.path.basename(path)[:-5])
                if not started - 120_000 <= at <= ended + 120_000:
                    continue
                with open(path, encoding="utf-8") as file:
                    one = json.load(file)
                if one["title"] == title and (best is None or abs(at - started) < abs(best["startedMs"] - started)):
                    best = one
        if not best:
            return None
        out = {**best, "keys": KEYS, "stats": {}}
        for n, key in enumerate(KEYS, 1):
            values = [point[n] for point in best["points"] if point[n] is not None]
            if values:
                out["stats"][key] = {"low": min(values), "mean": round(sum(values) / len(values), 1), "high": max(values)}
        return out


def signs(since, until, places=(), run=subprocess.run):
    """What says that something broke between then and now (seconds). Each with
    where it was seen; that there is none proves nothing."""
    out = []

    def ask(*words):
        with contextlib.suppress(OSError, subprocess.SubprocessError, ValueError):
            return run(words, capture_output=True, text=True, timeout=12).stdout
        return ""

    with contextlib.suppress(ValueError, TypeError, AttributeError):
        for one in json.loads(ask("coredumpctl", "list", "--json=short", "--no-pager", f"--since=@{int(since)}") or "[]"):
            at = one.get("time", 0) / 1e6
            exe = os.path.basename(str(one.get("exe") or one.get("comm") or "?"))
            if since <= at <= until + 30 and not re.search(r"^(steamwebhelper|gamehub)", exe):
                out.append({"what": "dump", "text": exe, "signal": one.get("sig"), "atMs": int(at * 1000)})
    kernel = ask("journalctl", "-k", "--no-pager", "-o", "short-unix", f"--since=@{int(since)}", f"--until=@{int(until) + 30}")
    for line in kernel.splitlines():
        if re.search(r"amdgpu.*(ring \S+ timeout|GPU reset|device lost)|Out of memory: Killed process", line):
            stamp = re.match(r"(\d+)\.\d+ ", line)
            out.append({"what": "memory" if "Out of memory" in line else "gpu", "text": line.split(": ", 1)[-1][:160], "atMs": int(stamp[1]) * 1000 if stamp else 0})
    for place in places:
        end, seen = time.monotonic() + 4, 0
        for base, folders, names in os.walk(place):
            folders[:] = [name for name in folders if not os.path.islink(os.path.join(base, name))]
            for name in names:
                seen += 1
                if seen > 40000 or time.monotonic() > end:
                    break
                if not re.search(r"\.(dmp|mdmp)$|^(crash|error)[-_ .]?(report|log|context).*\.(log|txt|xml|json)$|^CrashContext", name, re.I):
                    continue
                with contextlib.suppress(OSError):
                    made = os.stat(os.path.join(base, name)).st_mtime
                    if since <= made <= until + 60:
                        out.append({"what": "report", "text": name, "atMs": int(made * 1000)})
            else:
                continue
            break
    return sorted(out, key=lambda one: one["atMs"])[:20]


def lists(folder):
    """The lists of sums that came with a game: what each file should be."""
    wanted = {}
    for base, folders, names in os.walk(folder):
        if base[len(folder):].count(os.sep) >= 3:
            folders[:] = []
        for name in names:
            kind = CHECKS.get(name.rsplit(".", 1)[-1].lower())
            path = os.path.join(base, name)
            if not kind or os.path.getsize(path) > 32 << 20:
                continue
            with open(path, encoding="utf-8-sig", errors="replace") as file:
                for line in file:
                    line = line.strip()
                    if not line or line[0] in ";#":
                        continue
                    if kind == "crc":
                        found = re.match(r"(.+?)\s+([0-9a-fA-F]{8})$", line)
                        found = found and (found[2], found[1])
                    else:
                        found = re.match(r"([0-9a-fA-F]{32,64})\s+\*?(.+)$", line)
                        found = found and (found[1], found[2])
                    if not found:
                        continue
                    below = found[1].strip().replace("\\", "/")
                    target = os.path.realpath(os.path.join(base, below))
                    # a list says nothing of files outside the game
                    if target.startswith(os.path.realpath(folder) + os.sep):
                        wanted[target] = (kind, found[0].lower(), os.path.relpath(target, os.path.realpath(folder)))
    return wanted


def _sum(path, kind, stop):
    import zlib

    crc, digest = 0, None if kind == "crc" else hashlib.new(kind)
    with open(path, "rb") as file:
        while chunk := file.read(4 << 20):
            if stop():
                raise InterruptedError
            if digest is None:
                crc = zlib.crc32(chunk, crc)
            else:
                digest.update(chunk)
    return f"{crc:08x}" if digest is None else digest.hexdigest()


def verify(folder, tell=lambda done, total: None, stop=lambda: False):
    """Missing and changed files, by the lists that came with the game. Nothing
    is mended: what is changed may be the user's own mod."""
    wanted = lists(folder)
    if not wanted:
        return {"basis": False}
    size = lambda path: os.path.getsize(path) if os.path.isfile(path) else 0
    total, done, out = sum(map(size, wanted)), 0, {"basis": True, "good": 0, "missing": [], "changed": [], "total": len(wanted)}
    for path, (kind, right, name) in sorted(wanted.items()):
        if not os.path.isfile(path):
            out["missing"].append(name)
            continue
        try:
            good = _sum(path, kind, stop) == right
        except InterruptedError:
            return {**out, "stopped": True}
        except OSError:
            good = False
        if good:
            out["good"] += 1
        else:
            out["changed"].append(name)
        done += size(path)
        tell(done, total)
    return out
