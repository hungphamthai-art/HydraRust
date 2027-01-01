"""What the device and Game Hub's own parts say of themselves. Only reads. What
isn't there is None, never a made-up 0."""
import contextlib
import glob
import json
import os
import shutil
import time

SYS, PROC = "/sys", "/proc"


def _word(path):
    with contextlib.suppress(OSError):
        with open(path, encoding="utf-8", errors="replace") as file:
            return file.read(4096).strip()
    return None


def _number(path, by=1.0, digits=1):
    word = _word(path)
    try:
        return None if word is None else round(float(word) / by, digits)
    except ValueError:
        return None


class Numbers:
    """The device's own sensors. Rates come from two looks: the first has none."""

    def __init__(self, sys=SYS, proc=PROC):
        self.sys, self.proc, self.before = sys, proc, None

    def _chips(self):
        out = {}
        for path in sorted(glob.glob(f"{self.sys}/class/hwmon/hwmon*")):
            out.setdefault(_word(f"{path}/name") or "?", path)
        return out

    def _cards(self):
        for path in sorted(glob.glob(f"{self.sys}/class/drm/card[0-9]*/device")):
            if os.path.exists(f"{path}/gpu_busy_percent"):
                return path
        return None

    def look(self, folder="/"):
        chips, card, now = self._chips(), self._cards(), time.monotonic()
        gpu, cpu = chips.get("amdgpu"), chips.get("k10temp") or chips.get("zenpower") or chips.get("coretemp")
        first = lambda *values: next((one for one in values if one is not None), None)
        out = {"atMs": int(time.time() * 1000)}
        # the graphics part of an APU counts the whole chip: it isn't added to
        # anything, and the limit it was given is another number
        out["apuWatts"] = first(_number(f"{gpu}/power1_average", 1e6), _number(f"{gpu}/power1_input", 1e6)) if gpu else None
        out["limitWatts"] = _number(f"{gpu}/power1_cap", 1e6, 0) if gpu else None
        out["gpuC"] = _number(f"{gpu}/temp1_input", 1e3, 0) if gpu else None
        out["cpuC"] = _number(f"{cpu}/temp1_input", 1e3, 0) if cpu else None
        out["ssdC"] = _number(f"{chips['nvme']}/temp1_input", 1e3, 0) if "nvme" in chips else None
        out["gpuMhz"] = _number(f"{gpu}/freq1_input", 1e6, 0) if gpu else None
        out["gpuBusy"] = _number(f"{card}/gpu_busy_percent", 1, 0) if card else None
        for name, key in (("vram", "vram"), ("gtt", "shared")):
            out[f"{key}Used"] = _number(f"{card}/mem_info_{name}_used", 1, 0) if card else None
            out[f"{key}Total"] = _number(f"{card}/mem_info_{name}_total", 1, 0) if card else None
        speeds = [value for path in glob.glob(f"{self.sys}/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_cur_freq") if (value := _number(path, 1e3, 0))]
        out["cpuMhz"] = max(speeds) if speeds else None
        fans = [value for path in glob.glob(f"{self.sys}/class/hwmon/hwmon*/fan*_input") if (value := _number(path, 1, 0)) is not None]
        out["fanRpm"] = max(fans) if fans else None
        out.update(self._battery())
        out.update(self._memory())
        out.update(self._rates(now))
        with contextlib.suppress(OSError):
            out["free"] = shutil.disk_usage(folder).free
        return out

    def _battery(self):
        out = {"battery": None, "batteryWatts": None, "batteryState": None}
        for path in sorted(glob.glob(f"{self.sys}/class/power_supply/*")):
            if _word(f"{path}/type") != "Battery" or _word(f"{path}/scope") == "Device":
                continue
            out["battery"], out["batteryState"] = _number(f"{path}/capacity", 1, 0), _word(f"{path}/status")
            power = _number(f"{path}/power_now", 1e6)
            if power is None:
                amps, volts = _number(f"{path}/current_now", 1e6, 4), _number(f"{path}/voltage_now", 1e6, 4)
                power = round(amps * volts, 1) if amps is not None and volts is not None else None
            out["batteryWatts"] = abs(power) if power is not None else None
            break
        return out

    def _memory(self):
        rows = dict(row.split(":", 1) for row in (_word(f"{self.proc}/meminfo") or "").splitlines() if ":" in row)
        size = lambda name: int(rows[name].split()[0]) * 1024 if name in rows else None
        total, free = size("MemTotal"), size("MemAvailable")
        return {"ramTotal": total, "ramUsed": total - free if total and free is not None else None}

    def _rates(self, now):
        seen = {"at": now}
        with contextlib.suppress(OSError, ValueError, IndexError):
            with open(f"{self.proc}/stat", encoding="ascii") as file:
                rows = [int(one) for one in file.readline().split()[1:9]]
            seen["cpu"] = (sum(rows), rows[3] + rows[4])
        with contextlib.suppress(OSError, ValueError, IndexError):
            down = up = 0
            with open(f"{self.proc}/net/dev", encoding="ascii") as file:
                for row in file.readlines()[2:]:
                    name, rest = row.split(":", 1)
                    if name.strip() != "lo" and os.path.exists(f"{self.sys}/class/net/{name.strip()}/device"):
                        down, up = down + int(rest.split()[0]), up + int(rest.split()[8])
            seen["net"] = (down, up)
        with contextlib.suppress(OSError, ValueError, IndexError):
            read = wrote = 0
            with open(f"{self.proc}/diskstats", encoding="ascii") as file:
                for row in file:
                    part = row.split()
                    if os.path.exists(f"{self.sys}/block/{part[2]}/device"):
                        read, wrote = read + int(part[5]) * 512, wrote + int(part[9]) * 512
            seen["disk"] = (read, wrote)
        before, self.before = self.before, seen
        out = {"cpuBusy": None, "netDown": None, "netUp": None, "diskRead": None, "diskWrite": None}
        # too long ago says nothing of now
        if not before or not 0.3 < now - before["at"] < 30:
            return out
        span = now - before["at"]
        if "cpu" in seen and "cpu" in before and seen["cpu"][0] > before["cpu"][0]:
            whole = seen["cpu"][0] - before["cpu"][0]
            out["cpuBusy"] = round(100 * (1 - (seen["cpu"][1] - before["cpu"][1]) / whole))
        for key, names in (("net", ("netDown", "netUp")), ("disk", ("diskRead", "diskWrite"))):
            if key in seen and key in before:
                for at, name in enumerate(names):
                    out[name] = max(0, round((seen[key][at] - before[key][at]) / span))
        return out


