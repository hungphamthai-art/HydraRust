import subprocess,sys,json
sys.argv=[sys.argv[0]]+sys.argv[1:]
from mock import *
from playwright.sync_api import sync_playwright
subprocess.run('node_modules/.bin/esbuild main.jsx --bundle --outfile=out.js --alias:@decky/ui=./ui.jsx --alias:@decky/api=./api.js --alias:react=./node_modules/react --alias:react/jsx-runtime=./node_modules/react/jsx-runtime.js --alias:react-icons/fa=./node_modules/react-icons/fa --alias:react-icons/lu=./node_modules/react-icons/lu --jsx=automatic --log-level=error',shell=True,check=True)
js=open('out.js').read()
import datetime
su['calendar']=[dict(name=(datetime.date.today()-datetime.timedelta(days=n)).isoformat(),playedMs=[2.1,3.4,0,4.2,2.6,1.9,4.1,0,3][n%9]*36e5) for n in range(60)]
su['months']=[dict(name=f'2026-{m:02d}',playedMs=random.randint(5,60)*36e5) for m in range(1,13)]
su.update(yearMs=3e9,streak=4,longest=9,best=dict(name='2026-12-20',playedMs=6*36e5))
base['play_settings']=dict(play=True,saves=True,graphics=True,lookBefore=dict(color='steam'),libraryLayout='list')
g2=lambda i,t,**x:dict(shop='steam',objectId=str(i),title=t,**x)
A=dict(places=dict(roots=[dict(name='Máy',path='/home/deck',free=3.8e11,total=2e12),dict(name='Ổ',path='/run/media/deck/SDCARD',free=4e11,total=1e12)],games=[dict(title='Cyberpunk 2077',path='/home/deck/Games/Cyberpunk 2077',steam=1091500,shortcuts=[])],moving=None),
 bin=[],list=dict(path='/home/deck/Games',up='/home/deck',entries=[dict(name=n,path='/home/deck/Games/'+n,dir=d,size=s,modifiedMs=now-8e8) for n,d,s in(('God of War',True,0),('Black Myth Wukong',True,0),('Hades II.7z',False,8.2e9),('setup.exe',False,9e7))],more=False),
 home=hot,downloads=[dict(g2(1145350,'Hades II'),step='loading',size=3.6e10,part=.62,speed=1.2e7,peak=2e7,leftMs=48e4,way='Real-Debrid',error=None,speeds=[1e7,1.2e7,9e6,1.4e7,1.2e7],server='fra1',links=8,seeds=None,peers=None,note=None,folder=None),dict(g2(367520,'Hollow Knight'),step='queued',part=0,size=9e9,speed=None,leftMs=None,way=None,error=None,speeds=None,peak=None,server=None,links=None,seeds=None,peers=None,note=None,folder=None),dict(g2(4115450,'Phantom Blade Zero'),step='done',part=1,size=6e10,way='Torrent',error=None,speeds=None,peak=None,speed=None,leftMs=None,server=None,links=None,seeds=None,peers=None,note=None,folder='/home/deck/PBZ')],
 state=dict(sources=[dict(id='1',name='Nguồn A',url='https://a',count=1200,pending=False)],realDebrid=True,folder='/home/deck/Games',free=3e11,places=[],speedLimit=None),library=[],**{'sweep-state':dict(step='done',at='',folders=200,items=[dict(path='/x/a',kind='cache',safe=True,kept=False,bin=True,title='Shader cache',why='cache',about='',size=12.4e9,modifiedMs=now-1e9),dict(path='/x/b',kind='download',safe=False,kept=False,bin=True,title='Hades II.7z',why='unpacked',about='/home/deck/Hades II',size=8.2e9,modifiedMs=now-1e9)],part=1,freed=0,binned=0,gone=0,failed=[],error=None,stopped=False)})
