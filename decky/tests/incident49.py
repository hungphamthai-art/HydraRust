"""Offline, with no real game, user files or network."""
import asyncio, json, os, sys, tempfile, types
from unittest.mock import patch, AsyncMock
sys.path.insert(0,os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
async def emit(*args): pass
async def run(home):
    sys.modules["decky"]=types.SimpleNamespace(DECKY_USER_HOME=home,emit=emit)
    import main
    p=main.Plugin()
    p.playing=p.learning=None
    p.sessions=types.SimpleNamespace(now=None)
    p.graphics_profiles=AsyncMock(return_value={})
    remote={}
    async def drive(name,payload=None):
        if payload is None: return remote[name]
        remote[name]=payload
    p._drive_bytes=drive
    with patch.object(main.session,"signs",return_value=[]),patch.object(main.record,"device",return_value={}),patch.object(asyncio,"sleep",AsyncMock()):
        await p.incident(123,"test","arm")
        p._incident_event(dict(steam=456,step="ready"))
        assert p._incident["phase"]=="armed"
        for step in ("ready","written","closed","closed"):
            p._incident_event(dict(steam=123,step=step))
        await p._incident_task
        assert p._incident["phase"]=="sent" and len(remote)==1
        for step in ("ready","closed"): p._incident_event(dict(steam=123,step=step))
        assert p._incident["phase"]=="sent" and len(remote)==1
        await p.incident(123,"test","arm")
        await p.incident(123,"test","cancel")
        assert not p._incident
        await p.incident(123,"test","arm")
        p._drive_bytes=AsyncMock(side_effect=OSError())
        for step in ("ready","closed"):p._incident_event(dict(steam=123,step=step))
        await p._incident_task
        assert p._incident["phase"]=="failed" and "start" not in p._incident
    p._drive_bytes=drive
    plan=dict(version=1,app=123,action="watch")
    p.health_restart_watch=AsyncMock(return_value={"on":True})
    for wrong in [dict(plan,app=456),dict(plan,command="other"),dict(plan,action="other")]:
        remote["fixes/123.json"]=json.dumps(wrong).encode()
        assert "error" in await p.drive_fix(123,"")
    remote["fixes/123.json"]=json.dumps(plan).encode()
    check=await p.drive_fix(123,"")
    assert "error" in await p.drive_fix(123,"changed")
    assert not p.health_restart_watch.called
    assert "label" in await p.drive_fix(123,check["token"])
    p.health_restart_watch.assert_awaited_once()
    g=dict(game="tlou",system="windows",status="synced",versions=[dict(id="v",newest=True)])
    key=("tlou","windows","v","100")
    assert p._matches_head({"games":[g]},key)
    g["versions"].append(dict(id="other",newest=True))
    assert not p._matches_head({"games":[g]},key)
    print("PASS one launch, cancellation, failed transfer, plans, conflicts")
with tempfile.TemporaryDirectory() as home: asyncio.run(run(home))
