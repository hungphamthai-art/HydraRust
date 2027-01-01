import re
src=open('run150.py').read(); exec(src[:src.index('with sync_playwright')])
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=700,_data=data,look=LOOK)
    pg.evaluate("""()=>{window.CALLS=[];const now=Date.now();
      const pl=c=>[{id:'aa',name:'…3f21',modified:now-3e6,chosen:c==='aa'},{id:'bb',name:'…9c0e',modified:now-9e7,chosen:c==='bb'}];
      for(const k of Object.keys(MOCK.trophy_files)) MOCK.trophy_files[k]={program:true,keepers:[],records:[{engine:'RUNE Ubisoft',state:'several',modified:0,players:pl()}]};
      MOCK.seek_sources=(...a)=>{CALLS.push(['seek',...a]);return{records:[],fresh:[{path:'steamuser/AppData/Roaming/GSE Saves/1888930/achievements.json',modified:now-6e4,bytes:90}]}};
      MOCK.choose_source=(...a)=>{CALLS.push(['choose',...a]);for(const k of Object.keys(MOCK.trophy_files)) MOCK.trophy_files[k].records=[{engine:'RUNE Ubisoft',state:'empty',modified:now-3e6,players:pl(a[2])}];return{}}}""")
    pg.evaluate("()=>window.dispatchEvent(new Event('focus'))")
    go(pg,1); pg.evaluate("()=>[...document.querySelectorAll('.gh-cover')].find(x=>x.querySelector('[data-k=thelastofusparti]')).click()"); pg.wait_for_timeout(900); press(pg,'Cúp','.gh-act'); pg.wait_for_timeout(500)
    press(pg,'Dò lại nguồn'); pg.wait_for_timeout(1200); pg.screenshot(path='n1.png'); print('players', pg.locator('.gh-pill',has_text='Hồ sơ').count())
    if True: pg.locator('.gh-pill',has_text='3f21').first.dispatch_event('click'); pg.wait_for_timeout(900)
    pg.screenshot(path='n2.png'); print(pg.evaluate('CALLS'))
    pg.evaluate("()=>{window.TXT=[];MOCK.health_save=(t,k)=>{TXT.push([t.length,k]);return k===false?{text:t}:{file:'GameHub bao cao.txt'}}}")
    go(pg,5); press(pg,'Kiểm tra app'); press(pg,'Toàn bộ'); pg.wait_for_timeout(5000)
    n=pg.evaluate("[...document.querySelectorAll('.gh-pill')].length"); 
    pg.evaluate("()=>{window.COP='';document.addEventListener('copy',()=>{COP=document.activeElement.value||''})}")
    pg.evaluate("[...document.querySelectorAll('.gh-pill')].at(2).click()"); pg.wait_for_timeout(400); pg.evaluate("[...document.querySelectorAll('.gh-pill')].at(3).click()"); pg.wait_for_timeout(600)
    print(pg.evaluate("TXT"), len(pg.evaluate("COP")), pg.evaluate("document.querySelectorAll('textarea').length")); pg.screenshot(path='n3.png'); b.close()
from PIL import Image
im=[Image.open(f'n{i}.png').convert('RGB') for i in (1,2,3)]; o=Image.new('RGB',(sum(i.width for i in im),max(i.height for i in im)));x=0
for i in im: o.paste(i,(x,0)); x+=i.width
o.save('n.png')
