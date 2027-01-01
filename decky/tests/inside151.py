"""The words that say where a save goes reach the program whole. argv: the unpacked plugin."""
import asyncio, json, os, subprocess, sys, tempfile, types
d = types.ModuleType("decky"); home = d.DECKY_USER_HOME = tempfile.mkdtemp(); d.logger = types.SimpleNamespace(info=print, error=print, warning=print); sys.modules["decky"] = d
here = os.path.dirname(os.path.abspath(__file__)); sys.path[:0] = [here + "/..", here + "/../py_modules"]
import main
none = main._aim(None); assert none == {"ids": {}, "folders": {}, "names": {}, "skip": [], "clear": False, "once": False} and main._aim({"folders": {0: "/a b"}, "more": 1}) == {**none, "folders": {"0": "/a b"}}
plugin, calls = main.Plugin(), []
async def run(*words, seconds=0):
    calls.append(words); return {}
plugin._run = run
aim = {**none, "ids": {"4111": "4222"}, "folders": {"0": "/home/x/Thư mục"}, "skip": ["0/a.sav"]}
asyncio.run(plugin.look_into("g", "windows", "v", aim)); asyncio.run(plugin.choose_into("g", "windows", "v", aim))
assert calls[0][:4] == ("inside", "g", "windows", "v") and json.loads(calls[0][4]) == aim and calls[1][0] == "choose-into" and calls[2] == ("sync", "g")
os.makedirs(home + "/.config/gamehub/sync"); os.symlink(sys.argv[1] + "/bin/manifest.yaml", home + "/.config/gamehub/sync/manifest.yaml"); os.mkdir(home + "/c")
env = {k: v for k, v in os.environ.items() if k != "XDG_CONFIG_HOME"} | {"HOME": home}
ask = lambda *w: json.loads(subprocess.run([sys.argv[1] + "/bin/gamehub-sync", "--json", "--store", home + "/c", *w], env=env, capture_output=True, text=True).stdout.strip().splitlines()[-1])["error"]
assert ask("inside", "g", "windows", "v", json.dumps(aim)) == "no such version"
assert ask("choose-into", "g", "windows", "v", '{"ids":{"1":2}}') == "bad-id"
print("Inside 1.5.1 tests passed")
