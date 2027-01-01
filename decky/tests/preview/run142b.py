from look2 import *
import re
fr="()=>{const f=document.querySelector('.gh-frame').getBoundingClientRect(),t=document.querySelector('.gh-foot').getBoundingClientRect(),b=document.querySelector('#box');return [f.top,f.bottom,t.top,b.scrollTop].map(Math.round)}"
on="()=>document.querySelector('.gh-on')?.querySelector('[data-k]')?.getAttribute('data-k')??document.querySelector('.gh-on')?.textContent"
top_="()=>document.querySelector('.gh-mid').scrollTop"
pill="()=>document.querySelector('.gh-here').textContent"
idle=dict(now_playing=None)
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    pg=page(b,_data=idle); still=pg.evaluate(fr); assert still==[60,360,318,0],still
    # every button of every place is walked over, as Steam does it: nothing around the page moves
    seen=0
    for i in range(6):
        go(pg,i)
        n=pg.evaluate("()=>document.querySelectorAll('.gh-press,.gh-row').length")
        for k in range(min(n,45)):
            pg.evaluate("k=>{const x=document.querySelectorAll('.gh-press,.gh-row')[k];if(x){x.focus({preventScroll:false});x.scrollIntoView({block:'center'})}}",k); pg.wait_for_timeout(18); assert pg.evaluate(fr)==still,(i,k,pg.evaluate(fr)); seen+=1
    print('still over',seen,'buttons')
    # RB goes round the six places from wherever it stands, LT and RT through the tabs
    go(pg,0); order=[]
    for _ in range(7):
        order.append(pg.evaluate(pill)); pg.evaluate("()=>{const x=document.querySelector('.gh-mid .gh-press');x.focus()}"); pg.keyboard.press('e'); pg.wait_for_timeout(500)
    print(order); assert order==['Home','Game','Khám phá','Save','Cúp','Công cụ','Home']
    go(pg,1) if pg.evaluate(pill)!='Game' else None
    tab="()=>document.querySelector('[data-chosen]').textContent"
    a=pg.evaluate(tab); pg.keyboard.press('c'); pg.wait_for_timeout(300); c=pg.evaluate(tab); assert a!=c and pg.evaluate(pill)=='Game',(a,c); 
    h=pg.evaluate("()=>document.querySelector('.gh-box').getBoundingClientRect().top")
    pg.keyboard.press('z'); pg.wait_for_timeout(300); assert pg.evaluate(tab)==a
    # to a game and back: same cover, same height; then all is read again and nothing moves
    pg.evaluate("()=>{const r=document.querySelectorAll('.gh-cover')[6];r.focus();r.scrollIntoView({block:'nearest'})}"); pg.wait_for_timeout(100); was=(pg.evaluate(on),pg.evaluate(top_))
    pg.evaluate("()=>document.querySelector('.gh-on').click()"); pg.wait_for_timeout(700); assert pg.evaluate(on)!=was[0]
    pg.keyboard.press('Escape'); pg.wait_for_timeout(900); now=(pg.evaluate(on),pg.evaluate(top_)); assert now==was,(was,now)
    pg.evaluate("""()=>{window.N=0;new MutationObserver(l=>N+=l.length).observe(document.querySelector('.gh-mid'),{subtree:true,childList:true,characterData:true,attributes:true});const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a));for(const n of ['synced','played','hours'])e(n,{uploaded:[]})}"""); pg.wait_for_timeout(700)
    assert pg.evaluate('N')==0,pg.evaluate('N'); assert (pg.evaluate(on),pg.evaluate(top_))==was
    # a game was closed: what changed is there without going away and coming back
    pg.evaluate("()=>document.querySelectorAll('.gh-cover')[0].focus()"); pg.wait_for_timeout(200); was=(pg.evaluate(on),pg.evaluate(top_)); pg.evaluate("()=>{window.N=0}")
    pg.evaluate("""()=>{MOCK.timeline=JSON.parse(JSON.stringify(MOCK.timeline));for(const g of MOCK.timeline.summary.games)g.totalMs+=36e5*7;(EV.played||[]).forEach(f=>f())}"""); pg.wait_for_timeout(500); assert pg.evaluate('N')>0; assert (pg.evaluate(on),pg.evaluate(top_))==was; print('refresh ok')
    # popups: over the menu while it is open, also with another plugin in it; Steam's own when it is closed
    pg.evaluate("()=>{TOASTS.length=0;(EV.reached||[]).forEach(f=>f({game:'Hades',steam:1145360,earlier:false,trophies:[{name:'x1',title:'Thoát khỏi địa ngục',icon:''}]}))}"); pg.wait_for_timeout(400)
    r=pg.evaluate("()=>{const x=document.querySelector('.gh-said-here .gh-pop').getBoundingClientRect();return [x.left,x.top,x.right,x.bottom].map(Math.round)}"); print('popup',r); assert r[0]>=0 and r[2]<=310 and r[1]>=40 and pg.evaluate('TOASTS.length')==0; pg.screenshot(path='n_popup.png')
    assert pg.evaluate("()=>document.elementFromPoint(150,70).closest('.gh-said-here')==null") # nothing is blocked
    pg.wait_for_timeout(4300); assert pg.evaluate("document.querySelectorAll('.gh-said-here').length")==0
    pg.evaluate("()=>{panel(false);window.MENU=true}"); pg.wait_for_timeout(200)
    say="t=>(EV.reached||[]).forEach(f=>f({game:'Hades',steam:1145360,earlier:false,trophies:[{name:t,title:t,icon:''}]}))"
    pg.evaluate(say,'x2'); pg.wait_for_timeout(300); assert pg.evaluate("document.querySelectorAll('.gh-said-here').length")==1 and pg.evaluate('TOASTS.length')==0
    pg.evaluate("()=>{window.MENU=false}"); pg.evaluate(say,'x3'); pg.wait_for_timeout(200); assert pg.evaluate('TOASTS.length')==1; print('popups ok'); pg.close()
    # in a game
    pg=page(b); pg.wait_for_timeout(500); assert pg.get_by_text('Trở lại game').count()==1 and 'Đang chơi' in pg.locator('.gh-mid').inner_text(); assert pg.evaluate(fr)==still; pg.close()
    # conflict
    pg=page(b,_data=idle); pg.evaluate("()=>{window.LOG=[];MOCK.choose=(...a)=>{LOG.push(a);return{}}}"); go(pg,3); press(pg,'Stardew'); press(pg,'Trên Drive'); press(pg,'Lấy bản trên Drive'); l=pg.evaluate('LOG'); print(l); assert len(l)==1 and l[0][2]; pg.close()
    # frame generation: what is missing comes first, then the plan, install, other numbers, undo
    pg=page(b,_data=idle)
    pg.evaluate("""()=>{window.LOG=[];MOCK.graphics_look={...MOCK.graphics_look,packages:{}};const off=MOCK.graphics_look.profile;const ok={status:'installed-unverified',fg:'xemfg-mod',sr:'native',multiplier:3,receiptId:'r',newOptions:MOCK.graphics_plan.newOptions};
      MOCK.graphics_fetch=async()=>{LOG.push(['fetch']);(EV.graphics_fetch||[]).forEach(f=>f({name:'OptiScaler',part:.4}));await new Promise(r=>setTimeout(r,900));MOCK.graphics_look={...MOCK.graphics_look,packages:{optiscaler:true,'mfg-unlocker':true}};return{added:['optiscaler']}};
      const plan=MOCK.graphics_plan;MOCK.graphics_plan=(...a)=>{LOG.push(['plan',...a]);return plan};
      MOCK.graphics_apply=(...a)=>{LOG.push(['apply',...a]);return{receiptId:'r',newOptions:plan.newOptions}};
      MOCK.graphics_commit=(...a)=>{LOG.push(['commit',...a]);MOCK.graphics_look={...MOCK.graphics_look,profile:ok};return{}};
      MOCK.graphics_tune=(...a)=>{LOG.push(['tune',...a]);return{}};
      MOCK.graphics_rollback=(...a)=>{LOG.push(['rollback',...a]);MOCK.graphics_look={...MOCK.graphics_look,profile:off};return{restored:4,conflicts:[],options:'PROTON_LOG=1 %command%',newOptions:plan.newOptions}}}""")
    go(pg,1); press(pg,'','.gh-cover'); press(pg,'Đồ họa','.gh-act'); press(pg,'Nâng cao'); press(pg,'Độ nét'); press(pg,'Độ nét'); pg.screenshot(path='n_more.png'); press(pg,'Cấu hình')
    pg.evaluate("()=>[...document.querySelectorAll('.gh-mid .gh-pill')].find(x=>x.textContent.includes('Xem và cài')).click()"); pg.wait_for_timeout(350); pg.screenshot(path='n_fetch.png'); assert pg.get_by_text('Đang tải gói, 40%').count()==1
    pg.wait_for_timeout(1300); pg.get_by_text('Cài và áp dụng',exact=True).click(); pg.wait_for_timeout(1500); pg.screenshot(path='n_done.png')
    l=pg.evaluate('LOG'); print([x[0] for x in l]); assert [x[0] for x in l]==['fetch','plan','apply','commit'] and l[1][-2]=={'sharp':0.1},l[1]
    press(pg,'Nâng cao'); press(pg,'VSync'); press(pg,'Lưu và áp dụng'); assert pg.evaluate('LOG.at(-1)')[0]=='tune' and pg.evaluate('LOG.at(-1)')[2]['vsync'] is True
    press(pg,'Cấu hình'); press(pg,'Tắt và hoàn tác'); pg.locator('#modal button').first.click(); pg.wait_for_timeout(1200); assert pg.evaluate('appDetailsStore.GetAppDetails().strLaunchOptions')=='PROTON_LOG=1 %command%'
    pg.close()
    # what can't be done says only that
    pg=page(b,_data=idle); pg.evaluate("()=>{MOCK.graphics_fetch=()=>({error:'NETWORK',detail:'OptiScaler'});MOCK.graphics_look={...MOCK.graphics_look,packages:{}};window.P=0;MOCK.graphics_plan=()=>{P++}}"); go(pg,1); press(pg,'','.gh-cover'); press(pg,'Đồ họa','.gh-act'); press(pg,'Xem và cài'); assert pg.evaluate('P')==0; pg.close()
    # the look of before
    pg=page(b,700,_data=idle,classic=True); assert pg.locator('.gh-foot').count()==0; tap(pg,'Khám phá'); pg.keyboard.press('Escape'); pg.wait_for_timeout(500); pg.screenshot(path='t_classic.png'); pg.close()
    pg=page(b,_data=idle,graphics=False); go(pg,5); assert pg.get_by_text('Đồ họa và Frame Gen').count()==0; pg.close()
    # a download list with holes in it, and one that throws
    pg=page(b,_data=idle); pg.evaluate("()=>{MOCK._store.downloads=[null,{title:'x'},{shop:'steam',objectId:'9',title:'Lạ',step:'verifying'}]}"); go(pg,5); press(pg,'Tải xuống'); assert pg.get_by_text('Lạ',exact=True).count(); pg.close()
    # closing a game: one message, of that game
    pg=page(b); pg.evaluate("()=>{panel(false)}"); pg.wait_for_timeout(200); pg.evaluate("""()=>{const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a)); TOASTS.length=0;
      e('game',{step:'ready',title:'God of War',shortcut:3000000777,steam:1593500,session:'s1',game:'g'}); LIFE({unAppID:3000000777,bRunning:false});
      e('game',{step:'closed',title:'God of War',shortcut:3000000777,steam:1593500,session:'s1',game:'g'}); e('job',{session:'s1',job:'j',title:'God of War'});
      e('synced',{uploaded:['Hades'],restored:[],conflicts:[],found:[]});}"""); pg.wait_for_timeout(2300)
    pg.evaluate("""()=>{const e=(n,...a)=>(EV[n]||[]).forEach(f=>f(...a)); const f={session:'s1',job:'j',game:'g',title:'God of War',steam:1593500,shortcut:3000000777,status:'synced',verifiedRemote:true}; e('finished',f); e('finished',f); e('synced',{uploaded:['God of War'],restored:[],conflicts:[],found:[]})}"""); pg.wait_for_timeout(500)
    t=pg.evaluate("TOASTS.map(t=>t.body?.props?.popup?.text+' / '+t.body?.props?.popup?.title)"); print(t); assert len(t)==3 and t[-1].startswith('Đã sao lưu tiến trình / God'),t
    pg.close(); b.close()
print('UI 1.4.2 paths OK')
