"""The plugin's backend with the packed programs: versions, settings, store.
Give the unpacked plugin's folder."""
import asyncio, importlib.util, json, os, shutil, sys, tempfile, types

plugin = os.path.realpath(sys.argv[1])
home = tempfile.mkdtemp(prefix="gh130-")
os.makedirs(home + "/Downloads")
said = []
decky = types.ModuleType("decky")
decky.DECKY_USER_HOME = home
decky.DECKY_PLUGIN_DIR = plugin
decky.DECKY_PLUGIN_SETTINGS_DIR = home + "/settings"
decky.DECKY_PLUGIN_RUNTIME_DIR = home + "/run"
decky.DECKY_PLUGIN_VERSION = "1.3.0"
decky.DECKY_USER = "x"
decky.logger = types.SimpleNamespace(info=lambda *a: None, warning=print, error=print, exception=print)
async def emit(*a): said.append(a)
decky.emit = emit
sys.modules["decky"] = decky
os.environ["HOME"] = home
spec = importlib.util.spec_from_file_location("m", plugin + "/main.py")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

async def run():
    p = m.Plugin()
    p._start_watch = lambda: None  # nothing in the background
    await p._main()
    assert (await p.keep_versions())["keep"] == 4
    assert (await p.keep_versions(9))["keep"] == 9
    assert not (await p.pin_version("abc", True, "trước boss")).get("error")
    assert (await p.pin_version("../x", True)).get("error")
    await p.set_play_settings({"play": True, "saves": True, "notes": {"a": "b"}, "sets": {"RPG": ["x"]}, "look": {"color": "oled"}})
    kept = await p.export_settings()
    text = json.load(open(kept["file"]))
    assert text["settings"]["sets"] == {"RPG": ["x"]}
    back = await p.import_settings(kept["file"])
    assert back["settings"]["notes"] == {"a": "b"}, back
    bad = home + "/bad.json"
    json.dump({"gamehub": "settings", "settings": {"pinned": [1], "other": 1, "volume": True, "sets": {"a": "b"}}}, open(bad, "w"))
    assert (await p.import_settings(bad))["settings"] == {}
    open(bad, "w").write("{")
    assert (await p.import_settings(bad)).get("error")
    seen = await p.diagnose("", 0, [], "Any")
    assert seen["beside"]["keepers"] == [] and seen["registry"] is None
    state = await p.store("speed-limit", {"bytes": 5 << 20})
    assert state["speedLimit"] == 5 << 20, state
    assert (await p.store("speed-limit", {"bytes": 1}))["speedLimit"] == 100 * 1024
    assert (await p.store("speed-limit", {"bytes": 0}))["speedLimit"] is None
    assert (await p.store("sooner", {"shop": "steam", "objectId": "1"})).get("error")
    summary = (await p.timeline()).get("summary")
    assert summary["streak"] == 0 and summary["calendar"] == []
    await p._close_store()
    print("Backend 1.3.0 tests passed")

try:
    asyncio.run(run())
finally:
    shutil.rmtree(home, ignore_errors=True)
