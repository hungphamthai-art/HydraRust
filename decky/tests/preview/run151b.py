import re
src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
def shot(pg,n): pg.screenshot(path=f'j_{n}.png'); names.append(n)
NP=dict(title='God of War',shortcut=IDS[0],step='written',modifiedMs=now-6e4,session='s',game='g'); live={**data,'now_playing':NP}
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=560,_data=live,look=LOOK); pg.wait_for_timeout(800); shot(pg,'home')
    txt=lambda: pg.locator('.gh-mid').inner_text()
    print(txt()[:60].replace('\n','|')); assert 'Đang chơi' in txt() and 'Thành tựu của game này' in txt() and 'Thành tựu nổi bật' not in txt()
    pg.evaluate("document.querySelector('.gh-mid').scrollTop=330"); pg.wait_for_timeout(300); shot(pg,'home2'); pg.evaluate("document.querySelector('.gh-mid').scrollTop=1200"); pg.wait_for_timeout(300); shot(pg,'home3')
    go(pg,4); pg.wait_for_timeout(600); shot(pg,'cups'); assert 'Xem cúp của tất cả game' in txt()
    press(pg,'Xem cúp của tất cả game'); pg.wait_for_timeout(600); shot(pg,'cupsall'); assert 'Xem cúp của tất cả game' not in txt()
    go(pg,0); pg.evaluate("()=>{MOCK.now_playing=null;(EV['game']||[]).forEach(f=>f({step:'closed',title:'God of War',shortcut:3000000777,session:'s',game:'g'}))}"); pg.wait_for_timeout(1500); shot(pg,'after'); print('sau khi thoát:','Đang chơi' in txt(), 'Thành tựu của game này' in txt())
    go(pg,4); pg.wait_for_timeout(400); assert 'Xem cúp của tất cả game' not in txt(); b.close()
