from probe import _record_probe, _inspect_record
from pathlib import Path
import tempfile
with tempfile.TemporaryDirectory() as home:
    base=Path(home)/".local/share/Steam/steamapps/compatdata/43/pfx/drive_c/users/steamuser/AppData/Roaming"
    loc=base/"Goldberg UplayEmu Saves/8006"
    loc.mkdir(parents=True)
    f=loc/"achievements.json"
    assert not _record_probe(home,99,43)
    assert _record_probe(home,3159330,43)[0]['state']=='folder'
    f.write_text('{"achievements":[{"unlocked":true,"id":"a"}]}')
    before=f.read_bytes()
    assert [one['state'] for one in _record_probe(home,3159330,43)]==['signals'] # the folder is told only while it has no file
    assert f.read_bytes()==before
    assert not _record_probe(home,3159330,42)
    assert _inspect_record(b'{"x":{"earned":false,"unlocked":true}}','json')=="unknown"
    g=base/"SmartSteamEmu/99/User/stats.bin"
    g.parent.mkdir(parents=True)
    g.write_bytes(b'\x00\xff')
    assert _record_probe(home,99,43)[0]['state']=="binary"
print("Scoped radar checks passed")
