src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
def shot(pg,n): pg.screenshot(path=f'h_{n}.png'); names.append(n)
FACTS=dict(version='1.5.0',lacks=[],programs=[dict(name='gamehub-sync',pid=9,ramBytes=4.1e7,cpuSeconds=12,what='watch')],files=31,broken=[],unfinished=0,state=True,writable=True,free=3.1e11,dim=True,panel={'/x':'enabled'},gamescopectl=True,inputs=9,watching=False,watchSeconds=900,store=True)
data.update(health_facts=FACTS,health_ping=dict(ms=120),health_save=dict(file='GameHub bao cao.md'),device_numbers=dict(atMs=1,apuWatts=28.4,limitWatts=55,gpuC=61,cpuC=66,battery=65,batteryWatts=31.2,batteryState='Charging',cpuBusy=12,gpuBusy=0,cpuMhz=3900,gpuMhz=800,ramUsed=2.1e10,ramTotal=6.4e10,vramUsed=1e9,vramTotal=8e9,sharedUsed=None,netDown=1.2e7,netUp=2e5,diskRead=0,diskWrite=1.1e7,ssdC=45,fanRpm=None),rehearse_trophy=dict(seen=True,once=True,replaced=True,ms=61,trophy=dict(title='Hành trình bắt đầu',icon='')))
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=366,_data=data,look=LOOK)
    go(pg,5); shot(pg,'tools'); press(pg,'Kiểm tra app'); shot(pg,'h0'); press(pg,'Toàn bộ'); pg.wait_for_timeout(5000); shot(pg,'h1')
    assert pg.get_by_text('Theo dõi game',exact=True).count(); press(pg,'Theo dõi game'); shot(pg,'h2')
    pg.evaluate("()=>{MOCK.health_restart_watch=()=>new Promise(r=>setTimeout(()=>{MOCK.health_facts={...MOCK.health_facts,watching:true};r({on:true})},300))}"); press(pg,'Sửa','.gh-mid .gh-pill'); pg.wait_for_timeout(1500)
    print(pg.evaluate("Object.values(JSON.parse(localStorage['gamehub-health']).done).map(d=>[d.id,d.state,d.fixed??''].join(' '))"))
    pg.evaluate("()=>{window.TXT='';MOCK.health_save=t=>{TXT=t;return{file:'GameHub bao cao.md'}}}"); pg.evaluate("[...document.querySelectorAll('.gh-pill')].at(2).click()"); pg.wait_for_timeout(1500); print(pg.evaluate("TXT")[:900])
    go(pg,5); press(pg,'Tải xuống'); pg.wait_for_timeout(500); shot(pg,'down'); press(pg,'28.4 W'); shot(pg,'nums')
    go(pg,1); pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')].find(x=>x.querySelector('[data-k=thelastofusparti]')).click()"); pg.wait_for_timeout(900); press(pg,'Cúp','.gh-act'); shot(pg,'cup0'); press(pg,'Kiểm tra cúp'); pg.wait_for_timeout(6000); shot(pg,'cup1'); press(pg,'Đã thấy'); shot(pg,'cup2'); b.close()
from PIL import Image
o=Image.new('RGB',(5*640,2*745),'#555')
for i,f in enumerate(names): o.paste(Image.open(f'h_{f}.png').convert('RGB'),((i%5)*640,(i//5)*745))
o.save('z.png')
