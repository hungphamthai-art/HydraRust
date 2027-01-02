"""What came with 1.4.1 in the backend beside graphics141.py: why a save isn't
there, what fills a drive, reports that wait, the brought runtimes.

python3 tests/backend141.py [GameHub-Runtime.zip]"""
import asyncio, json, os, shutil, sys, tempfile, time, types, zipfile

home = os.path.realpath(tempfile.mkdtemp(prefix="gh141-"))
said, logged = [], []
decky = types.ModuleType("decky")
decky.DECKY_USER_HOME = home
decky.DECKY_PLUGIN_VERSION = "1.4.1"
decky.DECKY_PLUGIN_SETTINGS_DIR = home + "/settings"
decky.logger = types.SimpleNamespace(info=lambda *a: None, warning=lambda *a: None, error=lambda *a: logged.append(a[0] % a[1:]))


async def emit(*a):
    said.append(a)


decky.emit = emit
sys.modules["decky"] = decky
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import main


def put(path, text="x", when=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)
    if when:
        os.utime(path, (when, when))


state = main.Plugin._place_state
save = home + "/pfx/drive_c/users/steamuser/Saved Games/PBZ"
os.makedirs(save)
assert state(save)["state"] == "empty", "made, and nothing saved yet"
put(save + "/steam.dll"), put(save + "/libx.so.6"), put(save + "/run.log")
assert state(save)["state"] == "empty", "a library is no save"
put(save + "/slot2.sav", "22", 2000), put(save + "/slot1.sav", "1", 1000)
found = state(save)
assert (found["state"], found["count"], found["bytes"], found["newestMs"]) == ("ok", 2, 3, 2000000), found
assert [f["name"] for f in found["files"]] == ["slot2.sav", "slot1.sav"]
assert state(home + "/nowhere")["state"] == "gone"
assert state("/run/media/deck/NOCARD/saves")["state"] == "drive", "a drive that isn't connected is not a lost save"
if os.geteuid():
    os.chmod(save, 0)
    assert state(save)["state"] == "denied"
    os.chmod(save, 0o755)

assert state(home + "/pfx")["prefixOnly"]
alias = home + "/linked-folder"
os.symlink(save, alias)
assert state(alias)["real"] == state(save)["real"]
os.unlink(alias)
assert state(alias)["state"] == "gone" and state(save)["count"] == 2

# what fills the drive: hard links count once, and nothing twice
steam = home + "/.local/share/Steam/steamapps"
big = "x" * (1 << 20)
put(steam + "/common/A/data.pak", big), put(steam + "/compatdata/1/pfx/x", big), put(steam + "/shadercache/1/x", big)
os.link(steam + "/common/A/data.pak", steam + "/common/A/again.pak")
put(home + "/Games/B/b.pak", big)
drives = main.Plugin._disk_parts([home + "/Games/B", steam + "/common/A", home])["drives"]
own = next(d for d in drives if d["home"])
near = lambda n, mb: abs(n - (mb << 20)) < (200 << 10)
assert near(own["game"], 2) and near(own["prefix"], 1) and near(own["cache"], 1), own
assert own["used"] + own["free"] == own["total"] and own["other"] == own["used"] - own["game"] - own["prefix"] - own["cache"]


async def run():
    p = main.Plugin()
    p.graphics = main.graphics.Graphics(home)
    p.graphics_lock = asyncio.Lock()
    p.graphics_jobs, p.playing = {}, None
    p.graphics_left = {"waiting": [], "undone": [{"installId": "x"}]}

    # a page's mistake: where, which version, and nothing of the user's
    await p.page_problem("downloads", f"TypeError at {home}/x token=abc123 a@b.com", "GH-1AB")
    assert logged[-1] == "page_problem route=downloads version=1.4.1 code=GH-1AB: TypeError at ~/x token=<hidden> <email>", logged[-1]

    # a report that can't be sent is kept once, and tried again later each time
    tries, online = [], False

    async def fake(*args, **more):
        tries.append(args)
        return {"sent": True} if online else {"error": "offline"}

    p._run = fake
    kept = await p.keep_diagnosis("God of War", {"a": home})
    assert kept["sent"] is False
    await p.keep_diagnosis("God of War", {"a": home})
    waiting = json.load(open(p._reports_file()))
    assert len(waiting) == 1 and next(iter(waiting.values()))["tries"] == 0
    real, clock = asyncio.sleep, [time.time()]
    count = [0]

    async def quick(seconds):
        count[0] += 1
        clock[0] += seconds
        if count[0] > 400:
            raise asyncio.CancelledError
        await real(0)

    main.asyncio.sleep, main.time.time, before = quick, lambda: clock[0], main.time.time
    tries.clear()
    try:
        await p._send_reports()
    except asyncio.CancelledError:
        pass
    # 400 looks of 15 seconds are 100 minutes: 30 s, 2 min, 10 min, 1 h
    assert len(tries) == 4, len(tries)
    online, count[0] = True, 0
    tries.clear()
    try:
        await p._send_reports()
    except asyncio.CancelledError:
        pass
    assert len(tries) == 1 and json.load(open(p._reports_file())) == {}
    main.asyncio.sleep, main.time.time = real, before

    # graphics through the page's calls
    assert (await p.graphics_look(home + "/none.exe"))["error"] == "EXE_LOST"
    first = await p.graphics_state()
    assert first["left"]["undone"] and not (await p.graphics_state())["left"]["undone"], "told once"
    job = await p.graphics_scan([{"key": "a", "program": ""}, {"key": "b", "program": home + "/none.exe"}])
    for _ in range(50):
        await real(0.02)
        if any(s[0] == "graphics_progress" and s[1].get("done") for s in said):
            break
    mine = [s[1] for s in said if s[0] == "graphics_progress" and s[1]["jobId"] == job["jobId"]]
    assert [m.get("scanned") for m in mine] == [1, 2, None] and mine[-1]["done"], mine
    assert (await p.graphics_import(home + "/none.zip"))["error"] == "NO_FILE"
    wrong = home + "/wrong.zip"
    with zipfile.ZipFile(wrong, "w") as out:
        out.writestr("packages/vc_redist.x64.exe", "MZ not it")
    assert (await p.graphics_import(wrong))["error"] == "PACKAGE_UNKNOWN"
    assert not os.listdir(home + "/.local/share/gamehub/runtimes")
    if len(sys.argv) > 1:
        done = await p.graphics_import(sys.argv[1])
        assert sorted(done["added"]) == ["directx_Jun2010_redist.exe", "vc_redist.x64.exe", "vc_redist.x86.exe"], done
        asked = []
        main.Plugin._bring = staticmethod(lambda *a: asked.append(a))
        ready = await p.prepare_runtimes(5, "/x/game.exe", [], ["vc64", "vc86", "dx9"])
        assert ready["count"] == 4 and not asked, "nothing is downloaded when the package was brought"


try:
    asyncio.run(run())
finally:
    shutil.rmtree(home, ignore_errors=True)
print("Backend 1.4.1 tests passed", "with the real runtimes" if len(sys.argv) > 1 else "")
