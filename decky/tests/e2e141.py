"""The packed gamehub-sync with a made-up Bazzite home, a folder for Drive and
programs that stand in for games: what closing one says, what Proton's
libraries do, and the repair.

python3 tests/e2e141.py <unpacked plugin folder>"""
import glob, json, os, shutil, struct, subprocess, sys, tempfile, threading, time

BIN = os.path.realpath(sys.argv[1]) + "/bin"
root = os.path.realpath(tempfile.mkdtemp(prefix="gh-e2e-"))
home, cloud = root + "/home", root + "/cloud"
steam = home + "/.local/share/Steam"
state = home + "/.config/gamehub/sync"
for path in (cloud, state, steam + "/steamapps/common", steam + "/userdata/5/config"):
    os.makedirs(path)
os.symlink(BIN + "/manifest.yaml", state + "/manifest.yaml")
env = {k: v for k, v in os.environ.items() if k != "XDG_CONFIG_HOME"} | {"HOME": home}
GAMES = {3000000001: ("God of War", "Games/God of War/GoW.exe"), 3000000002: ("Hades", "Games/Hades/Hades.exe"), 3000000003: ("Phantom Blade Zero", "Games/PBZ/PBZ.exe")}
rows = b""
for at, (id_, (title, exe)) in enumerate(GAMES.items()):
    os.makedirs(os.path.dirname(f"{home}/{exe}"))
    shutil.copy("/bin/bash", f"{home}/{exe}")
    rows += b"\0" + str(at).encode() + b"\0\x02appid\0" + struct.pack("<I", id_) + b"\x01AppName\0" + title.encode() + b'\0\x01Exe\0"' + f"{home}/{exe}".encode() + b'"\0\x08'
open(steam + "/userdata/5/config/shortcuts.vdf", "wb").write(b"\0shortcuts\0" + rows + b"\x08\x08")
drive = lambda id_: f"{steam}/steamapps/compatdata/{id_}/pfx/drive_c"
user = lambda id_: drive(id_) + "/users/steamuser"


def put(path, text, old=False):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)
    if old:
        os.utime(path, (time.time() - 900,) * 2)


def run(*words):
    out = subprocess.run([BIN + "/gamehub-sync", "--json", "--store", cloud, *words], env=env, capture_output=True, text=True, timeout=120)
    return json.loads(out.stdout.strip().splitlines()[-1]) if out.stdout.strip() else {"error": out.stderr}


GOW, HADES, PBZ = GAMES
gow = user(GOW) + "/Saved Games/God of War/1/save.dat"
hades = user(HADES) + "/Documents/Saved Games/Hades/Profile1.sav"
put(gow, "first", True), put(hades, "first", True)
for id_ in GAMES:
    os.makedirs(user(id_) + "/AppData/Local", exist_ok=True)
# what an earlier version had learnt
bad = [drive(PBZ) + "/openxr", drive(PBZ) + "/vrclient", drive(PBZ) + "/Program Files (x86)/Steam"]
put(bad[0] + "/wineopenxr64.json", "{}", True), put(bad[1] + "/bin/vrclient.dll", "x", True), put(bad[1] + "/bin/vrclient_x64.dll", "x", True)
put(bad[2] + "/Steam.dll", "x", True), put(bad[2] + "/GameOverlayRenderer64.dll", "x", True)
json.dump({"suggested": {"some-game": bad}, "folders": {"other-game": bad[:2], "mine": [os.path.dirname(gow)]}, "base": {}, "lastSyncMs": 0, "confirmed": [], "ignored": []}, open(state + "/state.json", "w"))
os.makedirs(state + "/x", exist_ok=True)
plan = run("repair", "plan")["plan"]
assert len(plan["unlinked"]) == 2 and "repair.json" not in os.listdir(state), plan
first = run("sync")
assert not first.get("error"), first
done = run("repair")["repair"]
assert {one["from"] for one in done["unlinked"]} == {"suggested", "folders"}, done
kept = json.load(open(state + "/state.json"))
assert "some-game" not in kept["suggested"] and "other-game" not in kept["folders"] and "mine" in kept["folders"]
assert run("repair", "undo")["back"] == 4 and run("repair", "undo")["back"] == 0
kept = json.load(open(state + "/state.json"))
for name in ("some-game", "other-game", "mine"):
    kept["suggested"].pop(name, None), kept["folders"].pop(name, None)
json.dump(kept, open(state + "/state.json", "w"))
print("repair ok:", sum(len(one["paths"]) for one in done["unlinked"]), "places unlinked and back")
titles = {g["title"]: g["status"] for g in run("sync")["games"]}
print("saves:", titles)
for g in run("status")["games"]:
    if g["status"] == "needs-confirmation":
        run("confirm", g["game"])
run("sync")

