import re
src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
def shot(pg,n): pg.screenshot(path=f'e_{n}.png'); names.append(n)
S="""()=>{const now=Date.now(),P='/home/t/.local/share/Steam/steamapps/compatdata/3000000777/pfx/drive_c/users/steamuser/AppData/Roaming/GoW/';window.AIMS=[];window.DONE=[];
 MOCK.look_into=(g,s,v,aim)=>{AIMS.push(aim);const id=aim.ids['4111']||'4111',base=P+id;const F=[['slot1.sav',5e5],['slot2.sav',4e5],['meta/profile.dat',900]];return{running:false,spots:[{at:0,place:'<winAppData>/GoW/<storeUserId>',savedId:'4111',folder:base,picked:false,error:null,files:F.map(([r,z],n)=>({relative:r,size:z,modifiedMs:now-1e7*(n+1),target:base+'/'+(aim.names['0/'+r]||r),skipped:aim.skip.includes('0/'+r),state:['same','changed','new'][n]}))}],ids:[{id:'4111',to:aim.ids['4111']||null,beside:[]}],remove:[],beside:aim.skip.length?[base+'/old.sav']:[]}};
 MOCK.choose_into=(...a)=>{DONE.push(a);return{}};
 const pts=[...Array(80).keys()].map(n=>[n*15000,24+6*Math.sin(n/7),62+n/8,70,91,22,90-n/3]);
 MOCK.session_look={startedMs:now,over:true,keys:['apuWatts','gpuC','cpuC','gpuBusy','cpuBusy','battery'],points:pts,stats:{apuWatts:{low:18,mean:24.3,high:30},gpuC:{low:62,mean:67,high:72},battery:{low:63,mean:77,high:90}},signs:[{what:'dump',text:'GoW.exe',signal:11,atMs:now-9e5},{what:'gpu',text:'amdgpu: ring gfx_0.0.0 timeout',atMs:now-9e5}]}}"""
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=700,_data=data,look=LOOK); pg.evaluate(S)
    c=lambda t: (pg.locator('button',has_text=t).last.dispatch_event('click'), pg.wait_for_timeout(450))
    go(pg,3); press(pg,'God of War'); pg.wait_for_timeout(600)
    pg.evaluate("[...document.querySelectorAll('.gh-row,.gh-press')].filter(x=>/mới nhất/.test(x.textContent)).at(-1).click()"); pg.wait_for_timeout(600)
    f=lambda t: (pg.evaluate("t=>[...document.querySelectorAll('.gh-press')].filter(x=>x.textContent.includes(t)).at(-1).click()",t), pg.wait_for_timeout(400))
    f('slot2.sav'); print('menu', pg.evaluate("document.body.innerText.includes('Không ghi file này')")); shot(pg,'menu')
    pick=lambda t: (pg.get_by_text(t,exact=True).last.dispatch_event('click'), pg.wait_for_timeout(500))
    pick('Không ghi file này'); print(pg.evaluate('AIMS.at(-1)')); shot(pg,'skip'); c('Nhớ cho bản cài này'); c('Ghi vào chỗ này'); shot(pg,'write'); c(re.compile('^Ghi$')); print(pg.evaluate('DONE')); b.close()
    b=launch(pw); pg=page(b,h=700,_data=data,look=LOOK); pg.evaluate(S); go(pg,5); press(pg,'Lịch sử'); pg.wait_for_timeout(500)
    pg.evaluate("[...document.querySelectorAll('.gh-mid *')].filter(x=>x.onclick||/^Chơi .*đến/.test(x.textContent)).at(-1)?.click()"); pg.wait_for_timeout(600); shot(pg,'session'); print('phiên', 'Có dấu hiệu bị lỗi' in pg.evaluate('document.body.innerText'))
    b.close()
    # starting: Steam says a game runs that the library doesn't know
    b=launch(pw); pg=page(b,h=560,_data={**data,'now_playing':dict(title='Lạ Hoắc',shortcut=1,step='searching',session='s',game='g')},look=LOOK); pg.wait_for_timeout(700); t=pg.locator('.gh-mid').inner_text(); print(t[:90].replace('\n','|')); assert 'Đang nhận diện' in t and 'Thành tựu nổi bật' not in t; b.close()
    b=launch(pw); pg=page(b,h=366,_data=data,look=LOOK); go(pg,5); press(pg,'Kiểm tra app'); press(pg,'Toàn bộ'); pg.wait_for_timeout(9000); d=pg.evaluate("Object.values(JSON.parse(localStorage['gamehub-health']).done).map(d=>[d.id,d.state,d.text].join(' '))"); print(len(d),[x for x in d if x[0] in 'FT']); b.close()
from PIL import Image
im=[Image.open(f'e_{i}.png').convert('RGB') for i in names]; o=Image.new('RGB',(sum(i.width for i in im),max(i.height for i in im)));x=0
for i in im: o.paste(i,(x,0)); x+=i.width
o.save('e.png')
