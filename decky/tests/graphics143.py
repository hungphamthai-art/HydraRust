"""The words of 1.4.3 in the real OptiScaler.ini: graphics143.py <OptiScaler.ini>
and what a game's card asks for."""
import asyncio, os, sys, tempfile, types
here = os.path.dirname(os.path.abspath(__file__))
home = tempfile.mkdtemp()
decky = types.ModuleType("decky")
decky.DECKY_USER_HOME = decky.HOME = home
decky.DECKY_PLUGIN_DIR = os.path.join(here, "..")
decky.DECKY_PLUGIN_VERSION = "1.4.3"
decky.DECKY_PLUGIN_SETTINGS_DIR = decky.DECKY_PLUGIN_RUNTIME_DIR = decky.DECKY_PLUGIN_LOG_DIR = home
decky.logger = types.SimpleNamespace(info=print, warning=print, error=print, exception=print)
sys.modules["decky"] = decky
sys.path[:0] = [os.path.join(here, ".."), os.path.join(here, "../py_modules")]
import gamehub_graphics as g
raw = open(sys.argv[1], "rb").read()
new = g.edit_ini(raw, {**g.preset("fsr4", 3), **g.tuning({})}).decode("utf-8-sig")
section, said = "", {}
for row in new.splitlines():
    if row.startswith("["):
        section = row.strip("[]")
    elif "=" in row and not row.startswith(";"):
        key, _, value = row.partition("=")
        said[section, key] = value
want = {("Menu", "OverlayMenu"): "true", ("Menu", "ShortcutKey"): "0x2D", ("FrameGen", "Enabled"): "true", ("FrameGen", "FGInput"): "fsrfg", ("FrameGen", "FGOutput"): "xefg",
        ("XeFG", "InterpolationCount"): "2", ("Upscalers", "Dx12Upscaler"): "ffx", ("FSR", "UpscalerIndex"): "0", ("FSR", "Fsr4GpuSupport"): "2", ("Plugins", "LoadAsiPlugins"): "true"}
for key, value in want.items():
    assert said[key] == value, (key, said.get(key))
assert len(new.splitlines()) == len(raw.decode("utf-8-sig").splitlines())
import main
plugin = main.Plugin.__new__(main.Plugin)
game = os.path.join(home, "Game")
os.makedirs(game)
exe = os.path.join(game, "Game.exe")
open(exe, "wb").write(b"MZ" + bytes(200))
ask = lambda app: asyncio.run(plugin.game_runtimes(app, exe))
assert ask(5) == {"good": 0, "other": False}
open(os.path.join(game, "OptiScaler.ini"), "w").close()
os.makedirs(os.path.join(home, ".local/share/gamehub/runtimes"))
with open(os.path.join(home, ".local/share/gamehub/runtimes/5.list.log"), "w") as log:
    log.write("0\ta.exe\n194\tb.exe\n1\tc.exe\ndone\n")
assert ask(5) == {"good": 2, "other": True}
print("Graphics 1.4.3 tests passed")
