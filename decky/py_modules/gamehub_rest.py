"""The screen off while something loads: gamescope lets the panel itself sleep,
and the device is kept from sleeping. Where gamescope can't, only the light is
turned down. All through the user's own session, without root, and all of it is
taken back; any button, key or touch does that, also when Steam's page doesn't
hear it."""
import contextlib
import glob
import json
import os
import select
import struct
import subprocess
import threading
import time

LIGHTS = "/sys/class/backlight"
SCREENS = "/sys/class/drm/card*-*"
INPUTS = "/dev/input/event*"
EVENT = struct.Struct("qqHHi")
LOGIN = "org.freedesktop.login1"
# longer than any night: nothing holds it for ever
MOST = "43200"
# an installer that was forgotten
STRONG = "14400"


class Rest:
    def __init__(self, kept, lights=LIGHTS, screens=SCREENS, inputs=INPUTS):
        self.kept, self.lights, self.screens, self.inputs = kept, lights, screens, inputs
        self.guard, self.listening = None, None
        self.power = None

    # ---- the panel

    def _panels(self):
        """How the built-in screen is: enabled or disabled; {} when unknown."""
        found = {}
        for path in glob.glob(self.screens):
            if any(name in os.path.basename(path) for name in ("eDP", "DSI", "LVDS")):
                with contextlib.suppress(OSError):
                    with open(os.path.join(path, "enabled"), encoding="ascii") as file:
                        found[path] = file.read().strip()
        return found

    @staticmethod
    def _panel(asleep, env):
        """Tells every gamescope of this user; whether one took it."""
        run = env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
        names = [env.get("GAMESCOPE_WAYLAND_DISPLAY")] + sorted(os.path.basename(one) for one in glob.glob(f"{run}/gamescope-*") if not one.endswith((".lock", "-ei", "-stats")))
        took = False
        for name in dict.fromkeys(filter(None, names)):
            took = _run(["gamescopectl", "drm_sleep_internal_screen", "true" if asleep else "false"], {**env, "GAMESCOPE_WAYLAND_DISPLAY": name}) is not None or took
        return took

    # ---- what wakes it

    def listen(self, woke):
        """Calls `woke` once at the first button, key or touch."""
        self.deaf()
        stop = threading.Event()
        self.listening = stop
        files = []
        for path in glob.glob(self.inputs):
            with contextlib.suppress(OSError):
                files.append(os.open(path, os.O_RDONLY | os.O_NONBLOCK))

        def follow():
            try:
                # the press that turned it off is over by then
                begun = time.monotonic()
                while files and not stop.is_set():
                    for one in select.select(files, [], [], 0.5)[0]:
                        try:
                            data = os.read(one, EVENT.size * 64)
                        except OSError:
                            files.remove(one)
                            os.close(one)
                            continue
                        pressed = any(kind == 1 and value == 1 for _, _, kind, _, value in EVENT.iter_unpack(data[: len(data) // EVENT.size * EVENT.size]))
                        if pressed and time.monotonic() - begun > 1.2 and not stop.is_set():
                            stop.set()
                            woke()
                            return
            finally:
                for one in files:
                    with contextlib.suppress(OSError):
                        os.close(one)

        threading.Thread(target=follow, daemon=True).start()
        return len(files)

    def deaf(self):
        if self.listening:
            self.listening.set()
            self.listening = None

    # ---- the light

    def _light(self):
        """(name, now) of the screen's light."""
        with contextlib.suppress(OSError):
            for name in sorted(os.listdir(self.lights)):
                with contextlib.suppress(OSError, ValueError):
                    with open(os.path.join(self.lights, name, "brightness"), encoding="ascii") as file:
                        return name, int(file.read())
        return None

    def _set(self, name, value, env):
        """Asks logind, which lets the owner of a session do it."""
        for session in self._sessions(env):
            done = _run(["busctl", "call", LOGIN, session, f"{LOGIN}.Session", "SetBrightness", "ssu", "backlight", name, str(value)], env)
            if done is not None:
                return True
        return False

    @staticmethod
    def _sessions(env):
        """The user's sessions as logind names them, the one with a screen first."""
        first = (_run(["loginctl", "show-user", str(os.getuid()), "-p", "Display", "--value"], env) or "").strip()
        rest = (_run(["loginctl", "show-user", str(os.getuid()), "-p", "Sessions", "--value"], env) or "").split()
        for one in dict.fromkeys([first, *rest]):
            if one:
                answer = _run(["busctl", "call", LOGIN, "/org/freedesktop/login1", f"{LOGIN}.Manager", "GetSession", "s", one], env) or ""
                if '"' in answer:
                    yield answer.split('"')[1]

    # ---- both

    def dark(self, awake, env):
        """{"panel": the screen itself is off, "light": its light went down,
        "awake": it won't sleep}"""
        out = {"panel": False, "light": False, "awake": self.stay(env) if awake else False}
        # said before it is done: a crash must not leave it dark
        os.makedirs(os.path.dirname(self.kept), exist_ok=True)
        with open(self.kept, "w", encoding="utf-8") as file:
            json.dump({"panel": True}, file)
        if self._panel(True, env):
            for _ in range(10):
                time.sleep(0.15)
                seen = self._panels()
                if not seen or "disabled" in seen.values():
                    break
            out["panel"] = bool(seen) and "disabled" in seen.values()
            if out["panel"]:
                return out
        light = self._light()
        if light and light[1] > 0:
            with open(self.kept, "w", encoding="utf-8") as file:
                json.dump({"panel": True, "name": light[0], "value": light[1]}, file)
            out["light"] = self._set(light[0], 0, env)
        return out

    def light(self):
        self.let_sleep()
        self.deaf()
        if not os.path.isfile(self.kept):
            return {"light": True}
        env = _own()
        try:
            with open(self.kept, encoding="utf-8") as file:
                was = json.load(file)
            if was.get("panel"):
                for _ in range(3):
                    self._panel(False, env)
                    time.sleep(0.2)
                    if "disabled" not in self._panels().values():
                        break
            if "name" not in was:
                os.unlink(self.kept)
                return {"light": "disabled" not in self._panels().values()}
            now = self._light()
            # brighter already: somebody has set it since
            good = bool(now and now[1] > max(1, was["value"] // 50)) or self._set(was["name"], int(was["value"]), env)
        except (OSError, ValueError, KeyError, TypeError):
            good = True
        if good:
            with contextlib.suppress(OSError):
                os.unlink(self.kept)
        return {"light": good}

    def stay(self, env):
        """Kept awake for as long as this holds; False when it isn't allowed."""
        if self.guard and self.guard.poll() is None:
            return True
        hold = ["systemd-inhibit", "--what=idle:sleep", "--mode=block", "--who=Game Hub", "--why=Đang tải game", "sleep", MOST]
        for command in (hold, ["systemd-run", "--user", "--scope", "--quiet", "--collect", *hold]):
            try:
                self.guard = subprocess.Popen(command, env={**env, "XDG_RUNTIME_DIR": env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"}, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            except OSError:
                continue
            time.sleep(0.8)
            if self.guard.poll() is None:
                return True
        self.guard = None
        return False

    def let_sleep(self):
        guard, self.guard = self.guard, None
        _end(guard)
        return {"awake": False}

    # ---- all the power, while an installer unpacks

    def strong(self, on, env):
        """Asks the system's own power service to hold `performance`; it goes
        back to what the user set as soon as this ends. No limit of the device
        is written. {"on"}: whether it is held."""
        held, self.power = self.power, None
        _end(held)
        if on:
            with contextlib.suppress(OSError):
                self.power = subprocess.Popen(["powerprofilesctl", "launch", "--profile", "performance", "--reason", "Game Hub", "sleep", STRONG], env={**env, "XDG_RUNTIME_DIR": env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"}, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
                time.sleep(0.8)
                if self.power.poll() is not None:
                    self.power = None
        return {"on": self.power is not None}


def _end(held):
    """Ends one that holds something, and what it runs."""
    if held and held.poll() is None:
        for sign in (15, 9):
            with contextlib.suppress(OSError):
                os.killpg(held.pid, sign)
            with contextlib.suppress(subprocess.TimeoutExpired):
                held.wait(2)
                break


def _own():
    env = dict(os.environ)
    for name in ("LD_LIBRARY_PATH", "LD_PRELOAD", "PYTHONHOME", "PYTHONPATH"):
        env.pop(name, None)
    env.setdefault("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    return env


def _run(command, env):
    """What it says; None when it failed."""
    try:
        done = subprocess.run(command, env={**env, "XDG_RUNTIME_DIR": env.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"}, capture_output=True, text=True, timeout=6)
    except (OSError, subprocess.SubprocessError):
        return None
    return done.stdout if done.returncode == 0 else None
