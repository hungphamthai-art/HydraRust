import tempfile,sys,hashlib
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'py_modules'))
from gamehub_lab import bench,inspect
assert bench(['fps']+['60']*100)['avg']==60
assert bench(['frametime_ms']+['10']*99+['100'])['low']==10
assert 'error' in bench(['fps','nan','0'])
with tempfile.TemporaryDirectory() as t:
 d=Path(t)/'Downloads'
 d.mkdir()
 f=d/'a.zip'
 f.write_bytes(b'abc')
 h=d/'a.zip.sha256'
 h.write_text(hashlib.sha256(b'abc').hexdigest()+'  a.zip')
 assert inspect(t,'hash')[0]['match']
 f.write_bytes(b'xyz')
 assert not inspect(t,'hash')[0]['match']
 f.unlink()
 f.symlink_to(h)
 assert 'error' in inspect(t,'hash')[0]
 d=Path(t)/'GameHub-Bench'
 d.mkdir()
 (d/'run.csv').write_text('info\nframetime,gpu_temp\n'+'20,75\n'*100)
 assert inspect(t,'bench')==[dict(name='run.csv',avg=50,low=50,peak=75,samples=100,p99=20,stutters=0)]
print('lab200 PASS')
