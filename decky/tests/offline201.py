from pathlib import Path
import tempfile,sys,os,types,asyncio,hashlib,shutil
src=Path(__file__).resolve().parents[1]
base=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else src
sys.path.insert(0,str(base))
async def check():
 with tempfile.TemporaryDirectory() as d:
  decky=types.ModuleType("decky")
  decky.DECKY_USER_HOME=d
  decky.DECKY_PLUGIN_DIR=str(base)
  sys.modules["decky"]=decky
  import main
  r=main.remote
  p=main.Plugin()
  rows=await p.lab_read("bundle")
  assert len(rows)==8 and all(row.get('match') for row in rows), rows
  root=base/'bundled'
  folder=Path(d)/'cache'
  path=r.bundled_client(str(root/r.MOON),str(folder))
  assert path
  c=r.Remote(d,os.environ.copy())
  c.bundled=path
  assert c.client()['kind']=='bundled'
  assert '--appimage-extract-and-run' in Path(c.prepare_open()['program']).read_text()
  bad=Path(d)/'bad'
  bad.write_bytes(b'fake')
  assert not r.bundled_client(str(bad),str(folder))
  good=(await p.export_mako())['name']
  assert (await p.export_mako())['name']==good
  (Path(d)/'Downloads'/good).write_bytes(b'old')
  assert (await p.export_mako())['error']
  p._bring=lambda *a:sys.exit('runtime requested network')
  game=Path(d)/'Game'/'game.exe'
  game.parent.mkdir()
  game.touch()
  out=await p.prepare_runtimes(123,str(game),[],['vc64','vc86','dx9'])
  assert out.get('count')==4,out
  for n,h in main.BROUGHT.items():
   assert p._hash(Path(d)/'.local/share/gamehub/runtimes'/n)==h
  print('Moonlight detection, MAKO export, 3 offline runtimes PASS',flush=True)
  g=main.graphics.Graphics(d,str(base/'bin'/'7zzs' if base!=src else src.parent/'binaries/7zzs'))
  g.bundle=str(root)
  net=lambda *a,**kw:sys.exit('unexpected network')
  g.fetch(open_=net)
  assert all(g.ready()[k] for k in ('optiscaler','mfg-unlocker','optipatcher'))
  g.fetch(open_=net)
  print('offline graphics PASS')
asyncio.run(check())
