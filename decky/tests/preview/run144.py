from look2 import *
idle=dict(now_playing=None)
SETUP="""()=>{window.SENT=[];window.SHOTS=[];MOCK.record_shot=n=>{SHOTS.push(n);return{kept:1,good:true}};MOCK.record_film=()=>({on:true,frames:9,screen:true,why:''});
MOCK.record_health=()=>({checks:[{name:'File của Game Hub',good:true,text:'Đủ'},{name:'Kết nối Steam',good:true,text:'Được'}]});
MOCK.diagnose=()=>({program:true,folder:true,prefix:true,proton:'GE',files:[{file:'a.sav',bytes:5,modified:1,kind:'binary'}]});MOCK.check_trophies=()=>({list:5});MOCK.record_probe=()=>[];MOCK.record_send=r=>{SENT.push(JSON.parse(JSON.stringify(r)));return{file:'/x/GameHub ghi loi.json',sent:true,video:5}}}"""
has=lambda pg,t: pg.evaluate("t=>[...document.querySelectorAll('.gh-mid .gh-press')].some(x=>x.textContent.includes(t))",t)
def stop(pg):
    if not has(pg,'Dừng và gửi'): press(pg,'Đang ghi lỗi')
    press(pg,'Dừng và gửi'); pg.wait_for_timeout(400)
