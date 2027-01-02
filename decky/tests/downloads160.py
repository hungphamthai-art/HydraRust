"""Several downloads from begin to end, with the store's own program (a debug
build: only that one takes a server of this device). argv: gamehub-store"""
import http.server, json, os, random, subprocess, sys, tempfile, threading, time, zipfile, io
B = os.path.realpath(sys.argv[1]); H = tempfile.mkdtemp(); env = {k: v for k, v in os.environ.items() if not k.startswith("XDG_")} | {"HOME": H, "HYDRA_LOG_QUIET": "1"}
if len(sys.argv) > 2 and sys.argv[2]!="--retry": env["LD_LIBRARY_PATH"] = os.path.realpath(sys.argv[2])
def pack(files):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as z:
        for name, size in files.items(): z.writestr(name, random.Random(name).randbytes(size))
    return out.getvalue()
MB = 1 << 20
DATA = {
    "a": ("Trò Chơi A.zip", pack({"Trò Chơi A/bin/Trò Chơi A.exe": 2 * MB, "Trò Chơi A/redist/vc_redist.x64.exe": MB, "Trò Chơi A/data.pak": 240 * MB}), 40 * MB),
    "b": ("Beta.zip", pack({"Beta/BetaLauncher.exe": MB, "Beta/x64/one.exe": MB, "Beta/x64/two.exe": MB, "Beta/x64/three.exe": MB, "Beta/data.pak": 40 * MB}), MB // 2),
    "c": ("Cee.zip", pack({"Cee/Cee.exe": MB, "Cee/data.pak": 30 * MB}), 3 * MB),
    "d": ("Dee.zip", pack({"Dee/Dee.exe": MB, "Dee/data.pak": 5 * MB})[: 3 * MB], 3 * MB),  # cut off: it can't be unpacked
    "e": ("Eee.zip", pack({"Eee/readme.txt": MB}), 3 * MB),
}
class Web(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        name, data, speed = DATA[self.path.strip("/")]; begin, end = 0, len(data) - 1
        if self.headers.get("Range"):
            a, b = self.headers["Range"].split("=")[1].split("-"); begin, end = int(a or 0), min(int(b or end), end)
        self.send_response(206); self.send_header("Content-Type", "application/zip"); self.send_header("Accept-Ranges", "bytes"); self.send_header("ETag", f'"{len(data)}"')
        from urllib.parse import quote
        self.send_header("Content-Disposition", f"attachment; filename*=UTF-8''{quote(name)}"); self.send_header("Content-Length", str(end - begin + 1)); self.send_header("Content-Range", f"bytes {begin}-{end}/{len(data)}"); self.end_headers()
        if self.command == "HEAD": return
        for at in range(begin, end + 1, speed // 20):
            try: self.wfile.write(data[at:min(at + speed // 20, end + 1)])
            except OSError: return
            time.sleep(.05)
    do_HEAD = do_GET
web = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Web); web.daemon_threads = True; threading.Thread(target=web.serve_forever, daemon=True).start(); URL = f"http://127.0.0.1:{web.server_port}/"
class Store:
    def __init__(self):
        self.p = subprocess.Popen([B], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True); self.events, self.answers, self.n = [], {}, 0
        threading.Thread(target=self.read, daemon=True).start()
    def read(self):
        for line in self.p.stdout:
            one = json.loads(line)
            if "event" in one: self.events.append(one)
            else: self.answers[one["id"]] = one
    def ask(self, what, with_={}, seconds=60):
        self.n += 1; n = self.n; self.p.stdin.write(json.dumps({"id": n, "do": what, "with": with_}) + "\n"); self.p.stdin.flush(); end = time.time() + seconds
        while n not in self.answers:
            assert time.time() < end, what
            time.sleep(.01)
        one = self.answers.pop(n)
        if "error" in one: print(what,one["error"],flush=True)
        return one.get("answer", {"error": one.get("error")})
    def list(self): return {one["objectId"]: one for one in self.ask("downloads")}
    def until(self, what, test, seconds=90):
        end, seen = time.time() + seconds, None
        while time.time() < end:
            seen = self.list(); check(seen)
            if test(seen): return seen
            time.sleep(.15)
        raise AssertionError(what + ": " + json.dumps({k: (v["step"], v["part"], v["error"], v["offer"]) for k, v in seen.items()}, ensure_ascii=False))
TITLES = {"a": "Trò Chơi A", "b": "Beta", "c": "Cee", "d": "Dee", "e": "Eee"}; game = lambda n: {"shop": "steam", "objectId": n, "title": TITLES[n]}
def check(seen):
    """At every look: no one has another's name, file or numbers."""
    for name, one in seen.items():
        assert one["title"] == TITLES[name], one
        if one["step"] != "loading": assert one["speed"] is None and one["leftMs"] is None, one  # T09: nothing of the phase before
        if one["part"] is not None: assert 0 <= one["part"] <= 1, one
        if one["leftMs"] is not None: assert one["leftMs"] >= 0, one
        for program in (one.get("offer") or {}).get("programs", []): assert DATA[name][0][:-4] in program["path"], one
    assert len({one["task"] for one in seen.values()}) == len(seen)
if __name__=="__main__" and "--retry" in sys.argv:
    import shutil
    from pathlib import Path
    def launch(n):
        return s.ask("start-from",{**game(n),"url":URL+n})
    def finished(n):
        row=s.until(n+" finished",lambda d:n in d and d[n]["step"]=="done" and d[n]["offer"] and d[n]["offer"].get("programs"))[n]
        assert not row["error"] and Path(row["offer"]["programs"][0]["path"]).is_file()
        return row
    def stop():
        s.p.stdin.close()
        s.p.wait(20)
    def erase(one):
        path=Path(one["folder"]).resolve()
        assert path.is_relative_to(Path(H).resolve()) and path!=Path(H).resolve()
        shutil.rmtree(path)
    DATA["c"]=("Cee.zip",pack({"Cee/Cee.exe":MB,"Cee/data.pak":3*MB}),2*MB)
    s=Store()
    try:
        assert "error" not in launch("c")
        assert launch("c").get("error")=="already-loading"
        first=finished("c")
        erase(first)
        assert s.list()["c"]["offer"]["gone"]
        print("external removal invalidated cached EXE",flush=True)
        assert "error" not in s.ask("retry-download",first)
        assert s.ask("cancel",first).get("error")=="stale-task"
        second=finished("c")
        assert first["task"]!=second["task"]
        assert not any(x["objectId"]=="c" for x in s.ask("hide",second))
        stop()
        s=Store()
        assert "c" not in s.list()
        assert "error" not in launch("c")
        third=finished("c")
        assert third["folder"]!=second["folder"] and Path(second["folder"]).exists()
        print("hidden completed task after restart, separate folder and stale cancel PASS",flush=True)
        assert "error" not in s.ask("cancel",third)
        assert "c" not in s.list()
        assert "error" not in launch("c")
        fourth=finished("c")
        assert not Path(third["folder"]).exists()
        assert fourth["task"]!=third["task"]
        erase(fourth)
        stop()
        s=Store()
        assert "error" not in launch("c")
        assert finished("c")["task"]!=fourth["task"]
        print("delete in app, delete outside app and restart PASS",flush=True)
        assert s.ask("at-once",{"count":1})["atOnce"]==1
        assert "error" not in launch("b")
        assert "error" not in launch("e")
        s.until("one waits",lambda d:"e" in d and d["e"]["step"]=="queued",15)
        assert launch("e").get("error")=="already-queued"
        s.ask("pause",game("b"))
        s.until("paused",lambda d:d["b"]["step"]=="paused")
        assert launch("b").get("error")=="already-paused"
        print("queued and paused tasks remain visible PASS",flush=True)
    finally:
        if s.p.poll() is None:
            stop()
        web.shutdown()
        shutil.rmtree(H,ignore_errors=True)
    sys.exit(0)
s = Store()
for name in "abc": assert "error" not in s.ask("start-from", {**game(name), "url": URL + name}), name
seen = s.until("two load and one waits", lambda d: sum(x["step"] == "loading" for x in d.values()) == 2 and d["c"]["step"] == "queued", 15); assert s.ask("state")["atOnce"] == 2
assert s.ask("at-once", {"count": 9})["error"]; s.ask("at-once", {"count": 3}); s.until("the third goes too", lambda d: d["c"]["step"] in ("loading", "unpack-queued", "unpacking", "done"), 15)
# A is unpacked while B is held and goes on: what A was stays
s.until("a came down", lambda d: d["a"]["step"] in ("unpacking", "unpack-queued", "done"))
s.ask("pause", game("b")); held = s.list(); assert held["b"]["step"] == "paused" and held["a"]["step"] != "paused", held
assert s.ask("cancel", game("a")).get("error") == "still-unpacking" or s.list()["a"]["step"] == "done"
s.ask("resume", game("b")); assert s.list()["a"]["step"] in ("unpacking", "unpack-queued", "done")
seen = s.until("all are unpacked", lambda d: all(x["step"] == "done" and x["offer"] for x in d.values()), 200)
assert seen["a"]["offer"]["sure"] and seen["a"]["offer"]["programs"][0]["below"].endswith("Trò Chơi A.exe"), seen["a"]
assert len(seen["b"]["offer"]["programs"]) == 3, seen["b"]; assert seen["c"]["offer"]["programs"][0]["below"].endswith("Cee.exe")
ends = [e["game"] for e in s.events if e["event"] == "unpacked"]; assert sorted(ends) == ["steam:a", "steam:b", "steam:c"], ends
# the second is chosen first; the other stays what it is
chosen = seen["c"]["offer"]["programs"][0]["path"]; assert s.ask("choose", {**game("c"), "program": chosen})["program"] == chosen; now = s.list(); assert now["c"]["program"] == chosen and now["a"]["offer"] == seen["a"]["offer"]
# T07: what can't be unpacked is never ready, and that isn't forgotten
s.ask("start-from", {**game("d"), "url": URL + "d"}); s.until("d is broken", lambda d: d["d"]["step"] == "done" and d["d"]["error"] == "unpack-failed")
s.ask("start-from", {**game("e"), "url": URL + "e"}); s.until("e has no program", lambda d: d["e"]["offer"] == {"programs": [], "sure": False, "total": 0})
s.p.stdin.close(); s.p.wait(20)
s = Store(); again = s.until("all is known again", lambda d: len(d) == 5 and d["a"]["offer"]); assert again["d"]["error"] == "unpack-failed" and again["a"]["offer"] == seen["a"]["offer"], again
# T05: tried again it is a new task, and the old failure is gone
before = again["d"]["task"]; s.ask("cancel", game("d")); DATA["d"] = ("Dee.zip", pack({"Dee/Dee.exe": MB}), 3 * MB); s.ask("start-from", {**game("d"), "url": URL + "d"}); new = s.until("d is whole", lambda d: d["d"]["step"] == "done" and d["d"]["offer"]); assert new["d"]["task"] != before and new["d"]["error"] is None
# off the list: the files stay
assert "e" not in {one["objectId"] for one in s.ask("hide", game("e"))}; assert os.path.isdir(new["d"]["folder"])
# killed while it unpacks: it is done again, not taken for whole
s.ask("cancel", game("a")); s.ask("start-from", {**game("a"), "url": URL + "a"}); s.until("a is unpacked", lambda d: d["a"]["step"] == "unpacking", 120); s.p.kill(); s.p.wait()
s = Store(); s.until("and again", lambda d: d["a"]["step"] == "done" and d["a"]["offer"] and d["a"]["offer"]["programs"], 120)
s.p.stdin.close(); s.p.wait(20); print("Downloads 1.6.0 passed")
# what left the list is written down; one that was only lost comes back (1.8.x)
ours = next(os.path.join(a, "store-downloads.json") for a, _, f in os.walk(H) if "store-downloads.json" in f)
left = json.load(open(ours.replace(".json", "-left.json")))["left"]; assert ("Eee", "hidden") in [(x["title"], x["why"]) for x in left], left
had = json.load(open(ours)); json.dump([x for x in had if not x.endswith(":b")], open(ours, "w"))
s = Store(); assert "b" in s.until("b is back", lambda d: "b" in d, 15)
bad = s.ask("start-from", {"shop": "steam", "objectId": "zz", "title": "Zed", "url": "http://127.0.0.1:1/none"}); print("bad start:", bad if "error" in bad else [x["error"] for x in bad if x["objectId"] == "zz"])
now = s.ask("left"); seen = s.list; assert "zz" in {x["objectId"] for x in s.ask("downloads")} or now[0]["title"] == "Zed", now
s.p.stdin.close(); s.p.wait(20); print("downloads 1.8 passed")
