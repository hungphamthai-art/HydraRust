from look2 import *
with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    names=[]
    pg=page(b,h=380,_data=dict(now_playing=None))
    def shot(n): pg.screenshot(path=f'v_{n}.png'); names.append(n)
    shot('home')
    for i,n in enumerate(['','library','discover','saves','trophies','tools']):
        if i: go(pg,i); shot(n)
    press(pg,'Lịch sử'); shot('history'); go(pg,5) 
    go(pg,1); press(pg,'','.gh-cover'); shot('game'); press(pg,'Đồ họa','.gh-act'); shot('gfx')
    pg.close(); pg=page(b,h=380); shot('playing'); b.close()
from PIL import Image
o=Image.new('RGB',(5*480,-(-len(names)//5)*585),'#555')
for i,n in enumerate(names): o.paste(Image.open(f'v_{n}.png').resize((465,570)),((i%5)*480,(i//5)*585))
o.save('v.png')
