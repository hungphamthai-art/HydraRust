import re
src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
def shot(pg,n): pg.screenshot(path=f'd_{n}.png'); names.append(n)
NOW="""()=>{const G='/home/t/Games/Game Hub/';const P=(n,w,z,why)=>({path:G+n+'/'+w,below:w,size:z,role:'game',why,best:false});
 const b={shop:'steam',way:'Real-Debrid',error:null,speeds:null,peak:null,server:null,links:null,seeds:null,peers:null,note:null,folder:null,speed:null,leftMs:null,offer:null};
 window.D=[{...b,task:'t1',objectId:'1',title:'Resident Evil 4',step:'loading',part:.42,size:6e10,bytes:2.5e10,speed:3.1e7,leftMs:1.1e6,speeds:[1e7,2e7,3.1e7],peak:3.4e7},
  {...b,task:'t2',objectId:'2',title:'Hades II',step:'loading',part:null,size:null,bytes:3.4e9,speed:0,note:'stalled'},
  {...b,task:'t3',objectId:'3',title:'Dead Cells',step:'unpacking',part:.63,size:2e9,bytes:2e9},
  {...b,task:'t4',objectId:'4',title:'Celeste',step:'unpack-queued',part:null,size:1e9,bytes:1e9},
  {...b,task:'t5',objectId:'5',title:'Stray',step:'done',part:1,size:9e9,bytes:9e9,folder:G+'Stray',offer:{sure:true,total:2,programs:[P('Stray','Hk_project/Binaries/Win64/Stray-Win64-Shipping.exe',9e7,'product')]}},
  {...b,task:'t6',objectId:'6',title:'Control',step:'done',part:1,size:9e9,bytes:9e9,folder:G+'Control',offer:{sure:false,total:5,programs:[P('Control','Control_DX12.exe',5e7,'name'),P('Control','Control_DX11.exe',5e7,'name'),P('Control','Control.exe',2e5,'name')]}},
  {...b,task:'t7',objectId:'7',title:'Cuphead',step:'done',part:1,size:4e9,bytes:4e9,folder:G+'Cuphead',error:'unpack-failed'},
  {...b,task:'t8',objectId:'1145360',title:'Hades',step:'ready',part:1,size:4e9,bytes:4e9,folder:G+'Hades',program:G+'Hades/Hades.exe'}];
 window.ASKS=[];const s=MOCK.store;MOCK.store=(w,d)=>{ASKS.push([w,d&&d.objectId,d&&(d.program||d.count)]);if(w==='downloads'||w==='offer-again'||w==='hide')return JSON.parse(JSON.stringify(D));if(w==='state')return{sources:[],realDebrid:true,folder:G,free:4e11,places:[],speedLimit:0,atOnce:2,keepArchives:false};if(w==='pause')return new Promise(r=>setTimeout(()=>{D.find(x=>x.objectId===d.objectId).step='paused';r(D)},900));if(w==='choose')return{program:d.program};if(w==='shortcuts')return{shortcuts:[]};return typeof s==='function'?s(w,d):undefined}}"""
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=620,_data=data,look=LOOK); pg.evaluate(NOW); pg.wait_for_timeout(300)
    asks=lambda *w:[x for x in pg.evaluate('ASKS') if x[0] in w]
    txt=lambda: pg.locator('.gh-mid').inner_text()
    go(pg,5); press(pg,'Tải xuống'); pg.wait_for_timeout(700); shot(pg,'now'); t=txt(); print(t[:260].replace('\n','|'))
    assert 'NaN' not in t and '2 đang tải · 1 đang giải nén · 1 chờ giải nén' in t and 'Máy chủ chưa gửi' in t
    # one is held: the other's buttons still work, and the order changes meanwhile
    pg.evaluate("()=>{const c=[...document.querySelectorAll('.gh-pill')].filter(x=>/Tạm dừng/.test(x.textContent));c[0].click();D.reverse();c[1].click()}"); pg.wait_for_timeout(400); print(asks('pause')); assert [x[1] for x in asks('pause')]==['1','2']; pg.wait_for_timeout(2500)
    tab=lambda n: (pg.get_by_text(re.compile('^'+n)).first.dispatch_event('click'), pg.wait_for_timeout(500))
    tab('Xong'); shot(pg,'done'); pg.evaluate("document.querySelector('.gh-mid').scrollTop=420"); pg.wait_for_timeout(300); shot(pg,'done2'); pg.evaluate("document.querySelector('.gh-mid').scrollTop=9999"); pg.wait_for_timeout(300); shot(pg,'done3')
    # the second is chosen before the first, each with its own file
    pg.evaluate("()=>{window.ADDED=[];const a=SteamClient.Apps;a.AddShortcut=async(n,p)=>{ADDED.push([n,p]);const id=4000000000+ADDED.length;const g=appStore.GetAppOverviewByAppID;appStore.GetAppOverviewByAppID=i=>i===id?{appid:id,display_name:n}:g.call(appStore,i);return id}}")
    pg.evaluate("()=>{const i=[...document.querySelectorAll('.gh-press,.gh-item')].find(x=>/Control_DX12/.test(x.textContent));i.click();[...document.querySelectorAll('.gh-pill')].find(x=>/Dùng EXE này/.test(x.textContent)).click()}"); pg.wait_for_timeout(3500)
    print(asks('choose')); print(pg.evaluate('ADDED')); assert [x[1] for x in asks('choose')]==['6','5'] and sorted(x[0] for x in pg.evaluate('ADDED'))==['Control','Stray']
    assert not pg.locator('.modal,.gh-modal').count(); pg.evaluate("()=>{document.querySelector('.gh-mid').scrollTop=9999}"); b.close()
from PIL import Image
im=[Image.open(f'd_{i}.png').convert('RGB') for i in names]; o=Image.new('RGB',(sum(i.width for i in im),max(i.height for i in im)));x=0
for i in im: o.paste(i,(x,0)); x+=i.width
o.save('d.png')
