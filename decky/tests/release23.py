"""Offline integration test of the actual updater entrypoint, including offline repair."""
import asyncio,hashlib,json,sys,tempfile,types,zipfile
from pathlib import Path
from unittest.mock import AsyncMock,Mock

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
async def run(root):
    sys.modules['decky']=types.SimpleNamespace(DECKY_USER_HOME=str(root),DECKY_PLUGIN_DIR=str(root),
        DECKY_PLUGIN_RUNTIME_DIR=str(root),DECKY_PLUGIN_VERSION='2.3.0',emit=AsyncMock())
    import main
    p=main.Plugin()
    p.playing=None
    p.sessions=types.SimpleNamespace(folder=root)
    package=root/'sample.zip'
    with zipfile.ZipFile(package,'w') as f:
        f.writestr('GameHub/package.json','{"version":"2.3.0"}')
        for name in 'main.py plugin.json dist/index.js bin/gamehub-sync bin/gamehub-store bin/manifest.yaml bin/rclone bin/7zzs py_modules/gamehub_lab.py'.split():
            f.writestr('GameHub/'+name,'test')
    assert not p._valid_package(package,'2.3.0',True)
    names=[r['name'] for r in p._verify_bundle()]
    with zipfile.ZipFile(package,'a') as f:
        for name in names:
            f.writestr('GameHub/bundled/'+name,b'good')
    p.check_update=AsyncMock(return_value=dict(version='2.3.0',newer=True,sha256=p._hash(package),url='mock'))
    p._download=Mock(side_effect=lambda url,target,tell:Path(target).write_bytes(package.read_bytes()))
    result=await p.download_update()
    assert Path(result['path']).read_bytes()==package.read_bytes()
    assert await p.download_update()==result and p._download.call_count==1
    main.BROUGHT={k:hashlib.sha256(b'good').hexdigest() for k in main.BROUGHT}
    bundled=root/'bundled'
    bundled.mkdir()
    bad=bundled/names[0]
    bad.write_bytes(b'bad')
    safe=root/'keep'
    safe.write_bytes(b'keep')
    (bundled/names[1]).symlink_to(safe)
    restored=await p.restore_bundled()
    assert (Path(restored['backup'])/names[0]).read_bytes()==b'bad'
    assert bad.read_bytes()==b'good' and safe.read_bytes()==b'keep' and names[1] in restored['skipped']
    assert (bundled/names[2]).read_bytes()==b'good'
    for i in [1,2]:
        (root/f'{i}.json').write_text(json.dumps(dict(title='same',app=str(i),over=True,startedMs=i,endedMs=60000,points=[])))
    assert [row['at'] for row in await p.performance_history('same','1')]==[1]
    assert len(main.gamehub_lab.advice([{'what':'memory'},{'what':'gpu'}],100))==3
    p._drive_bytes=AsyncMock(return_value=b'{"app":123,"action":"fg2","version":1}')
    p.graphics_lock=asyncio.Lock()
    p.learning=None
    profile=dict(folder=str(root),installId="demo",fg="xefg",state="verified",multiplier=4)
    p.graphics_profiles=AsyncMock(return_value={"123":profile})
    p.graphics_tune=AsyncMock(side_effect=[{"multiplier":2},{"multiplier":4}])
    ini=root/'OptiScaler.ini'
    ini.write_bytes(b'valid')
    preview=await p.drive_fix(123,"")
    assert (await p.drive_fix(123,preview["token"]))["undo"]==4
    profile["multiplier"]=2
    ini.write_bytes(b'changed')
    assert "error" in await p.undo_drive_fix(123)
    ini.write_bytes(b'valid')
    assert "label" in await p.undo_drive_fix(123)
    assert "error" in await p.undo_drive_fix(123)
    print('2.3 updater, repair, symlinks, session identity, incident advice PASS')

with tempfile.TemporaryDirectory() as folder:
    asyncio.run(run(Path(folder)))