def codes(pg): return sorted({f['code'] for f in pg.evaluate('SENT.at(-1).faults')})
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    # nothing wrong: nothing is said
    pg=page(b,h=380,_data=idle); pg.evaluate(SETUP); go(pg,5); press(pg,'Ghi lỗi và gửi'); pg.screenshot(path='rec0.png'); press(pg,'Ghi lại lúc tôi dùng'); pg.screenshot(path='rec1.png')
    for i in (0,1,2,3,4,5): go(pg,i)
    stop(pg); print('clean run:',[(f['code'],f['page'],f.get('more')) for f in pg.evaluate('SENT[0].faults')]); assert not pg.evaluate('SENT[0].faults')
    r=pg.evaluate('SENT[0]'); assert {'home','library','discover','saves','trophies','record'}<=set(r['sizes']) and len(r['happened'])>20 and r['sizes']['home']['around'] and r['sizes']['home']['title']; print(len(json.dumps(r))//1024,'KB'); pg.screenshot(path='rec2.png')
    # broken on purpose, one thing after the other
    press(pg,'Ghi lại lúc tôi dùng'); stir="()=>document.dispatchEvent(new CustomEvent('vgp_onbuttondown',{detail:{button:6}}))"
    pg.evaluate(stir); pg.wait_for_timeout(100); pg.evaluate("()=>{document.querySelector('.gh-foot').style.paddingLeft='22px'}"); pg.wait_for_timeout(900)
    pg.evaluate("()=>{document.querySelector('.gh-foot').style.paddingLeft=''}"); go(pg,0)
    pg.evaluate("()=>{const i=document.createElement('img');i.src='data:image/png;base64,AAAA';document.querySelector('.gh-mid .gh-n').prepend(i);const s=document.querySelector('.gh-mid .gh-pill svg');s.style.width='1px';s.style.height='1px'}"); pg.evaluate(stir); pg.wait_for_timeout(900)
    pg.evaluate("()=>{const f=document.querySelector('.gh-foot');f.style.display='none'}"); pg.evaluate(stir); pg.wait_for_timeout(900); pg.evaluate("()=>{const f=document.querySelector('.gh-foot');f.style.display=''}")
    pg.evaluate("()=>{const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a));e('game',{step:'searching',title:'Phantom Blade Zero',shortcut:3000000777,session:'s',game:'g'})}"); pg.wait_for_timeout(300)
    pg.evaluate("()=>{const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a));e('game',{step:'closed',title:'Phantom Blade Zero',shortcut:3000000777,session:'s',game:'g'});e('finished',{session:'s',job:'j',title:'Phantom Blade Zero',status:'no-save'})}"); pg.wait_for_timeout(300)
    pg.evaluate("()=>{MOCK.graphics_plan=()=>({...{planId:'p',installId:'a',files:[],bytes:0,oldOptions:'',newOptions:'x'},blockers:[{code:'READ_ONLY'}]});MOCK.graphics_state=()=>{throw Error('boom')}}"); go(pg,1); press(pg,'','.gh-cover'); press(pg,'Đồ họa','.gh-act'); press(pg,'Xem và cài'); pg.evaluate("()=>{const m=document.querySelector('#modal');m&&(m.style.display='none')}")
    go(pg,5); press(pg,'Đồ họa và')
    pg.evaluate("()=>window.dispatchEvent(new ErrorEvent('error',{message:'x',error:Error('GameHub broke')}))"); pg.evaluate("document.querySelector('#arrow').click()"); pg.wait_for_timeout(500)
    stop(pg); c=codes(pg); print(c)
    for want in ('moved','picture-gone','icon-gone','foot-gone','save-missing','save','graphics','call graphics_state','error'): assert want in c,want
    assert pg.evaluate("SENT.at(-1).faults.find(f=>f.code==='moved').more.sign1"); assert len(pg.evaluate('SHOTS'))>5; pg.screenshot(path='rec3.png'); pg.close()
    # by itself: all pages, then everything sent
    pg=page(b,h=380,_data=idle); pg.evaluate(SETUP); go(pg,5); press(pg,'Ghi lỗi và gửi'); press(pg,'Test toàn bộ app'); pg.wait_for_timeout(4000); pg.screenshot(path='rec4.png')
    pg.wait_for_function('SENT.length===1',timeout=200000); pg.wait_for_timeout(500); pg.screenshot(path='rec5.png'); r=pg.evaluate('SENT[0]')
    for one in r['checks']: print(' ','OK ' if one['good'] else 'BAD',one['name'],'|',one['text'])
    print([(f['code'],f['page'],f['text'],f.get('more')) for f in r['faults']]); assert len(r['games'])>=5 and len(r['sizes'])>=18
    names={x['name']:x['good'] for x in r['checks']}; assert names['Khung đứng yên'] and names['RB và LB'] and names['Mở từng trang'] and names['Thông báo']; pg.close()
    # with a game: opened, looked at, never closed; sent after the user left it
    pg=page(b,h=380,_data=idle); pg.evaluate(SETUP); pg.evaluate("()=>{window.RUN=[];SteamClient.Apps.RunGame=(...a)=>RUN.push(a);SteamClient.Apps.TerminateApp=()=>RUN.push('KILL')}"); go(pg,5); press(pg,'Ghi lỗi và gửi'); press(pg,'Test cả lúc mở game')
    pg.wait_for_function('RUN.length>0||(window.NAV||[]).includes("close")',timeout=200000); print(pg.evaluate('[RUN,NAV]')); assert pg.evaluate('SENT.length')==0
    t=pg.evaluate("()=>{const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a));e('game',{step:'ready',title:'God of War',shortcut:3000000777,session:'s',game:'g'})}"); pg.wait_for_timeout(29500); assert 'open' in pg.evaluate('NAV'); pg.screenshot(path='rec6.png')
    pg.evaluate("()=>{const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a));e('game',{step:'closed',title:'God of War',shortcut:3000000777,session:'s',game:'g'});e('finished',{session:'s',job:'j',title:'God of War',status:'synced'})}")
    pg.wait_for_function('SENT.length===1',timeout=60000); r=pg.evaluate('SENT[0]'); n={x['name']:x['good'] for x in r['checks']}; print(n); assert n['Mở game'] and n['Sao lưu save khi thoát game'] and 'KILL' not in pg.evaluate('RUN'); b.close()
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox']); pg=page(b,h=366,_data=idle)
    pg.evaluate("()=>{const e=MOCK.timeline.entries,o=e[0];e.unshift({...o,id:'u',kind:'unlocked',end:'closed',note:'Cúp X'},{...o,id:'v',kind:'earlier',end:'closed'},{...o,id:'w',kind:'unknown',end:'closed'})}")
    go(pg,5); press(pg,'Lịch sử'); assert 'chưa hiển thị được' not in pg.locator('.gh-mid').inner_text() and pg.get_by_text('Mở cúp').count(); pg.screenshot(path='hist.png'); pg.close()
    # another tool's OptiScaler; a game of DirectX 11; MAKO that is on
    def gfx(js):
        pg=page(b,h=366,_data=idle); pg.evaluate(js); go(pg,1); press(pg,'','.gh-cover'); press(pg,'Đồ họa','.gh-act'); return pg
    pg=gfx("()=>{window.ARGS=[];MOCK.graphics_look={...MOCK.graphics_look,others:[{name:'dxgi.dll',who:'OptiScaler'}]};const p=MOCK.graphics_plan;MOCK.graphics_plan=(...a)=>{ARGS.push(a);return p}}"); press(pg,'Thay OptiScaler cũ và cài'); assert pg.evaluate('ARGS[0].at(-1)')==True and pg.get_by_text('do công cụ khác cài').count(); pg.close()
    pg=gfx("()=>{MOCK.graphics_look={...MOCK.graphics_look,apiSeen:'dx11',api:'',fsrFg:false,suggestion:'mako'};SteamClient.Apps.RegisterForAppDetails=(i,f)=>{setTimeout(()=>f({strShortcutExe:'\"/g/GoW.exe\"',strLaunchOptions:'/x/mako-run %command%'}),5);return{unregister(){}}}}"); assert pg.get_by_text('MAKO đang bật sẵn').count(); pg.screenshot(path='mako.png'); press(pg,'×3','.gh-mid .gh-press'); assert pg.get_by_text('Game này không dùng DirectX 12').count(); pg.close(); b.close()
print('UI 1.4.5 recorder OK')
