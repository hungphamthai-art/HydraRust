"""What is noted of a session, what says that it broke, and a game's own lists."""
import asyncio, hashlib, json, os, sys, tempfile, time, types, zipfile, zlib
d = types.ModuleType("decky"); home = d.DECKY_USER_HOME = tempfile.mkdtemp(); d.DECKY_PLUGIN_RUNTIME_DIR = home + "/run"; d.logger = types.SimpleNamespace(info=print, error=print, warning=print)
async def emit(*a): pass
d.emit = emit; sys.modules["decky"] = d
here = os.path.dirname(os.path.abspath(__file__)); sys.path[:0] = [here + "/..", here + "/../py_modules"]
import main, gamehub_session as session
s = session.Sessions(home + "/s"); s.begin("Hades"); first = s.now["startedMs"]
for n in range(1000): s.add({"apuWatts": 20 + n % 3, "gpuC": None, "battery": 90})
assert 120 <= len(s.now["points"]) <= 240 and s.now["every"] > 15; s.end([{"what": "dump", "text": "Hades.exe"}])
one = s.find("Hades", first + 4000, first + 9000); assert one["stats"]["apuWatts"] == {"low": 20, "mean": one["stats"]["apuWatts"]["mean"], "high": 22} and "gpuC" not in one["stats"], "no sensor, no number"
assert s.find("Hades II", first, first) is None and s.find("Hades", first + 9 ** 9, first + 9 ** 9) is None
# what broke: only in its own time, and only with something to show
now = time.time(); said = {"coredumpctl": json.dumps([{"time": int((now - 5) * 1e6), "exe": "/g/Hades.exe", "sig": 11}, {"time": int((now - 9000) * 1e6), "exe": "/g/Old.exe"}, {"time": int(now * 1e6), "exe": "/x/steamwebhelper"}]), "journalctl": f"{int(now)}.5 gpd kernel: amdgpu 0000:c4: amdgpu: ring gfx_0.0.0 timeout, signaled seq=1\n{int(now)}.9 gpd kernel: usb 1-1: new device\n"}
run = lambda words, **k: types.SimpleNamespace(stdout=said.get(words[0], ""))
place = home + "/pfx"; os.makedirs(place); open(place + "/UE4.dmp", "w").write("x"); open(place + "/old.dmp", "w").write("x"); os.utime(place + "/old.dmp", (1, 1)); open(place + "/save.dat", "w").write("x")
found = session.signs(now - 60, now + 1, [place], run); assert sorted((one["what"], one["text"]) for one in found if one["what"] != "gpu") == [("dump", "Hades.exe"), ("report", "UE4.dmp")] and sum(one["what"] == "gpu" for one in found) == 1, found
def gone(*a, **k): raise FileNotFoundError
assert session.signs(now - 60, now + 1, [], gone) == []
# a game's files: whole, changed, missing, no basis, and nothing outside it
g = home + "/Games/Trò Chơi/bin/x64"; os.makedirs(g); root = home + "/Games/Trò Chơi"
open(g + "/game.exe", "wb").write(b"exe"); open(root + "/a b.pak", "wb").write(b"data"); open(root + "/mod.pak", "wb").write(b"my mod")
assert session.verify(root) == {"basis": False}
open(root + "/check.sfv", "w").write(f"; made\na b.pak {zlib.crc32(b'data'):08X}\nmod.pak 00000000\ngone.pak 11111111\n..\\..\\out.txt 22222222\n"); open(root + "/more.md5", "w").write(hashlib.md5(b"exe").hexdigest() + " *bin\\x64\\game.exe\n")
p = main.Plugin(); p.verifying = None; answer = asyncio.run(p.verify_files(g + "/game.exe")); assert answer == {"basis": True, "good": 2, "missing": ["gone.pak"], "changed": ["mod.pak"], "total": 4}, answer
assert open(root + "/mod.pak", "rb").read() == b"my mod" and asyncio.run(p.verify_files("/x/y.exe"))["error"]
# the version before
plugin = tempfile.mkdtemp(); main.__file__ = plugin + "/main.py"
for version in ("1.5.9", "1.6.0"):
    json.dump({"version": version}, open(plugin + "/package.json", "w")); os.makedirs(plugin + "/bin", exist_ok=True); open(plugin + "/bin/tool", "w").write(version); os.chmod(plugin + "/bin/tool", 0o755); p._keep_version(); p._keep_version()
older = asyncio.run(p.older_version(True)); print(older); assert older == {"version": "1.5.9", "file": "GameHub-Decky-1.5.9.zip"}
with zipfile.ZipFile(home + "/Downloads/GameHub-Decky-1.5.9.zip") as z: assert z.read("GameHub/bin/tool") == b"1.5.9" and z.getinfo("GameHub/bin/tool").external_attr >> 16 & 0o111
print("Session 1.6.0 tests passed")
