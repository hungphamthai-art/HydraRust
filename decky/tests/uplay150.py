"""What lies in a prefix for Assassin's Creed Shadows, and how it is told."""
import os, sys, tempfile, types
d = types.ModuleType("decky"); home = d.DECKY_USER_HOME = tempfile.mkdtemp(); d.logger = types.SimpleNamespace(info=print, error=print, warning=print); sys.modules["decky"] = d
here = os.path.dirname(os.path.abspath(__file__)); sys.path[:0] = [here + "/..", here + "/../py_modules"]
import main
assert main._uplay_ids()[3159330] == ["1081", "8006"]
users = home + "/.local/share/Steam/steamapps/compatdata/77/pfx/drive_c/users"
def put(path, text):
    path = os.path.join(users, path); os.makedirs(os.path.dirname(path), exist_ok=True); open(path, "w").write(text)
look = lambda: [(one["engine"], one["state"]) for one in main._record_probe(home, 3159330, 77)]
os.makedirs(users + "/steamuser"); assert look() == []
put("steamuser/AppData/Roaming/Goldberg UplayEmu Saves/8006/1.save", "x"); assert look() == [("Goldberg Uplay", "folder")], "a save is no achievement"
put("steamuser/AppData/Roaming/Goldberg UplayEmu Saves/8006/achievements.json", '{"Ach_1":{"earned":false}}'); assert look()[0][1] != "folder", look()
cfg = "steamuser/Documents/RUNE/Ubisoft Connect/achievements/%s/8006/achievements.cfg"
put(cfg % "a", '"achievements" { "1" { "earned" "0" } }'); assert ("RUNE Ubisoft", "empty") in look()
put(cfg % "a", '"achievements" { "1" { "earned" "1" }'); assert ("RUNE Ubisoft", "unknown") in look(), "half written"
put(cfg % "a", '"achievements" { "1" { "earned" "1" } }'); assert ("RUNE Ubisoft", "signals") in look()
put(cfg % "b", '"achievements" { }'); assert ("RUNE Ubisoft", "several") in look(), "two players"
import asyncio, json
plugin = main.Plugin(); plugin.beside_known = {}; plugin._shortcut_fields = lambda: {}
several = next(one for one in main._record_probe(home, 3159330, 77) if one["state"] == "several"); assert len(several["players"]) == 2 and not any(one["chosen"] for one in several["players"])
before = {path: open(os.path.join(base, path)).read() for base, _, names in os.walk(users) for path in names}
second = several["players"][0]["id"]
assert asyncio.run(plugin.choose_source(77, 3159330, "nobody")) == {"error": "not-there"}
assert asyncio.run(plugin.choose_source(77, 3159330, second)) == {}
rune = next(one for one in main._record_probe(home, 3159330, 77) if one["engine"] == "RUNE Ubisoft"); assert rune["state"] == "signals" and [one["chosen"] for one in rune["players"]] == [True, False], rune
asyncio.run(plugin.choose_source(77, 3159330, several["players"][1]["id"])); assert len(json.load(open(home + "/.config/gamehub/sync/achievement-sources.json"))) == 1, "one of each game"
found = asyncio.run(plugin.seek_sources(77, 3159330)); paths = [one["path"] for one in found["fresh"]]; assert any("achievements.json" in one for one in paths) and not any("1.save" in one or home in one for one in paths), paths
assert asyncio.run(plugin.seek_sources(77, 3159330, 9999999999))["fresh"] == []
assert main._record_probe(home, 4115450, 77) == [], "another game's are not taken"
print("Uplay 1.5.0 tests passed")
