import re
src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
def shot(pg,n): pg.screenshot(path=f'j_{n}.png'); names.append(n)
live={k:v for k,v in data.items() if k!='now_playing'}
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=560,_data=live,look=LOOK); pg.wait_for_timeout(800); shot(pg,'home')
    txt=lambda: pg.locator('.gh-mid').inner_text()
    print(txt()[:60].replace('\n','|')); assert 'Đang chơi' in txt() and 'Thành tựu của game này' in txt() and 'Thành tựu nổi bật' not in txt()
    pg.evaluate("document.querySelector('.gh-mid').scrollTop=330"); pg.wait_for_timeout(300); shot(pg,'home2'); pg.evaluate("document.querySelector('.gh-mid').scrollTop=1200"); pg.wait_for_timeout(300); shot(pg,'home3')
    go(pg,4); pg.wait_for_timeout(600); shot(pg,'cups'); assert 'Xem cúp của tất cả game' in txt()
    press(pg,'Xem cúp của tất cả game'); pg.wait_for_timeout(600); shot(pg,'cupsall'); assert 'Xem cúp của tất cả game' not in txt()
    go(pg,0); pg.evaluate("()=>{MOCK.now_playing=null;(EV['game']||[]).forEach(f=>f({step:'closed',title:'God of War',shortcut:3000000777,session:'s',game:'g'}))}"); pg.wait_for_timeout(1500); shot(pg,'after'); print('sau khi thoát:','Đang chơi' in txt(), 'Thành tựu của game này' in txt())
    go(pg,4); pg.wait_for_timeout(400); assert 'Xem cúp của tất cả game' not in txt(); b.close()
    b=launch(pw); pg=page(b,h=700,_data=data,look=LOOK)
    pg.evaluate("""()=>{const now=Date.now(),P='/home/user/.local/share/Steam/steamapps/compatdata/3000000777/pfx/drive_c/users/steamuser/AppData/Roaming/GoW/';window.AIMS=[];window.DONE=[];
     MOCK.look_into=(g,s,v,aim)=>{AIMS.push(aim);const id=aim.ids['4111']||'4111',base=aim.folders['0']||P+id;return{running:false,spots:[{at:0,place:'x',folder:base,picked:!!aim.folders['0'],error:null,files:[['slot1.sav',5e5],['slot2.sav',4e5],['meta/profile.dat',900]].map(([r,z],n)=>({relative:r,size:z,modifiedMs:now-1e7*(n+1),target:base+'/'+r,state:id==='4111'?['same','changed','new'][n]:'new'}))}],ids:[{id:'4111',to:aim.ids['4111']||null,beside:[{id:'4222',files:1,size:2e4,modifiedMs:now-6e5},{id:'4111',files:3,size:9e5,modifiedMs:now-9e8}]}],remove:id==='4222'?[P+'4222/slot9.sav']:[]}};
     MOCK.choose_into=(...a)=>{DONE.push(a);return{}}}""")
    go(pg,3); press(pg,'God of War'); pg.wait_for_timeout(700); 
    print([x for x in pg.evaluate("[...document.querySelectorAll('.gh-row,.gh-press')].map(x=>x.textContent)") if 'file' in x][:6])
    pg.evaluate("[...document.querySelectorAll('.gh-row,.gh-press')].filter(x=>/file/.test(x.textContent)&&/mới nhất/.test(x.textContent)).at(-1).click()"); pg.wait_for_timeout(700); shot(pg,'in1')
    c=lambda t: (pg.locator('button',has_text=t).last.dispatch_event('click'), pg.wait_for_timeout(450))
    c('Đổi ID'); shot(pg,'in2'); c('4222'); shot(pg,'in3'); print(pg.evaluate('AIMS')); c('Ghi vào chỗ này'); shot(pg,'in4'); c(re.compile('^Ghi$')); print(pg.evaluate('DONE')); b.close()
from PIL import Image
for part,fs in (('a',names[:6]),('b',names[6:])):
    im=[Image.open(f'j_{f}.png').convert('RGB') for f in fs]; o=Image.new('RGB',(sum(i.width for i in im)//(2 if part=='a' else 1)+(10),max(i.height for i in im)*(2 if part=='a' else 1)),'#555'); n=3 if part=='a' else 9
    for k,i in enumerate(im): o.paste(i,((k%n)*i.width,(k//n)*i.height))
    o.save(f'j{part}.png')
