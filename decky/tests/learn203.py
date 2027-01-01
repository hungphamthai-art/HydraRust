"""Real CLI, disposable Proton home, local Drive, simulated finder evidence.
Usage: python3 tests/learn203.py /path/to/unpacked/GameHub
"""
from pathlib import Path

fixture = Path(__file__).with_name("e2e141.py").read_text()
exec(fixture.split("# what an earlier version had learnt")[0])
try:
    data = run("sync")
    g = next(game for game in data["games"] if game["title"] == "Hades")
    print(g["game"],g["system"],g["status"],flush=True)
    if g["status"] == "needs-confirmation":
        run("confirm",g["game"])
        g = next(game for game in run("sync")["games"] if game["title"]=="Hades")
    v = g["versions"][0]
    target = Path(home)/"Another"/"4222"/"Profile1.sav"
    since = int(time.time()*1000)-1000
    put(str(target),"fresh")
    place = dict(path=str(target.parent),files=[target.name],likely=True,sure=True,payload=True)
    def mark(places):
        Path(state,"finding.json").write_text(json.dumps(dict(step="found",title=g["title"],game=g["game"],running=False,atMs=int(time.time()*1000),places=places)))
    def learn(token="-"):
        return run("learn-save",g["game"],g["system"],v["id"],str(since),token)
    mark([place,place])
    assert "token" not in learn()
    mark([place])
    preview=learn()
    print(preview,flush=True)
    assert preview["changes"]==[target.name] and target.read_text()=="fresh"
    target.write_text("later")
    assert "token" not in learn(preview["token"]) and target.read_text()=="later"
    final=learn()
    result=learn(final["token"])
    assert result==final and target.read_text()=="first",result
    assert any(f.is_file() and f.read_bytes()==b"later" for f in Path(state,"backups").rglob("*"))
    print("learn203 PASS")
finally:
    shutil.rmtree(root)
