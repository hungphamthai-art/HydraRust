from look2 import *
import sys
OLD=len(sys.argv)>1 and sys.argv[1]=='126'
IDS=[3000000777+i for i in range(16)]
T=['God of War','Hades','The Last of Us Part I','Red Dead Redemption 2','Cyberpunk 2077','eFootball PES','Phantom Blade Zero','ELDEN RING','Dead Cells','Hollow Knight','Black Myth: Wukong','Assassin’s Creed Shadows','CONTROL Resonant','007 First Light','Celeste','Need for Speed Heat']
APPS[:]=[dict(appid=i,app_type=1073741824,display_name=t,rt_last_time_played=1798700000-n*9000,rt_last_time_played_or_installed=1798700000-n*9000) for n,(i,t) in enumerate(zip(IDS,T))]
APPS[5]['rt_last_time_played_or_installed']=1798799999
rec=lambda st,e='RUNE':[dict(engine=e,state=st,modified=1791815992348,kind='INI',bytes=32)]
F=lambda r=[],k=[],p=True:dict(program=p,records=r,keepers=[dict(name=n,read=x) for n,x in k])
files={str(IDS[0]):F(k=[('Goldberg',True)]),str(IDS[2]):F(rec('empty','CODEX')),str(IDS[4]):F(rec('empty')),str(IDS[6]):F(k=[('Goldberg',True)]),str(IDS[11]):F([dict(engine='Goldberg',state='folder',modified=0)],[('Uplay',False)]),str(IDS[12]):F(rec('signals')),str(IDS[3]):F(),str(IDS[8]):F(p=False)}
prof=dict(installId='a'*24,status='active-verified',fg='xemfg-mod',sr='fsr4',multiplier=3,most=6,model='FSR 4.1.2 INT8',app=IDS[0],state='verified',folder='/g',newOptions='x',oldOptions='',proxy='dxgi.dll',evidence=['a'],extra={},atMs=now)
ST={'Hades':1145360,'The Last of Us Part I':1888930,'Red Dead Redemption 2':1174180,'Cyberpunk 2077':1091500,'Phantom Blade Zero':4115450,'ELDEN RING':1245620,'Dead Cells':588650,'Assassin’s Creed Shadows':3159330,'CONTROL Resonant':870780}
TL=dict(base['timeline']); TL['summary']={**TL['summary'],'games':[dict(title=t,steam=s,shortcuts=[IDS[T.index(t)]],totalMs=1.5e7,todayMs=0,weekMs=0,monthMs=0,sessions=3,firstMs=1,lastMs=now-n*8e7,running=False,devices=[]) for n,(t,s) in enumerate(ST.items())]}
data=dict(timeline=TL,now_playing=None,trophy_files=files,_apps=APPS,graphics_look=dict(base['graphics_look'],profile=prof),graphics_profiles={str(IDS[0]):prof},
 achievement_support=dict(games=[dict(title='x',steam=n,step=x) for n,x in ((1593500,'ready'),(1888930,'works'),(1174180,'live'),(1091500,'works'),(4115450,'off'),(1245620,'works'),(588650,'works'),(3159330,'none'),(870780,'works'),(1145360,'none'))]))
