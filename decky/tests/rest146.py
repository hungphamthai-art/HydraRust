"""The screen off while something loads: light and sleep are given back."""
import json, os, stat, sys, tempfile
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_rest as r
root = tempfile.mkdtemp(); lights = root + "/backlight"; os.makedirs(lights + "/amdgpu_bl1"); os.makedirs(root + "/bin")
light = lights + "/amdgpu_bl1/brightness"; open(light, "w").write("180")
def tool(name, text):
    path = f"{root}/bin/{name}"; open(path, "w").write("#!/bin/bash\n" + text); os.chmod(path, 0o755)
tool("loginctl", 'case "$*" in *Display*) echo 2;; *) echo "2 5";; esac')
tool("busctl", f'''echo "$*" >> {root}/calls; case "$*" in *GetSession*) echo 'o "/org/freedesktop/login1/session/_32"';; *SetBrightness*) echo "${{@: -1}}" > {light};; esac''')
tool("systemd-inhibit", 'exec sleep 60')
os.environ["PATH"] = root + "/bin:" + os.environ["PATH"]
now = lambda: int(open(light).read())
none = dict(screens=root + "/none*", inputs=root + "/none*")
rest = r.Rest(root + "/kept/screen.json", lights, **none)
tool("gamescopectl", "exit 1")
assert rest.dark(True, dict(os.environ)) == {"panel": False, "light": True, "awake": True} and now() == 0
guard = rest.guard.pid; assert os.path.exists(f"/proc/{guard}")
rest.let_sleep(); assert not os.path.exists(f"/proc/{guard}") and now() == 0, "all is loaded: it may sleep, still dark"
assert rest.light() == {"light": True} and now() == 180 and not os.path.exists(rest.kept)
assert rest.light() == {"light": True} and now() == 180, "twice does nothing"
# the plugin went while it was dark: the next one gives the light back
rest.dark(False, dict(os.environ)); assert now() == 0 and rest.guard is None
assert r.Rest(root + "/kept/screen.json", lights, **none).light() == {"light": True} and now() == 180
# somebody made it brighter meanwhile: that stays
rest.dark(False, dict(os.environ)); open(light, "w").write("90"); rest.light(); assert now() == 90
# not allowed: said so, and nothing breaks
tool("systemd-inhibit", "exit 1"); tool("systemd-run", "exit 1")
assert rest.dark(True, dict(os.environ))["awake"] is False; rest.light(); assert now() == 90
tool("busctl", "exit 1"); assert rest.dark(False, dict(os.environ))["light"] is False and now() == 90; assert rest.light()["light"] is True
# gamescope lets the panel sleep: the light stays as it is, a button wakes it
screen = root + "/drm/card1-eDP-1"; os.makedirs(screen); open(screen + "/enabled", "w").write("enabled\n"); open(light, "w").write("77")
os.environ["XDG_RUNTIME_DIR"] = root; open(root + "/gamescope-0", "w").close()
tool("gamescopectl", f'[ "$GAMESCOPE_WAYLAND_DISPLAY" = gamescope-0 ] || exit 1; [ "$1" = drm_sleep_internal_screen ] || exit 1; [ "$2" = true ] && echo disabled > {screen}/enabled || echo enabled > {screen}/enabled')
os.mkfifo(root + "/event7"); hold = os.open(root + "/event7", os.O_RDWR)
rest = r.Rest(root + "/kept/screen.json", lights, screens=root + "/drm/card*", inputs=root + "/event*")
panel = lambda: open(screen + "/enabled").read().strip()
assert rest.dark(False, dict(os.environ))["panel"] is True and panel() == "disabled" and now() == 77
import threading, time
woke = threading.Event(); assert rest.listen(woke.set) == 1
press = lambda kind, value: os.write(hold, r.EVENT.pack(0, 0, kind, 304, value))
press(1, 1); assert not woke.wait(1.4), "the press that turned it off"
press(3, 5); press(1, 0); assert not woke.wait(0.7), "a stick that trembles, a button let go"
press(1, 1); assert woke.wait(2)
assert rest.light() == {"light": True} and panel() == "enabled" and now() == 77 and not os.path.exists(rest.kept)
rest.dark(False, dict(os.environ)); r.Rest(root + "/kept/screen.json", lights, screens=root + "/drm/card*", inputs=root + "/no*").light(); assert panel() == "enabled", "after a crash"
print("Screen 1.4.6 tests passed")
