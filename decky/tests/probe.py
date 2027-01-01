import sys,types,os,json,asyncio
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
sys.modules["decky"]=types.SimpleNamespace()
from main import _record_probe, _inspect_record, Plugin
def test():
    cases=[
        (b'{"s":{"earned":false}}',"json","empty"),
        (b'{"s":{"earned":true}}',"json","signals"),
        (b'{"s":{"earned":"false"}}',"json","unknown"),
        (b'[{"name":"a"}]',"json","unknown"),
        (b'[Info]\nCount=0',"ini","empty"),
        (b'[other]\nCount=5',"ini","unknown"),
        (b'[x]\nAchieved=0',"ini","empty"),
        (b'[x]\nAchieved=1',"ini","signals"),
        (b'[x]\nHaveAchieved=1',"bin","signals"),
        (b'\x00\x99',"bin","binary"),
        (b'"unlocked" "1"',"vdf","signals"),
        (b'"unlocked" "0"',"vdf","empty"),
        (b'not-json',"json","unknown")]
    for raw,ext,expected in cases:
        assert _inspect_record(raw,ext)==expected,(ext,expected)
    from tempfile import TemporaryDirectory
    with TemporaryDirectory() as h:
        root=Path(h)/'.local/share/Steam/steamapps/compatdata/7/pfx/drive_c/users'
        f=root/'Public/Documents/Steam/RUNE/88/achievements.ini'
        f.parent.mkdir(parents=True)
        f.write_text('Count=0')
        assert not _record_probe(h,88,0)
        assert not _record_probe(h,89,7)
        assert _record_probe(h,88,7)[0]['state']=='empty'
        assert f.read_text()=='Count=0'
        link=root/'Public/Documents/Steam/CODEX/88/achievements.ini'
        link.parent.mkdir(parents=True)
        link.symlink_to(f)
        assert len(_record_probe(h,88,7))==1
        assert not _record_probe(h,'../',7)
    print("Probe tests passed")
if __name__ == '__main__':
    test()