def launch(pw): return pw.chromium.launch(executable_path='/home/claude/c126/chrome126',args=['--no-sandbox','--headless=old','--single-process','--no-zygote','--disable-gpu']) if OLD else pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
LOOK=dict(text=95)
def shot(pg,n): pg.screenshot(path=f'q_{n}.png'); names.append(n)
names=[]
TRY="()=>{MOCK.rehearse_trophy=()=>new Promise(r=>setTimeout(()=>r({seen:true,ms:9,trophy:{title:'Hành trình bắt đầu',icon:''}}),2600))}"
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=366,_data=data,look=LOOK)
    print('order',pg.evaluate("[...document.querySelectorAll('.gh-cover [data-k]')].map(x=>x.dataset.k).slice(0,7)")); shot(pg,'home')
    pg.evaluate("()=>{const a=[...document.querySelectorAll('.gh-cover')];const r=a[0].parentElement;r.scrollLeft=9999}"); pg.wait_for_timeout(300); shot(pg,'homeend'); press(pg,'Tất cả','.gh-cover'); shot(pg,'library')
    print(pg.evaluate("[...document.querySelectorAll('.gh-cover')].slice(0,4).map(e=>{const r=e.getBoundingClientRect();return [r.left,r.top,r.width,r.height].map(Math.round)})"))
    pg.evaluate("document.querySelector('.gh-mid').scrollTop=170"); pg.wait_for_timeout(500); shot(pg,'library2')
    pg.evaluate("document.querySelector('.gh-mid').scrollTop=0")
    pg.evaluate("()=>{window.TUNE=[];MOCK.graphics_tune=(...a)=>{TUNE.push(a);const p=MOCK.graphics_look.profile;MOCK.graphics_look={...MOCK.graphics_look,profile:{...p,sr:a[2]??p.sr,multiplier:a[3]??p.multiplier,status:'installed-unverified'}};return MOCK.graphics_look.profile}}")
    pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')].find(x=>x.getAttribute('aria-label')==='God of War'||x.querySelector('[data-k=godofwar]')).click()"); pg.wait_for_timeout(900); shot(pg,'game'); pg.evaluate(TRY); press(pg,'Cúp','.gh-act'); pg.evaluate("document.querySelector('.gh-mid').scrollTop=999"); pg.wait_for_timeout(500); shot(pg,'cups'); pg.locator('.gh-mid').get_by_text('Thử thông báo',exact=True).first.dispatch_event('click'); pg.wait_for_timeout(2300); shot(pg,'try'); pg.wait_for_timeout(6500); shot(pg,'tried'); pg.evaluate("document.querySelector('#arrow').click()"); pg.wait_for_timeout(500); go(pg,1); pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')].find(x=>x.querySelector('[data-k=thelastofusparti]')).click()"); pg.wait_for_timeout(900); shot(pg,'tlou'); press(pg,'Cúp','.gh-act'); shot(pg,'tloucup'); go(pg,1); pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')].find(x=>x.querySelector('[data-k=godofwar]')).click()"); pg.wait_for_timeout(900); press(pg,'Đồ họa','.gh-act'); shot(pg,'gfx')
    (pg.locator('.gh-mid').get_by_text('×5',exact='×5'!='Không file').first.dispatch_event('click'),pg.wait_for_timeout(900)); print('tune',pg.evaluate('TUNE')); shot(pg,'gfx5'); (pg.locator('.gh-mid').get_by_text('FSR 3.1',exact='FSR 3.1'!='Không file').first.dispatch_event('click'),pg.wait_for_timeout(900)); (pg.locator('.gh-mid').get_by_text('Nét',exact='Nét'!='Không file').first.dispatch_event('click'),pg.wait_for_timeout(900)); print('tune',pg.evaluate('TUNE'))
    pg.evaluate("document.querySelector('.gh-mid').scrollTop=999"); pg.wait_for_timeout(400); shot(pg,'gfxend')
    go(pg,5); press(pg,'Game nào ghi'); shot(pg,'reads'); (pg.locator('.gh-mid').get_by_text('Không có',exact=False).first.dispatch_event('click'),pg.wait_for_timeout(900)); shot(pg,'reads2')
    go(pg,5); press(pg,'Tải xuống'); shot(pg,'down')
    pg.evaluate("()=>{window.REST=[];MOCK.screen_rest=(...a)=>{REST.push(a);return{light:true,awake:true}}}"); press(pg,'Tắt màn hình'); pg.wait_for_timeout(600); shot(pg,'dark'); pg.wait_for_timeout(9000); shot(pg,'dark2')
    pg.evaluate("document.querySelector('.gh-black').click()"); pg.wait_for_timeout(500); print('rest',pg.evaluate('REST'),pg.locator('.gh-black').count())
    go(pg,1); b.close()
from PIL import Image
ims=[Image.open(f'q_{n}.png').convert('RGB') for n in names]
R=(len(ims)+4)//5; o=Image.new('RGB',(5*480,R*570),'#555')
for i,im in enumerate(ims): o.paste(im.resize((465,im.height*465//im.width)),((i%5)*480,(i//5)*570))
o.save('q.png'); print(names)
