from shots import *
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    idle=dict(now_playing=None)
    pg=page(b,_data=idle); pg.wait_for_timeout(800); print(pg.evaluate("()=>{const f=document.querySelector('.gh-frame').getBoundingClientRect(),b=document.querySelector('#box');return [f.top,f.bottom,b.scrollTop,b.scrollHeight,b.clientHeight]}")); pg.screenshot(path='n_home.png')
    for i,n in enumerate(['home','library','discover','saves','trophies','tools']):
        if i: pg.evaluate(f"()=>document.querySelectorAll('.gh-foot-one')[{i}].click()"); pg.wait_for_timeout(900); pg.screenshot(path=f'n_{n}.png')
    pg.evaluate("()=>document.querySelectorAll('.gh-foot-one')[1].click()"); pg.wait_for_timeout(500)
    pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')][0].click()"); pg.wait_for_timeout(900); pg.screenshot(path='n_game.png')
    pg.evaluate("()=>[...document.querySelectorAll('.gh-act')].find(x=>x.textContent=='Đồ họa')?.click()"); pg.wait_for_timeout(900); pg.screenshot(path='n_gfx.png')
    pg.close()
    pg=page(b); pg.wait_for_timeout(600); pg.screenshot(path='n_playing.png'); pg.close(); b.close()
from PIL import Image
o=Image.new('RGB',(5*480,2*560),'#555')
for i,n in enumerate(['home','playing','library','game','gfx','discover','saves','trophies','tools']): o.paste(Image.open(f'n_{n}.png').resize((465,540)),((i%5)*480,(i//5)*560))
o.save('n.png')
