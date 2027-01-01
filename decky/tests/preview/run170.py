src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
def shot(pg,n): pg.screenshot(path=f'r_{n}.png'); names.append(n)
U='u-1'; P=dict(uuid=U,name='PC-PHONG-KHACH',paired=True,apps=[dict(id=1,name='Desktop'),dict(id=2,name='Steam Big Picture'),dict(id=3,name='Cyberpunk 2077'),dict(id=4,name='Assassin’s Creed Valhalla: Dawn of Ragnarök Ultimate Edition')],appsMs=now-7.2e6,canWake=True,tail=None,ways=['lan','tailscale'],wish={},games={},recent=[3],woke={},seen=dict(atMs=now-9e7,way='lan'))
last=dict(atMs=now-9e6,picture=True,way='lan',size='1920x1080',codec='AV1',shown=59.6,network=3,decode=.9,lost=0.1)
ST0=dict(client='flatpak',tailscale=True,hosts=[P],last=last)
ON=dict(online=True,way='lan',ms=4,busy=False,app=0,running='',proven=True,tried=[])
OFF=dict(online=False,tail=False,tried=[dict(way='lan',why='silent')])
S="""([state,look])=>{window.LOOKS=[look];window.CALLS=[];window.RUN=[];window.RUNNING=[];window.LAST={};
 MOCK.remote_state=()=>structuredClone(state);MOCK.remote_look=()=>{CALLS.push('look');return structuredClone(LOOKS.length>1?LOOKS.shift():LOOKS[0])};
 MOCK.remote_wake=()=>{CALLS.push('wake');return{sent:8}};MOCK.remote_woke=()=>{CALLS.push('woke');return{}};MOCK.remote_last=()=>LAST;MOCK.remote_choose=(...a)=>{CALLS.push(['choose',...a]);return{}};
 MOCK.remote_prepare=(u,a,add)=>{CALLS.push(['prepare',a,add]);const l=LOOKS[0];return l.busy&&l.app!==a?{error:'busy',running:l.running}:{program:'/h/stream.sh',name:'x',way:'lan'}};
 MOCK.remote_quit=()=>{CALLS.push('quit');return{program:'/h/stream.sh'}};
 const A=SteamClient.Apps;A.AddShortcut=async(n,p)=>{CALLS.push(['add',n,p]);const id=4000000001;appStore.allApps?.push?.({appid:id,app_type:1073741824,display_name:n});const g=appStore.GetAppOverviewByAppID;appStore.GetAppOverviewByAppID=i=>i===id?{appid:id,display_name:n}:g?.call(appStore,i);return id};
 A.SetShortcutName=A.SetShortcutExe=A.SetShortcutStartDir=A.SetAppLaunchOptions=A.SetShortcutLaunchOptions=()=>{};A.RunGame=(...a)=>{RUN.push(a[0]);RUNNING=[{appid:4000000001,display_name:'Game Hub: Remote PC'}]};A.TerminateApp=(...a)=>{RUN.push('KILL');RUNNING=[]}}"""
with sync_playwright() as pw:
    def fresh(state,look,h=560):
        b=launch(pw); pg=page(b,h=h,_data=data,look=LOOK); pg.evaluate(S,[state,look]); go(pg,5); press(pg,'Remote PC'); pg.wait_for_timeout(700); return b,pg
    mid=lambda pg: pg.locator('.gh-mid').inner_text()
    calls=lambda pg,n: [c for c in pg.evaluate('CALLS') if c==n or c[0]==n]
    # asleep: one press, pressed five times
    b,pg=fresh(ST0,OFF); print(mid(pg)[:400].replace('\n','|')); shot(pg,'off'); assert 'Bật và chơi Cyberpunk 2077' in mid(pg) and 'Chưa liên lạc được' in mid(pg)
    pg.evaluate("()=>{LOOKS=[LOOKS[0],LOOKS[0],{online:true,way:'lan',ms:5,busy:false,app:0,proven:true}];const b=[...document.querySelectorAll('.gh-main')].find(x=>/Bật và chơi/.test(x.textContent));for(let i=0;i<5;i++)b.click()}")
    top=lambda: pg.evaluate("[...document.querySelectorAll('.gh-mid .gh-pill')].map(x=>Math.round(x.getBoundingClientRect().top))")
    before=top(); pg.wait_for_timeout(1500); shot(pg,'wait'); assert top()[0]==before[0]
    pg.wait_for_timeout(16000); t=mid(pg); print(t[:260].replace('\n','|')); assert 'chờ có hình' in t, t[:300]
    assert len(pg.evaluate('RUN'))==1 and len(calls(pg,'wake'))==1 and len(calls(pg,'prepare'))==1, (pg.evaluate('RUN'),pg.evaluate('CALLS'))
    pg.evaluate("LAST={picture:true,way:'lan'}"); pg.wait_for_timeout(1800); t=mid(pg); assert 'Đã có hình: Cyberpunk 2077, qua LAN' in t and 'Trả về PC, giữ game' in t and 'Đang stream' in t, t[:300]; shot(pg,'live')
    press(pg,'Trả về PC'); assert pg.evaluate('RUN').pop()=='KILL' and not calls(pg,'quit'); b.close()
    # a game runs on the PC: gone on with; another is never opened over it
    R=dict(ON,busy=True,app=3,running='Cyberpunk 2077'); b,pg=fresh(ST0,R); t=mid(pg); assert 'Tiếp tục Cyberpunk 2077' in t and 'Thoát Cyberpunk 2077 trên PC' in t; shot(pg,'busy')
    press(pg,'Steam Big Picture'); pg.wait_for_timeout(600); shot(pg,'ask'); t=pg.locator('body').inner_text(); assert 'Sunshine chỉ mở một mục mỗi lần' in t and not pg.evaluate('RUN') and not calls(pg,'quit')
    b.close()
    b,pg=fresh(ST0,ON); t=mid(pg); assert 'Chơi Cyberpunk 2077' in t; pg.evaluate("document.querySelector('.gh-mid').scrollTop=430"); pg.wait_for_timeout(500); shot(pg,'on2'); pg.evaluate("document.querySelector('.gh-mid').scrollTop=9999"); pg.wait_for_timeout(500); shot(pg,'on3')
    b.close()
    b,pg=fresh(ST0,ON); press(pg,'Hình ảnh và âm thanh'); shot(pg,'setup'); b.close()
    b,pg=fresh(dict(ST0,client=None,hosts=[]),ON,366); shot(pg,'none'); b.close()
    b,pg=fresh(dict(ST0,hosts=[]),ON,366); shot(pg,'pair'); b.close()
    b,pg=fresh(ST0,dict(ON,way='tailscale',relay='sin',ms=42),366); assert 'Tailscale qua relay sin' in mid(pg); shot(pg,'relay'); b.close()
from PIL import Image
im=[Image.open(f'r_{i}.png').convert('RGB') for i in names]; W=max(i.width for i in im); o=Image.new('RGB',(W*6,1160),'#444')
for n,i in enumerate(im): o.paste(i,((n%6)*W,(n//6)*580))
o.save('r.png'); print('run170 OK',names,o.size)
