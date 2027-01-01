"""1.8.0: this device against the door of Game Hub on a PC, the same code the
app has (crates/hub-remote, example `remote`). argv: gamehub-sync, then the
program that is the door, with `wine` before it for the one of Windows."""
import hashlib, json, os, subprocess, sys, tempfile, threading, urllib.request
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../py_modules"))
import gamehub_pc as g
SYNC, DOOR = sys.argv[1], sys.argv[2:]
windows = DOOR[0] == "wine"
data = tempfile.mkdtemp(); pc = subprocess.Popen([*DOOR, ("Z:" + data.replace("/", "\\")) if windows else data], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8", env={**os.environ, "LC_ALL": "C.UTF-8", "WINEDEBUG": "-all"})
import atexit; atexit.register(pc.kill)
assert "Ready" in pc.stdout.readline().title()
def near(*words):
    pc.stdin.write(" ".join(words) + "\n"); pc.stdin.flush(); return pc.stdout.readline().strip()
def key(folder): subprocess.run([SYNC, "--json", "device-key", folder], check=True, capture_output=True)
def fails(word, run):
    try: run()
    except g.PcError as error: assert str(error) == word, (str(error), word); return
    raise SystemExit(f"no {word}")
home = tempfile.mkdtemp(); places = lambda uuid: [("lan", "127.0.0.1")]
me = g.Pc(home, places, key); U = "pc-1"
fails("not-paired", lambda: me.ask(U, "state"))
# nobody begins while the page is closed
near("shut"); fails("pair-closed", lambda: me.meet(U, "GPD WIN 5"))
near("open"); code = me.meet(U, "GPD WIN 5")["code"]
assert len(code) == 6 and me.met()["stage"] == "waiting" and "GPD WIN 5" in near("who")
wrong = "000000" if code != "000000" else "111111"
assert near("type", wrong) == "Ok(false)"
assert near("type", code) == "Ok(true)"; near("right", "power", "off")
assert me.met()["stage"] == "accepted"; near("shut")
assert os.stat(home + "/.config/gamehub/pc/device.key").st_mode & 0o77 == 0
state = me.ask(U, "state"); assert state["protocol"] == 1 and state["rights"]["play"] and not state["rights"]["files"], state
# another device with a key of its own gets nowhere, whatever it asks
other = g.Pc(tempfile.mkdtemp(), places, key); other.own(); other._keep(me.known())
for what in ("state", "library", "power", "files/list", "shot"): other._keep(me.known()); fails("not-paired", lambda: other.ask(U, what, {"what": "off", "sure": []}))
# a PC that isn't the one that was met
stranger = g.Pc(home, places, key); stranger.known = lambda: {U: {"pin": "0" * 64}}; fails("other-pc", lambda: stranger.ask(U, "state"))
found = me.ask(U, "library")["games"]; assert windows or found == []; assert all("folder" not in one for one in found)
fails("no-game", lambda: me.ask(U, "launch", {"id": "C:\\windows\\system32\\cmd.exe"}))
fails("unknown", lambda: me.ask(U, "run", {"cmd": "calc"})); fails("unknown", lambda: me.ask(U, "sync", {"words": ["status"]})); fails("no-such-key", lambda: me.ask(U, "keys", {"name": "ctrl-alt-del"}))
for what in ("power", "files/list", "folders", "shot"): fails("no-right", lambda: me.ask(U, what, {"what": "off", "sure": []}))
for right in ("files", "power", "shot"): near("right", right, "on")
# off: asked first, and nothing happened
assert me.ask(U, "power", {"what": "off"}) == {"confirm": True, "holds": []}
# files: only below a folder that was given at the PC
fails("no-folder", lambda: me.ask(U, "files/list", {"folder": "x", "path": ""})); assert me.ask(U, "folders")["folders"] == []
given = tempfile.mkdtemp(); data = os.urandom(3 << 20); open(given + "/phim hè.bin", "wb").write(data); open(os.path.dirname(given) + "/outside.txt", "w").write("no")
near("give", ("Z:" + given.replace("/", "\\")) if windows else given); F = me.ask(U, "folders")["folders"][0]["id"]
assert [one["name"] for one in me.ask(U, "files/list", {"folder": F, "path": ""})["files"]] == ["phim hè.bin"]
here = tempfile.mkdtemp(); parts = []; me.fetch(U, F, "phim hè.bin", here, parts.append); assert open(here + "/phim hè.bin", "rb").read() == data
open(here + "/gửi.bin", "wb").write(data[::-1]); me.send(U, F, "gửi.bin", here + "/gửi.bin"); assert open(given + "/gửi.bin", "rb").read() == data[::-1]
for path in ("../outside.txt", "..\\outside.txt", "/etc/passwd", "C:\\windows\\win.ini"):
    try: me.ask(U, "files/list", {"folder": F, "path": path}); raise SystemExit("got out: " + path)
    except g.PcError: pass
# paused at the PC: nothing goes, and then it does again
near("pause"); fails("paused", lambda: me.ask(U, "state")); near("resume"); me.ask(U, "state")
text = "Đường dẫn trò chơi"
if windows:
    print("text:", me.ask(U, "text", {"text": text}), "windows:", [w["program"] for w in me.ask(U, "windows")["windows"]])
    shot = me.ask(U, "shot", seconds=30); assert shot["name"].endswith(".png")
# many at once
bad = []
def many():
    try: me.ask(U, "state")
    except g.PcError as error: bad.append(str(error))
all_ = [threading.Thread(target=many) for _ in range(12)]; [t.start() for t in all_]; [t.join() for t in all_]; assert not bad, bad
notes = near("notes"); assert text not in notes and "cmd.exe" not in notes
near("remove"); fails("not-paired", lambda: me.ask(U, "state")); assert me.known() == {}
print("pc180: PASS")
