"""The fault report: record144.py <chrome>. Steam's debugging door is stood in
for by a real browser with windows of the same names."""
import urllib.request, asyncio, base64, http.server, json, os, shutil, stat, subprocess, sys, tempfile, threading, time, types, zipfile
here = os.path.dirname(os.path.abspath(__file__))
root = tempfile.mkdtemp()
home = root + "/home/thaihunn"
os.makedirs(home + "/Downloads")
logs = root + "/logs"; os.makedirs(logs)
decky = types.ModuleType("decky")
decky.DECKY_USER_HOME = home; decky.DECKY_PLUGIN_VERSION = "1.4.4"; decky.DECKY_PLUGIN_SETTINGS_DIR = root + "/settings"; decky.DECKY_PLUGIN_LOG_DIR = logs
decky.logger = types.SimpleNamespace(**{n: (lambda *a, **k: None) for n in ("info", "warning", "error", "exception")})
sys.modules["decky"] = decky
sys.path[:0] = [os.path.join(here, ".."), os.path.join(here, "../py_modules")]
import main, gamehub_record as r

# what is nobody's business
assert r.clean("refresh_token=abc") == "<hidden line>"
assert r.clean("GET https://a.b/c?key=1&x=2 done") == "GET https://a.b/c?… done", r.clean("GET https://a.b/c?key=1&x=2 done")
assert "10.0.0.5" not in r.clean("from 10.0.0.5:80 to") and "10.0.1.2" not in r.clean("x 10.0.1.2 y")
# the screen, never a camera
cam = {"id": 40, "info": {"props": {"media.class": "Video/Source", "node.name": "v4l2_input.pci"}}}
assert r.gamescope_node([cam]) is None and r.gamescope_node([cam, {"id": 71, "info": {"props": {"media.class": "Video/Source", "node.name": "gamescope"}}}]) == 71 and r.gamescope_node(None) is None
# only this device is asked
for bad in ("ws://10.0.0.5:8080/x", "wss://a.b/c", "ws://127.0.0.1.evil.com/x"):
    try:
        r.Door(bad); assert False
    except ValueError:
        pass
assert "error" in r.shoot(9)[0]

pages = {"/q": "QuickAccess_uid2", "/n": "notificationtoasts_uid2", "/m": "SharedJSContext", "/g": "My mail"}
class Web(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200); self.send_header("content-type", "text/html"); self.end_headers()
        self.wfile.write(f"<title>{pages.get(self.path, '')}</title><body style='background:#123'><h1 id=x>0</h1><script>let n=0;setInterval(()=>x.textContent=++n,60)</script>".encode())
    def log_message(self, *a): pass
web = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Web); threading.Thread(target=web.serve_forever, daemon=True).start()
port = 18080 + os.getpid() % 900
r.PORT = port
r.windows.__defaults__ = (port, 2); r.shoot.__defaults__ = (port,); r.Film.__init__.__defaults__ = (port,)
at = f"http://127.0.0.1:{web.server_port}"
chrome = subprocess.Popen([sys.argv[1], "--headless=new", "--no-sandbox", "--disable-gpu", f"--remote-debugging-port={port}", f"--user-data-dir={root}/chrome", "about:blank"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(80):
        try:
            for one in "nmgq":
                urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{port}/json/new?{at}/{one}", method="PUT"), timeout=2).read()
            break
        except OSError:
            time.sleep(.25)
    for _ in range(80):
        try:
            if len(r.windows()) == 2: break
        except OSError: pass
        time.sleep(.25)
    assert sorted(one["title"] for one in r.windows()) == ["QuickAccess_uid2", "notificationtoasts_uid2"]
    shots = r.shoot()
    good = [one for one in shots if "picture" in one]
    assert good and base64.b64decode(good[0]["picture"])[:2] == b"\xff\xd8", shots

    # programs that stand in for the system's own recorder
    tools = root + "/bin"; os.makedirs(tools)
    def tool(name, text):
        open(f"{tools}/{name}", "w").write("#!/bin/bash\n" + text); os.chmod(f"{tools}/{name}", 0o755)
    tool("pw-dump", """echo '[{"id":71,"info":{"props":{"media.class":"Video/Source","node.name":"gamescope"}}}]'""")
    tool("gst-inspect-1.0", '[ "$2" = pipewiresrc ] || [ "$2" = x264enc ]')
    tool("gst-launch-1.0", 'echo "$@" > ' + root + '/words; for w in "$@"; do case "$w" in location=*) f="${w#location=}";; esac; done; trap "echo end >> $f; exit 0" INT; head -c 50000 /dev/zero > "$f"; while :; do sleep .1; done')
    os.environ["PATH"] = tools + ":" + os.environ["PATH"]

    hub = main.Plugin()
    hub.graphics = main.graphics.Graphics(home)
    hub.watcher = None
    hub.bin = os.path.join(here, "none")
    asked = []
    async def run(*args, **more):
        asked.append(args); return {"sent": True} if args[:2] == ("scan", "hand-in") else {}
    hub._run = run
    game = home + "/Games/PBZ"; os.makedirs(game)
    open(game + "/OptiScaler.ini", "w").write("[Menu]\nShortcutKey=0x2D\n[Other]\nName=secret\n")
    open(game + "/OptiScaler.log", "w").write("\n".join(["[1] start Z:\\home\\thaihunn\\Games"] + [f"[{i}] XeFG frame {i}" for i in range(4000)] + ["[9] error: token abc", "[9] Failed to load fsr4"] + ["[9] bye"] * 80))
    main.graphics.write_json(os.path.join(hub.graphics.base, "receipts", "a" * 24 + ".json"), {"state": "committed", "installId": "a" * 24, "folder": game, "files": [{"path": "dxgi.dll"}, {"path": "OptiScaler.ini"}], "app": 5, "fg": "xemfg-mod", "newOptions": "x"})
    open(logs + "/a.log", "w").write("hello /home/thaihunn/x me@mail.com\n")

    async def go():
        assert (await hub.record_film(True))["on"]
        assert (await hub.record_shot("tools"))["good"]
        await asyncio.sleep(3.5)
        now = await hub.record_film(False); print(now); assert now["screen"] and now["frames"] > 10, now
        # one that breaks is told with its place
        try:
            await hub.runtimes_done("no number")
        except ValueError:
            pass
        health = (await hub.record_health())["checks"]; print([(c["name"], c["good"]) for c in health]); assert len(health) >= 8
        return await hub.record_send({"faults": [{"atMs": int(time.time() * 1000) - 800, "text": "x"}], "sizes": {"where": home + "/a"}})
    done = asyncio.run(go()); print(done)
    assert done["sent"] and done["video"] and asked[-1][:3] == ("scan", "hand-in", "ghi loi")
    text = open(done["file"], encoding="utf-8").read(); whole = json.loads(text)
    assert "thaihunn" not in text and "me@mail" not in text and "token abc" not in text and len(text) < 8 << 20
    assert whole["graphics"][0]["ini"] == {"Menu.ShortcutKey": "0x2D"} and whole["graphics"][0]["files"]["dxgi.dll"] is None
    assert any("fsr4" in one for one in whole["graphics"][0]["log"]["told"]) and len(whole["graphics"][0]["log"]["told"]) < 20
    broke = [one for one in whole["calls"] if one["name"] == "runtimes_done"][0]; assert "main.py" in "".join(broke["where"]), broke
    assert whole["frames"] and all(base64.b64decode(one["picture"])[:2] == b"\xff\xd8" for one in whole["frames"]) and whole["pictures"] and whole["log"]
    with zipfile.ZipFile(home + "/Downloads/GameHub ghi man hinh.zip") as film:
        names = film.namelist(); assert "man-hinh.mkv" in names and film.read("man-hinh.mkv").endswith(b"end\n") and sum(n.startswith("bang/") for n in names) > 10
    assert "path=71" in open(root + "/words").read() and not os.path.exists(home + "/.cache/gamehub-recording")
    # without the system's recorder the panel is still filmed, and it says why
    os.environ["PATH"] = "/nowhere"
    async def bare():
        await hub.record_film(True); await asyncio.sleep(2); now = await hub.record_film(False); assert not now["screen"] and now["why"] == "no pw-dump" and now["frames"], now
        await asyncio.to_thread(hub.film.stop)
    asyncio.run(bare())
finally:
    chrome.kill(); chrome.wait()
print("Recorder tests passed")
