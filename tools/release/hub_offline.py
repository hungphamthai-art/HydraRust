"""Add checked upstream packages before feed generation. Never execute downloads."""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import hashlib, json, re, sys, subprocess, tarfile, tempfile, zipfile

ROOT = Path(__file__).resolve().parents[2]
SEVEN = '52a55958c075e427e0fc30c814bc97edce717312a3c97fde3db543c5344735cf'
SUN = 'Sunshine-Windows-AMD64-installer.msi'
SUN_VERSION = 'v2026.914.233613'
SUN_SHA = '1d7fed8beecd5889dc7ff14cf9f42d6d38f37c3066c13c6c2a5f4e91847e0ccf'

def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream,"sha256").hexdigest()

def obtain(item):
    path, expected, url = item
    if path.is_file() and digest(path)==expected:
        return True
    path.parent.mkdir(parents=True,exist_ok=True)
    tmp=path.with_suffix(path.suffix+'.part')
    try:
        subprocess.run(['curl','--proto','=https','--proto-redir','=https','-fLsS','--max-time','120','--retry','2','--retry-max-time','180','-o',str(tmp),url],check=True)
        if path.name=='7zzs':
            with tarfile.open(tmp,'r:xz') as archive:
                entry=next(m for m in archive if m.name in ('7zzs','./7zzs') and m.isfile() and m.size<10000000)
                data=archive.extractfile(entry).read()
            tmp.write_bytes(data)
        if digest(tmp)==expected:
            tmp.replace(path)
            return True
    except (OSError,subprocess.CalledProcessError,tarfile.TarError,StopIteration) as err:
        print(type(err).__name__,path.name)
    finally:
        tmp.unlink(missing_ok=True)
    print('::warning::Unavailable or changed dependency '+path.name)
    return False

def pack(folder,cache):
    catalog=ROOT/'decky/BUNDLE.txt'
    entries=[]
    for line in catalog.read_text().splitlines():
        match=re.fullmatch(r'([a-zA-Z0-9._-]+) ([0-9a-f]{64}) (https://\S+)',line)
        if match:
            name,sha,url=match.groups()
            if name.endswith('.AppImage'):
                url=url.replace('/tag/','/download/')+'/'+name
            entries.append((cache/'bundled'/name,sha,url))
    assert len(entries)==8
    seven=cache/'bin/7zzs'
    entries.append((seven,SEVEN,'https://github.com/ip7z/7zip/releases/download/24.09/7z2409-linux-x64.tar.xz'))
    entries.append((cache/SUN,SUN_SHA,f'https://github.com/SunshineStream/Sunshine/releases/download/{SUN_VERSION}/{SUN}'))
    with ThreadPoolExecutor(5) as pool:
        good=list(pool.map(obtain,entries))
    if not good[-2]:
        if not obtain((seven,SEVEN,'https://www.7-zip.org/a/7z2409-linux-x64.tar.xz')):
            raise ValueError("Missing verified x64 7-Zip")
        good[-2]=True
    # Fail before repacking anything if a required payload is unavailable.
    missing=[]
    for (path, _, _),ok in zip(entries,good):
        if ok:
            continue
        decky=(folder/'GameHub-Decky.zip').is_file() and path.name!=SUN
        pc=(folder/'GameHub-windows-x64.zip').is_file() and not path.name.startswith(('MAKO','Moonlight','7zzs'))
        if decky or pc:
            missing.append(path.name)
    if missing:
        raise ValueError("Incomplete Full package: "+", ".join(missing))
    report=[]
    for windows,filename in [(False,'GameHub-Decky.zip'),(True,'GameHub-windows-x64.zip')]:
        path=folder/filename
        if not path.exists():continue
        required=(['Game Hub.exe','rclone.exe','manifest.yaml'] if windows else
                  ['plugin.json','main.py','dist/index.js','bin/gamehub-sync','bin/gamehub-store','bin/manifest.yaml','bin/rclone','bin/7zzs','py_modules/gamehub_lab.py'])
        tmp=path.with_suffix('.new')
        with zipfile.ZipFile(path) as src, zipfile.ZipFile(tmp,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=4) as out:
            for name in required:
                if src.getinfo("GameHub/"+name).file_size==0:raise ValueError(name)
            for info in src.infolist():
                data=src.read(info)
                if info.filename=='GameHub/bin/7zzs':
                    data=seven.read_bytes()
                    info.external_attr=0o100755<<16
                out.writestr(info,data)
            prefix='GameHub/Offline/' if windows else 'GameHub/'
            notes=[]
            for (source,sha,url),ok in zip(entries,good):
                name=source.name
                if name=='7zzs' or (windows and name.startswith(('MAKO','Moonlight'))) or (not windows and name==SUN):continue
                rel=('Remote/' if name==SUN else 'Runtime/' if name.endswith('.exe') else 'Graphics/') if windows else 'bundled/'
                report.append(f"{filename}  {name}  "+(sha if ok else "UNAVAILABLE"))
                if ok:
                    zi=zipfile.ZipInfo(prefix+rel+name)
                    zi.external_attr=(0o100755 if name.endswith('.AppImage') else 0o100644)<<16
                    zi.create_system=3
                    out.writestr(zi,source.read_bytes())
                    notes.append(f"{rel}{name}  {sha}  {url}")
            out.writestr(prefix+'BUNDLE.txt',catalog.read_text()+'\n'+'\n'.join(notes)+'\n')
        with zipfile.ZipFile(tmp) as check:
            if len(check.namelist())!=len(set(check.namelist())) or check.testzip():raise ValueError(filename)
        tmp.replace(path)
    (folder/'GameHub-packages.txt').write_text('\n'.join(report)+'\n')
    print('\n'.join(report))

if __name__=='__main__':
    with tempfile.TemporaryDirectory() as cache:
        pack(Path(sys.argv[1]),Path(cache))
