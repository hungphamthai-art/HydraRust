"""What came with 1.4.2 in the backend: packages on their way, other numbers,
and the saves looked at once more after an update."""
import asyncio, os, sys, tempfile, types

home = os.path.realpath(tempfile.mkdtemp(prefix="gh142-"))
said = []
decky = types.ModuleType("decky")
decky.DECKY_USER_HOME = home
decky.DECKY_PLUGIN_VERSION = "1.4.2"
decky.DECKY_PLUGIN_SETTINGS_DIR = home + "/settings"
decky.logger = types.SimpleNamespace(info=lambda *a: None, warning=lambda *a: None, error=lambda *a: None)


async def emit(*a):
    said.append(a)


decky.emit = emit
sys.modules["decky"] = decky
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import main


async def run():
    hub = main.Plugin()
    hub.graphics = main.graphics.Graphics(home)
    hub.graphics_lock = asyncio.Lock()
    hub.playing = None
    assert await hub.graphics_profiles() == {}

    def fetch(tell, certificates):
        tell({"name": "OptiScaler", "part": 0.1})
        tell({"name": "OptiScaler", "part": 0.2})
        tell({"name": "OptiScaler", "part": 1, "unpacking": True})
        return {"added": ["optiscaler"]}

    hub.graphics.fetch = fetch
    assert await hub.graphics_fetch() == {"added": ["optiscaler"]}
    await asyncio.sleep(0.05)
    assert [one[1]["part"] for one in said if one[0] == "graphics_fetch"] == [0.1, 1], "told now and then, and at the end"
    assert (await hub.graphics_tune("0" * 24, {"sharp": 0.3}))["error"] == "NOT_READY"

    real, asyncio.sleep = asyncio.sleep, lambda seconds: real(0)
    ran = []

    async def work(*args, **more):
        ran.append(args)
        return hub.answer

    hub._run = work
    hub._settings = lambda: {"auto": False}
    await hub._look_again()
    assert not ran, "who syncs by hand is left alone"
    hub._settings, hub.answer = (lambda: {}), {"error": "offline"}
    await hub._look_again()
    hub.answer = {}
    await hub._look_again()
    await hub._look_again()
    assert ran == [("sync",), ("sync",)], "again until it worked, then not any more"
    decky.DECKY_PLUGIN_VERSION = "1.4.3"
    await hub._look_again()
    assert len(ran) == 3
    asyncio.sleep = real


asyncio.run(run())
print("Backend 1.4.2 tests passed")