lines = []
watch = subprocess.Popen([BIN + "/gamehub-sync", "--json", "--store", cloud, "watch"], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
threading.Thread(target=lambda: [lines.append((time.time(), json.loads(row))) for row in watch.stdout if row.startswith("{")], daemon=True).start()


def play(id_, script):
    exe = f"{home}/{GAMES[id_][1]}"
    # Steam's own mark of a game added by hand
    more = {"STEAM_COMPAT_DATA_PATH": f"{steam}/steamapps/compatdata/{id_}", "SteamGameId": str((id_ << 32) | 0x2000000)}
    return subprocess.Popen([exe, "-c", script + "\nexit 0"], env={**env, **more})


def wait(kind, title, since, most=60):
    end = time.time() + most
    while time.time() < end:
        for at, one in list(lines):
            if at >= since and kind in one and one[kind]["title"] == title:
                return at, one[kind]
        time.sleep(0.2)
    raise AssertionError(f"no {kind} of {title}: {[row for _, row in lines][-12:]}")


def closed(title, since):
    game = lambda one: one.get("game") and one["game"]["title"] == title and one["game"]["step"] == "closed"
    end = time.time() + 60
    while time.time() < end:
        for at, one in list(lines):
            if at >= since and game(one):
                return at, one["game"]
        time.sleep(0.2)
    raise AssertionError(f"{title} never closed: {[row for _, row in lines][-12:]}")


try:
    time.sleep(7)
    # a save, and one more write after the game is gone: it is waited for
    t = time.time()
    play(GOW, f"sleep 12; echo played > '{gow}'").wait()
    after = threading.Thread(target=lambda: [time.sleep(3.5), put(gow, "played, the last words"), time.sleep(1), put(gow, "played, the very last words")])
    after.start()
    at, gone = closed("God of War", t)
    end, said = wait("finished", "God of War", t)
    after.join()
    print("closed -> finished %.1f s:" % (end - at), said["status"], said["verifiedRemote"])
    assert said["session"] == gone["session"] and said["status"] == "synced" and said["verifiedRemote"] and said["revision"], said
    assert wait("job", "God of War", t)[1]["job"] == said["job"]
    newest = next(g for g in run("status")["games"] if g["title"] == "God of War")
    assert newest["status"] == "synced", newest

    # nothing changed: another time, and it says so
    t = time.time()
    play(GOW, "sleep 10").wait()
    _, again = wait("finished", "God of War", t)
    assert again["status"] == "unchanged" and again["session"] != said["session"], again
    print("again:", again["status"])

    # B runs while A is sent: each has its own end
    t = time.time()
    a = play(GOW, f"sleep 9; echo a >> '{gow}'")
    b = play(HADES, f"sleep 15; echo b >> '{hades}'")
    a.wait(), b.wait()
    _, one = wait("finished", "God of War", t)
    _, two = wait("finished", "Hades", t)
    print("two games:", one["status"], two["status"])
    assert (one["status"], two["status"]) == ("synced", "synced") and one["session"] != two["session"] and one["job"] != two["job"]

    # Phantom Blade Zero: Proton writes its libraries while it runs
    t = time.time()
    copy = f"for f in '{bad[0]}/wineopenxr64.json' '{bad[1]}/bin/vrclient.dll' '{bad[1]}/bin/vrclient_x64.dll' '{bad[2]}/Steam.dll' '{bad[2]}/GameOverlayRenderer64.dll'; do echo new > \"$f\"; done"
    play(PBZ, f"sleep 8; {copy}; sleep 14").wait()
    _, none = wait("finished", "Phantom Blade Zero", t)
    kept = json.load(open(state + "/state.json"))
    assert none["status"] == "no-save" and not kept["suggested"] and not any("PBZ" in str(v) or str(PBZ) in str(v) for v in kept["folders"].values()), (none, kept["suggested"], kept["folders"])
    print("PBZ with only Proton's files:", none["status"], "- suggestions:", kept["suggested"])
    # and then it really saves
    t = time.time()
    slot = user(PBZ) + "/AppData/Local/PBZ/Saved/SaveGames"
    play(PBZ, f"sleep 8; {copy}; mkdir -p '{slot}'; echo GVAS > '{slot}/Slot1.sav'; sleep 14").wait()
    _, found = wait("finished", "Phantom Blade Zero", t)
    kept = json.load(open(state + "/state.json"))
    places = [p for v in [*kept["suggested"].values(), *kept["folders"].values()] for p in v if str(PBZ) in p]
    # a rule or the shortcut's own name may know it already: then it is synced
    own = [g for g in run("status")["games"] if g["title"] == "Phantom Blade Zero"]
    places = places or [p for g in own for p in g["places"]]
    print("  it ended as", found["status"], [(g["status"], g["localFiles"]) for g in own])
    print("PBZ after a true save:", [p.split("drive_c/")[1] for p in places])
    assert places and all("PBZ/Saved" in p for p in places), places
    assert all(os.path.isfile(p) for p in glob.glob(bad[1] + "/bin/*")), "no file was deleted"

    # Drive is gone
    t = time.time()
    os.rename(cloud, cloud + "-off")
    open(cloud, "w").write("not a folder")
    play(GOW, f"sleep 9; echo offline >> '{gow}'").wait()
    _, lost = wait("finished", "God of War", t, 90)
    print("without Drive:", lost["status"], lost["verifiedRemote"])
    assert lost["status"] in ("offline", "failed") and not lost["verifiedRemote"], lost
finally:
    watch.kill()
    shutil.rmtree(root, ignore_errors=True)
print("End-to-end 1.4.1 passed")
