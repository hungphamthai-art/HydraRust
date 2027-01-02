"""Check launch decisions and full-package integrity without accessing user data."""
import asyncio, json, sys, tempfile, types, zipfile
from pathlib import Path
from unittest.mock import AsyncMock
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))

async def run(root):
    sys.modules["decky"]=types.SimpleNamespace(DECKY_USER_HOME=str(root))
    import main
    p=main.Plugin()
    p._settings=lambda: {"auto":True}
    p.learning=p.playing=None
    def result(status,**kwargs):
        return dict(games=[dict(game="demo",system="windows",status=status,**kwargs)])
    ready=result("synced",localFiles=2)
    p._run=AsyncMock(side_effect=[result("cloud-newer",versions=[dict(newest=True)]),ready,ready])
    assert (await p.launch_check("demo","windows"))["ready"]
    assert [c.args for c in p._run.call_args_list]==[(a,"demo") for a in ("status","sync","status")]
    for failure in ({"offline":"offline"},result("conflict"),result("cloud-newer",versions=[]),
                    result("synced",localFiles=2,parted=True),result("local-newer",versions=[dict(newest=True)]*2)):
        p._run=AsyncMock(return_value=failure)
        assert (await p.launch_check("demo","windows"))["error"]
        assert p._run.await_count==1
    p.learning=True
    assert (await p.launch_check("demo","windows"))["skip"]
    assert p._run.await_count==1
    assert main.remote.for_network(dict(adaptive=True,bitrate=50000),dict(ms=105))["bitrate"]==8000
    assert main.remote.for_network(dict(adaptive=True,bitrate=4000),dict(ms=105))["bitrate"]==4000
    z=root/"update.zip"
    with zipfile.ZipFile(z,"w") as f:
        f.writestr("GameHub/package.json",'{"version":"2.2.0"}')
        for item in "main.py plugin.json dist/index.js bin/gamehub-sync bin/gamehub-store bin/manifest.yaml bin/rclone bin/7zzs py_modules/gamehub_lab.py".split():
            f.writestr("GameHub/"+item,"ok")
    assert p._valid_package(z,"2.2.0") and not p._valid_package(z,"2.2.1")
    with zipfile.ZipFile(z,"a") as f:
        f.writestr("GameHub/../escape","bad")
    assert not p._valid_package(z,"2.2.0")
    (root/"1.json").write_text(json.dumps(dict(title="demo",startedMs=0,endedMs=300000,over=True,
        points=[[0,15,72,85,90,50,90],[120000,16,70,81,92,51,88],[300000,17,70,80,93,52,85]])))
    r=main.gamehub_lab.performance(root,"demo")[0]
    assert r["minutesLeft"]==85 and r["watts"]==16 and r["cpuCMax"]==85
    assert not main.gamehub_lab.performance(root,"other")
    print("release22 passed")

with tempfile.TemporaryDirectory() as t:
    asyncio.run(run(Path(t)))
