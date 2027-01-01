from look2 import *
CELLS="()=>[...document.querySelectorAll('.gh-foot-sign svg,.gh-foot .gh-key')].map(x=>{const r=x.getBoundingClientRect();return [r.left,r.top,r.width].map(v=>Math.round(v*10)/10).join()}).join(' ')"
TOP="()=>document.querySelector('.gh-mid').scrollTop"
MAX="()=>{const m=document.querySelector('.gh-mid');return m.scrollHeight-m.clientHeight}"
FRAME="()=>['.gh-frame','.gh-foot','.gh-title','.gh-mid'].map(s=>{const r=document.querySelector(s).getBoundingClientRect();return [r.left,r.top,r.right,r.bottom].map(Math.round).join()}).join(' | ')"
# Steam scrolls smoothly, a little at a time, and to where it likes
STEAM="k=>{const all=[...document.querySelectorAll('.gh-content-x,.gh-mid .gh-press,.gh-mid .gh-row,.gh-mid .gh-bar')];const x=all[k];if(!x)return;x.focus({preventScroll:true});x.scrollIntoView({block:'center',behavior:'smooth'})}"
idle=dict(now_playing=None)
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    pg=page(b,h=380,_data=idle); cells=pg.evaluate(CELLS); frame=pg.evaluate(FRAME); print(frame)
    n=0
    def same(w):
        assert pg.evaluate(CELLS)==cells,(w,pg.evaluate(CELLS),cells); f=pg.evaluate(FRAME); assert f==frame,(w,f)
    def walk(w):
        global n
        same(w); N=pg.evaluate("()=>document.querySelectorAll('.gh-mid .gh-press,.gh-mid .gh-row,.gh-mid .gh-bar').length")
        order=list(range(min(N,30)))
        for k in order+order[::-1]:
            pg.evaluate(STEAM,k); pg.wait_for_timeout(35); n+=1
            r=pg.evaluate("()=>{const e=document.activeElement;if(!e.closest('.gh-mid'))return [0,0,0,0];const x=e.getBoundingClientRect(),m=document.querySelector('.gh-mid').getBoundingClientRect();return [x.top-m.top,m.bottom-x.bottom,x.height,m.height].map(Math.round)}")
            assert r[2]>r[3]-20 or (r[0]>=-1 and r[1]>=-1),(w,k,r)
        pg.wait_for_timeout(500)
        # back on its first button: the page is at its very top
        assert pg.evaluate(TOP)==0,(w,pg.evaluate(TOP)); same(w)
    for i in range(6): go(pg,i); walk(f'place {i}')
    for t in ['Tải xuống','Quản lý file','Dọn dung','Việt hóa','Thống kê','Lịch sử','Dấu ấn','Nguồn tải','Cài đặt','Đồ họa và']:
        go(pg,5); press(pg,t); walk(t); pg.evaluate("document.querySelector('#arrow').click()"); pg.wait_for_timeout(300)
    go(pg,1); press(pg,'','.gh-cover'); assert pg.evaluate("document.activeElement.textContent")=='Chơi'; walk('game'); press(pg,'Đồ họa','.gh-act'); walk('graphics')
    print('nothing around the page moved over',n,'steps')
    # the video of 22:14: down, up again, and then to the arrow
    go(pg,0); pg.evaluate(STEAM,9); pg.wait_for_timeout(600); 
    pg.evaluate("()=>document.querySelector('.gh-mid').scrollTop=90"); pg.wait_for_timeout(500); assert pg.evaluate(TOP)==90,'a finger moves it as it likes'
    pg.evaluate("()=>document.querySelector('#arrow').focus()"); pg.wait_for_timeout(100); assert pg.evaluate(TOP)==0
    # down to the last button: the very end
    N=pg.evaluate("()=>document.querySelectorAll('.gh-mid .gh-press,.gh-mid .gh-row,.gh-mid .gh-bar').length"); pg.evaluate(STEAM,N-1); pg.wait_for_timeout(700); assert abs(pg.evaluate(TOP)-pg.evaluate(MAX))<=1
    # Steam's line of hints takes two rows: the bar comes along
    pg.evaluate("()=>document.querySelector('#box').style.height='345px'"); pg.wait_for_timeout(300); f=pg.evaluate("()=>document.querySelector('.gh-foot').getBoundingClientRect().bottom"); assert f==345,f
    pg.evaluate("()=>document.querySelector('#box').style.height='380px'"); pg.wait_for_timeout(300); same('hints')
    # LT and RT: one ring, on the chosen tab
    go(pg,5); press(pg,'Lịch sử')
    for _ in range(6):
        pg.evaluate("()=>document.querySelector('.gh-tab-on').focus()"); pg.keyboard.press('c'); pg.wait_for_timeout(150)
        assert pg.evaluate("()=>document.activeElement.classList.contains('gh-tab-on')&&document.querySelectorAll('.gh-tabs .gh-on').length===1")
    pg.close()
    # a graphics installation, with the panel taken away by the window over it, and Steam's page kept old
    for stale,ok in ((True,True),(False,False)):
        pg=page(b,h=380,_data=idle)
        pg.evaluate("""([stale,ok])=>{window.LOG=[];const off=MOCK.graphics_look.profile;const real={strShortcutExe:'"/g/GoW.exe"',strLaunchOptions:''};const old={...real};
          appDetailsStore.GetAppDetails=()=>stale?old:real; SteamClient.Apps.RegisterForAppDetails=(i,f)=>{setTimeout(()=>f({...real}),5);return{unregister(){}}};
          SteamClient.Apps.SetShortcutLaunchOptions=(i,t)=>setTimeout(()=>{real.strLaunchOptions=t},300);SteamClient.Apps.SetAppLaunchOptions=SteamClient.Apps.SetShortcutLaunchOptions;window.REAL=real;
          const plan={...MOCK.graphics_plan,oldOptions:'',newOptions:'WINEDLLOVERRIDES="dxgi=n,b" %command%'};
          MOCK.graphics_plan=(...a)=>{LOG.push(['plan',...a]);return plan};
          MOCK.graphics_apply=async(...a)=>{LOG.push(['apply']);await new Promise(r=>setTimeout(r,900));return ok?{receiptId:'r',newOptions:plan.newOptions}:{error:'GAME_RUNNING'}};
          MOCK.graphics_commit=()=>{LOG.push(['commit']);const p={status:'installed-unverified',fg:'xemfg-mod',sr:'fsr4',multiplier:3,receiptId:'r',newOptions:plan.newOptions};MOCK.graphics_look={...MOCK.graphics_look,profile:p};return p};
          MOCK.graphics_rollback=()=>{LOG.push(['rollback']);return{restored:1,conflicts:[],options:'',newOptions:plan.newOptions}}}""",[stale,ok])
        go(pg,1); press(pg,'','.gh-cover'); press(pg,'Đồ họa','.gh-act'); press(pg,'Xem và cài'); l=pg.evaluate('LOG'); print(l[0][5:9]); assert l[0][5:8]==['fsr4','xemfg-mod',3]
        pg.evaluate("()=>panel(false)"); pg.get_by_text('Cài và áp dụng',exact=True).click(); pg.wait_for_timeout(300); pg.evaluate("()=>panel(true)"); pg.wait_for_timeout(300)
        assert pg.get_by_text('Đang chép file vào game').count()==1; pg.screenshot(path=f'v_inst{int(ok)}a.png'); pg.wait_for_timeout(3500)
        l=[x[0] for x in pg.evaluate('LOG')]; print(l); pg.screenshot(path=f'v_inst{int(ok)}b.png')
        if ok: assert l==['plan','apply','commit'] and pg.evaluate('REAL.strLaunchOptions').startswith('WINEDLL') and pg.get_by_text('bấm Insert').count()
        else: assert l==['plan','apply'] and pg.get_by_text('Game đang chạy').count() and pg.evaluate("document.querySelectorAll('.gh-pop').length")==0
        pg.close()
    # a game started while something else was open: the panel is on the game
    pg=page(b,h=380,_data=idle); go(pg,5); press(pg,'Lịch sử'); pg.evaluate("()=>(EV.game||[]).forEach(f=>f({step:'ready',title:'God of War',shortcut:3000000777,steam:1593500,session:'s',game:'g'}))"); pg.wait_for_timeout(700); assert pg.get_by_text('Trở lại game').count()==1; pg.close()
    b.close()
print('UI 1.4.3 OK')
