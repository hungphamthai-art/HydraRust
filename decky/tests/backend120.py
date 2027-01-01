"""What a report says of a save, and what it leaves out."""
import asyncio, json, os, sys, tempfile, types, zlib, random
home = os.path.realpath(tempfile.mkdtemp())
decky = types.ModuleType("decky")
decky.DECKY_USER_HOME = home
decky.DECKY_PLUGIN_DIR = decky.DECKY_PLUGIN_SETTINGS_DIR = decky.DECKY_PLUGIN_RUNTIME_DIR = home
decky.logger = types.SimpleNamespace(info=print, warning=print, error=print)
sys.modules["decky"] = decky
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import main

kind = main._kind
random.seed(1)
locked = bytes(random.randrange(256) for _ in range(65536))
for head, wanted in ((b"GVAS\x02", "Unreal"), (b"BND4", "FromSoftware"), (b'{"a":1}', "JSON"), (b"<a/>", "XML"), (b"", "empty"),
                     (zlib.compress(b"abc" * 99), "zlib"), (b"a=1\r\n", "text"), (b"\0\1\2" * 3000, "binary"), (locked, "locked")):
    assert kind(head) == wanted, (head[:9], kind(head))
prefix = f"{home}/.local/share/Steam/steamapps/compatdata/3000000001"
save = f"{prefix}/pfx/drive_c/users/steamuser/Saved Games/Trò chơi é"
os.makedirs(save)
open(f"{prefix}/version", "w").write("GE-Proton10-4\n")
open(f"{save}/a b.sav", "wb").write(b"GVAS123")
open(f"{save}/token.json", "w").write('{"secret":"NEVER"}')
os.symlink("/etc/passwd", f"{save}/link")
game = f"{home}/Games/Dispatch/Dispatch.exe"
os.makedirs(os.path.dirname(game)); open(game, "w").write("x")
plugin = main.Plugin()
seen = asyncio.run(plugin.diagnose(f'"{game}"', 3000000001, [save, "/etc", "/root"]))
assert seen["program"] and seen["folder"] and seen["prefix"] and seen["proton"] == "GE-Proton10-4", seen
assert [(one["file"], one["kind"]) for one in seen["files"]] == [("a b.sav", "Unreal")], seen["files"]
gone = asyncio.run(plugin.diagnose("/nowhere/a.exe", 5, []))
assert not gone["program"] and not gone["prefix"] and gone["files"] == []
report = {"exe": game, "a": "C:\\Users\\Someone\\Saved Games", "b": "76561197960271872/x", "c": "userdata/12345/7", "d": "me@mail.com", "e": "drive_c/users/steamuser/x"}
kept = asyncio.run(plugin.keep_diagnosis("Trò: chơi/..", report))
text = open(kept["file"], encoding="utf-8").read()
assert os.path.dirname(kept["file"]) == f"{home}/Downloads"
for word in (home, "Someone", "76561197960271872", "12345", "me@mail.com"):
    assert word not in text, word
assert "steamuser" in text and json.loads(text)["exe"].startswith("~/Games")
print("Backend tests passed")
