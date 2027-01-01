from pop143 import *
import time
now=int(time.time()*1000)
tr=lambda i,on,p,t:dict(name=f'a{i}',title=t,description='',icon='',hidden=False,percent=p,unlock=dict(atMs=now-9e6,how='detected') if on else None,device='x',own=False,way='keeper')
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox']); ims=[]
    for full in (1,0):
        pg=b.new_page(viewport=dict(width=360,height=400),device_scale_factor=2); pg.on('pageerror',lambda e:print('ERR',str(e)[:300]))
        pg.route('**/*',lambda r:r.fulfill(body='<html></html>',content_type='text/html')); pg.goto('http://local.test/'); pg.set_content('<body style="margin:0;background:linear-gradient(135deg,#5b2a1e,#1d2a38)"><div id=r></div>')
        pg.evaluate("n=>{const now=Date.now();window.MOCK={game_runtimes:{good:n},trophy_files:{'3000000777':{program:true,keepers:[{name:'CODEX, RUNE',read:true}],records:[{engine:'CODEX',state:'empty',modified:now-9e8}]}}};window.appDetailsStore={GetAppDetails:()=>({strCompatToolDisplayName:'proton-cachyos-11.0-20261005-slr-x86_64'})}}",3 if full else 0); pg.add_script_tag(path='pop.js')
        pg.evaluate("""([t,full,now])=>{const s=STATE;s.outcome={games:[full?{title:'God of War',steamId:1593500,status:'synced',localFiles:4,localModifiedMs:now-3e5,localSize:1,versions:[],places:[]}:null].filter(Boolean)};
          s.trophies=full?[{key:'godofwar',title:'God of War',steam:1593500,total:37,unlocked:5,complete:true,trophies:t}]:[];s.support=full?{1593500:{steam:1593500,step:'works'}}:{};
          s.timeline={summary:{games:[{title:'God of War',steam:1593500,shortcuts:[3000000777],totalMs:1.1e7,todayMs:1,weekMs:1,monthMs:1,sessions:2,firstMs:1,lastMs:now,running:false,devices:[]}]}};
          s.graphics=full?{'3000000777':{status:'installed-unverified',fg:'xemfg-mod',sr:'fsr4',multiplier:3}}:{};s.numbers={'God of War':1593500};
          MOCK.graphics_profiles=s.graphics;MOCK.trophies={games:s.trophies}; card(3000000777,'God of War')}""",[[tr(0,1,60,'A'),tr(1,0,44,'Đường về nhà'),tr(2,0,3,'Vua')],full,now]); pg.wait_for_timeout(900); pg.screenshot(path=f'card{full}.png'); ims.append(f'card{full}.png'); print(pg.evaluate("document.body.innerText"))
    b.close()
from PIL import Image
ims+=['v_inst1a.png','v_inst1b.png','v_inst0b.png']
o=Image.new('RGB',(5*500,760),'#555'); 
for i,f in enumerate(ims):
    im=Image.open(f).convert('RGB'); im=im.resize((480,im.height*480//im.width)); o.paste(im,(i*500,0))
o.save('card.png')