def own_parts(proc=PROC, names=("gamehub-sync", "gamehub-store", "rclone")):
    """The programs of Game Hub that run now: {name, pid, ramBytes, cpuSeconds, args}."""
    found = []
    tick, page = os.sysconf("SC_CLK_TCK"), os.sysconf("SC_PAGE_SIZE")
    for path in glob.glob(f"{proc}/[0-9]*"):
        name = _word(f"{path}/comm")
        if name not in names:
            continue
        with contextlib.suppress(OSError, ValueError, IndexError):
            with open(f"{path}/cmdline", "rb") as file:
                args = [one.decode("utf-8", "replace") for one in file.read(2000).split(b"\0") if one]
            fields = (_word(f"{path}/stat") or "").rsplit(")", 1)[1].split()
            found.append({"name": name, "pid": int(os.path.basename(path)), "ramBytes": int(_word(f"{path}/statm").split()[1]) * page, "cpuSeconds": round((int(fields[11]) + int(fields[12])) / tick, 1), "what": args[1] if len(args) > 1 and not args[1].startswith(("/", "-")) else ""})
    return found


def broken_files(folder, most=400):
    """The JSON files Game Hub keeps that can't be read; (looked at, names)."""
    looked, bad = 0, []
    for at, dirs, names in os.walk(folder):
        dirs[:] = [one for one in dirs if one not in ("backups", "blobs", "inbox", "logs")]
        for name in names:
            if not name.endswith(".json") or looked >= most:
                continue
            path = os.path.join(at, name)
            try:
                if os.path.getsize(path) > 64 << 20:
                    continue
                with open(path, encoding="utf-8") as file:
                    json.load(file)
                looked += 1
            except (OSError, ValueError):
                looked += 1
                bad.append(os.path.relpath(path, folder))
    return looked, bad


def unfinished(folder):
    """Saves that were being replaced when all stopped: their journal is there."""
    return len(glob.glob(os.path.join(folder, "backups", "*", "*", "journal.json")))
