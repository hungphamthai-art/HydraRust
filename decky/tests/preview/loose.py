from look2 import *
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    # Decky without a place for the title, other heights of the panel, and longer words
    for h in (330,360,420,700):
        pg=page(b,h,_data=dict(now_playing=None)); f=pg.evaluate("()=>[document.querySelector('.gh-frame').getBoundingClientRect().bottom,document.querySelector('.gh-foot').getBoundingClientRect().bottom]"); print(h,f); assert f==[h,h]; pg.close()
    pg=page(b,_data=dict(now_playing=None),look=dict(color='hub',text=115),look142=True); pg.screenshot(path='n_big.png'); assert pg.evaluate("()=>document.querySelector('.gh-foot').getBoundingClientRect().bottom")==360; pg.close()
    pg=page(b,220,_data=dict(now_playing=None)); print(pg.evaluate("()=>document.querySelector('.gh-frame').className")); go(pg,5); pg.evaluate("()=>document.querySelector('#box').scrollTop=120"); pg.wait_for_timeout(200); f=pg.evaluate("()=>document.querySelector('.gh-foot').getBoundingClientRect().bottom"); print('loose',f); pg.close(); b.close()
