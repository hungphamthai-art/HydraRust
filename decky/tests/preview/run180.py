import sys
exec(open('run170.py').read().split("with sync_playwright()")[0])
names=[]
def shot(pg,n): pg.screenshot(path=f'w_{n}.png'); names.append(n)
errors=[]
G="""()=>{window.CALLS=[];const off=MOCK.graphics_look.profile;
 MOCK.graphics_look={...MOCK.graphics_look,api:'dx12',apiSeen:'dx12',dlssFg:true,fsrFg:true,fgInput:true,running:false,packages:{optiscaler:true,'mfg-unlocker':true,optipatcher:false},profile:{status:'installed-unverified',fg:'xemfg-mod',sr:'fsr4',multiplier:3,source:'fsr',receiptId:'r',extra:{}}};
 MOCK.graphics_fetch=()=>{CALLS.push(['fetch']);MOCK.graphics_look.packages.optipatcher=true;return{added:['optipatcher']}};
 MOCK.graphics_tune=(...a)=>{CALLS.push(['tune',...a]);MOCK.graphics_look={...MOCK.graphics_look,profile:{...MOCK.graphics_look.profile,extra:a[1],source:a[1].source??'fsr'}};return{}};
 MOCK.cup_ground=()=>({copy:window.COPY??'aa',prefix:true,writable:true,free:9e10});}"""
with sync_playwright() as pw:
    mid=lambda pg: pg.locator('.gh-mid').inner_text()
    body=lambda pg: pg.locator('body').inner_text()
    b=launch(pw); pg=page(b,h=560,_data=data,look=LOOK); pg.on('pageerror',lambda e: errors.append(str(e))); pg.evaluate(G)
    def game(): go(pg,1); pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')].find(x=>x.querySelector('[data-k=thelastofusparti]')).click()"); pg.wait_for_timeout(900)
    game(); press(pg,'Đồ họa','.gh-act'); pg.wait_for_timeout(700); t=mid(pg); shot(pg,'gfx'); assert 'Nguồn khung hình' in t and 'DLSS FG' in t, t[:400]
    press(pg,'DLSS FG'); pg.wait_for_timeout(900); c=pg.evaluate('CALLS'); print(c); assert c[0]==['fetch'] and c[1][2]=={'source':'dlss'}; assert 'chọn DLSS, bật Frame Generation' in mid(pg)
    press(pg,'Nâng cao'); pg.wait_for_timeout(300); shot(pg,'t0')
    for n,name in enumerate(['FG','FPS','Màn','Khác'],1): press(pg,name,'.gh-seg'); pg.wait_for_timeout(250); shot(pg,f't{n}')
    press(pg,'Bật','.gh-seg'); press(pg,'FG','.gh-seg'); press(pg,'Giữ yên chữ'); press(pg,'FPS muốn đạt'); press(pg,'Ảnh','.gh-seg'); press(pg,'DAS','.gh-seg'); pg.wait_for_timeout(200)
    assert 'Trả 4 mục về tự động' in mid(pg), mid(pg)[-300:]
    pg.evaluate("CALLS=[]"); press(pg,'Lưu và áp dụng'); pg.wait_for_timeout(700); c=pg.evaluate('CALLS')[0]; print(c); assert c[2]=={'source':'dlss','spoof':'true','stillUi':True,'dynamic':60,'shader':'das'}
    pg.keyboard.press('Escape'); b.close()
    # does this copy write its achievements
    b=launch(pw); pg=page(b,h=560,_data=data,look=LOOK); pg.on('pageerror',lambda e: errors.append(str(e))); pg.evaluate(G); game(); press(pg,'Cúp','.gh-act'); pg.wait_for_timeout(700); t=mid(pg); shot(pg,'cup'); print(t[:700].replace('\n','|')); assert 'Bản này có ghi cúp không?' in t
    b.close()
    # the PC
    ST=dict(error=None,locked=False,games=[dict(id='g1',title='Hades')],stats=dict(cpu=12,ramUsed=12e9,ramTotal=32e9,gpu=40,gpuC=55,gpuWatts=90,vramUsed=3e9),sound=dict(level=40,mute=False),held=None,rights=dict(play=True,files=True,power=True,shot=True))
    b,pg0=launch(pw),None; pg=page(b,h=560,_data=data,look=LOOK); pg.on('pageerror',lambda e: errors.append(str(e))); pg.evaluate(S,[ST0,ON])
    pg.evaluate("""st=>{window.KNOWN=false;let n=0;MOCK.pc_known=()=>({known:KNOWN});MOCK.pc_meet=()=>({code:'482913'});MOCK.pc_met=()=>({stage:++n>3?(KNOWN=true,'accepted'):'waiting'});
     MOCK.pc_ask=(u,w,b)=>{CALLS.push([w,b]);return w==='state'?st:w==='library'?{games:[{id:'g1',title:'Hades',steam:1145360,lastMs:Date.now()-9e6,running:true,lost:false},{id:'g2',title:'Alan Wake 2',steam:null,lastMs:0,running:false,lost:false}]}:w==='power'&&!b.sure?{confirm:true,holds:['game']}:w==='folders'?{folders:[{id:'f',name:'Phim',write:true,there:true}]}:w==='files/list'?{files:[{name:'phim hè.mkv',dir:false,size:3e9,atMs:Date.now()-8e7}]}:w==='windows'?{windows:[{id:1,title:'Hades',program:'Hades.exe',front:true}]}:{ok:true}}}""",ST)
    go(pg,5); press(pg,'Remote PC'); pg.wait_for_timeout(900); assert 'Ghép với Game Hub trên PC' in mid(pg); press(pg,'Ghép với Game Hub'); pg.wait_for_timeout(1300); shot(pg,'pair'); assert '482913' in body(pg)
    pg.wait_for_timeout(9000); shot(pg,'paired'); print(body(pg)[-300:].replace('\n','|')); 
    press(pg,'Đóng','body button,body .gh-press'); pg.wait_for_timeout(1200); t=mid(pg); assert 'Đã nối' in t and 'Tiếp tục Hades' in t, t[:900]; pg.evaluate("document.querySelector('.gh-mid').scrollTop=330"); pg.wait_for_timeout(300); shot(pg,'hub')
    press(pg,'File','.gh-pill'); pg.wait_for_timeout(500); press(pg,'Phim','body .gh-press'); pg.wait_for_timeout(500); shot(pg,'files'); assert 'phim hè.mkv' in body(pg); b.close()
assert not errors, errors
from PIL import Image
im=[Image.open(f'w_{i}.png').convert('RGB') for i in names]; W=max(i.width for i in im); H=max(i.height for i in im); o=Image.new('RGB',(W*4,H*((len(im)+3)//4)),'#444')
for n,i in enumerate(im): o.paste(i,((n%4)*W,(n//4)*H))
o.save('w.png'); print('run180 OK',names,o.size)