base['_store']=A
base['catalogue']=dict(games=hot,next=0,total=4)
base['graphics_state']=dict(packages=[dict(id='optiscaler',name='OptiScaler',version='10.0.1-pre1 (nightly)',file='OptiScaler_v10.0.1.7z',size=73086023,source='',ready=True,ownPlugin=False),dict(id='mfg-unlocker',name='MFG Unlocker',version='1.8.2',file='MFGUnlocker-v1.8.2.zip',size=7198261,source='',ready=True,ownPlugin=False),dict(id='mako',name='MAKO Decky',version='5.9.0',file='MAKO-Decky-v5.9.0.zip',size=67809993,source='',ready=False,ownPlugin=True)],left=dict(waiting=[],undone=[]))
off=dict(status='off',fg='off',sr='native',multiplier=1)
base['graphics_look']=dict(program='/g/GoW.exe',installId='a'*24,render='/g/GoW.exe',bits=64,api='dx12',apiSeen='dx12',fgInput=True,fsrFg=True,ownFg=True,antiCheat=[],running=False,writable=True,makoReady=True,makoVersion='5.9.0',packages=dict(optiscaler=True),said=dict(api='dx12',fgInput=True),suggestion='xemfg-mod',reason='FSR_FG_LIKELY',others=[],profile=off)
base['graphics_plan']=dict(planId='p',installId='a'*24,oldOptions='PROTON_LOG=1 %command%',newOptions='WINEDLLOVERRIDES="dxgi=n,b" PROTON_LOG=1 %command%',files=[dict(path='dxgi.dll',bytes=30419456,replaces=False),dict(path='OptiScaler.ini',bytes=69523,replaces=False),dict(path='OptiScaler/plugins/MFGUnlocker.asi',bytes=20100096,replaces=False),dict(path='OptiScaler/libxess_fg.dll',bytes=22957432,replaces=False)],bytes=298e6,blockers=[],proxy='dxgi.dll',freeProxies=[])
base['disk_parts']=dict(drives=[dict(path='/home',home=True,total=2e12,used=1.62e12,free=3.8e11,game=1.31e12,prefix=1.1e11,cache=6.2e10,other=1.38e11)])
base['repaired']=dict(repair=dict(unlinked=[dict(game='x',paths=['/a','/b','/c'])],review=[],undone=False,atMs=now))
base['place_states']=[dict(path='/x/pfx/drive_c/users/steamuser/AppData/Local/b1/Saved/SaveGames',state='ok',count=2,newestMs=now-3e5,bytes=2e6,files=[dict(name='slot_1.sav',bytes=1e6,modifiedMs=now-3e5)])]
base['keep_versions']=dict(keep=4); base['steam_accounts']=dict(accounts=[]); base['epic_list']={}; base['traces']=dict(traces=[]); base['pictures']={}; base['epic_pictures']={}
base['find_games']=hot
APPS=[dict(appid=3000000777,app_type=1073741824,display_name='God of War'),dict(appid=3000000778,app_type=1073741824,display_name='Hades')]
INIT="""s=>{s.store=(w)=>s._store[w]??{};window.MOCK=s;window.appStore={allApps:s._apps,GetAppOverviewByAppID:i=>s._apps.find(a=>a.appid===i)};
const d={strShortcutExe:'"/g/GoW.exe"',strLaunchOptions:'PROTON_LOG=1 %command%'};window.appDetailsStore={GetAppDetails:()=>d};
window.SteamClient={Apps:{RegisterForAppDetails:(i,f)=>{setTimeout(()=>f(d),5);return{unregister(){}}},SetAppLaunchOptions(i,t){d.strLaunchOptions=t},GetAvailableCompatTools:async()=>[]},GameSessions:{RegisterForAppLifetimeNotifications:f=>{window.LIFE=f;return{unregister(){}}}}};
window.localStorage.clear()}"""
base['_apps']=APPS
import glob
ARTS=sorted(glob.glob('/home/claude/design/art/*-w.jpg'))
OWN={'2358720':'wukong','4115450':'pbz','1145360':'hades','1145350':'hades','1245620':'elden','413150':'ds','1593500':'rdr','367520':'cyber','105600':'ac'}
def art(url,tall):
    k=re.sub(r'\\D','',url.split('/apps/')[-1][:12]) if '/apps/' in url else ''
    n=OWN.get(k) or ARTS[sum(map(ord,url))%len(ARTS)].split('/')[-1][:-6]
    return open(f'/home/claude/design/art/{n}-{"p" if tall else "w"}.jpg','rb').read()
base['graphics_profiles']={'3000000777':dict(status='active-verified',fg='xemfg-mod',sr='native',multiplier=3,app=3000000777)}
def page(b,h=360,**settings):
    pg=b.new_page(viewport=dict(width=310,height=h),device_scale_factor=2)
    pg.on('pageerror',lambda e:print('ERR',str(e)[:300])); pg.on('console',lambda m:print('CON',m.text[:300]) if m.type=='error' and 'key' not in m.text else None)
    pg.route('**/*',lambda r: r.fulfill(body=icon(r.request.url) if '//icon/' in r.request.url else art(r.request.url,'600x900' in r.request.url)) if r.request.resource_type=='image' else r.fulfill(body='<html></html>',content_type='text/html'))
    pg.goto('http://local.test/'); pg.set_content(f'<body style="margin:0;background:#0b0d12;color:#dcdedf;font:14px sans-serif"><div id=box style="height:{h}px;overflow-y:scroll;scrollbar-width:none"><div id=r></div></div><div id=t style="display:none"></div>')
    s=dict(base); s.update(settings.pop('_data',{})); s['play_settings']={**base['play_settings'],**settings}; s['_apps']=APPS
    pg.evaluate(INIT,s); pg.add_script_tag(content=js); pg.wait_for_timeout(1500); return pg
def tap(pg,t,exact=True,n=0):
    pg.get_by_text(t,exact=exact).nth(n).click(timeout=4000); pg.wait_for_timeout(700)
