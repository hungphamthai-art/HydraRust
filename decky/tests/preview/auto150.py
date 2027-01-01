import re
src=open('run147.py').read(); exec(src[:src.index('names=[]')])
names=[]
with sync_playwright() as pw:
    b=launch(pw); pg=page(b,h=700,_data=data,look=LOOK)
    pg.evaluate("()=>{window.ASK=[];const s=MOCK.store;MOCK.store=(w,d)=>{ASK.push(w);if(w==='record'){MOCK.achievement_support={games:[{title:'x',steam:4115450,step:'ready'}]};return{games:[{title:'Phantom Blade Zero',steam:4115450,step:'on'}]}}return typeof s==='function'?s(w,d):s}}")
    print('auto', pg.evaluate("ASK.filter(x=>x==='record').length"), pg.evaluate("document.body.innerText.includes('Đã tự bật ghi cúp')")); 
    pg.evaluate("()=>{MOCK.save_ids={ids:[[{path:'/s/4111',id:'4111',files:3,size:8e6,modifiedMs:Date.now()-9e8},{path:'/s/4222',id:'4222',files:1,size:2e4,modifiedMs:Date.now()-6e5,inside:'4111'}]]};window.CARRY=[];MOCK.carry_save=(...a)=>{CARRY.push(a);return new Promise(r=>setTimeout(()=>r({}),2500))}}")
    go(pg,3); press(pg,'God of War'); pg.wait_for_timeout(600); pg.screenshot(path='q_id1.png',full_page=True)
    print(pg.evaluate("[...document.querySelectorAll('button')].map(x=>x.textContent).filter(t=>/ID/.test(t))"))
    pg.locator('button',has_text='ID 4111').first.dispatch_event('click'); pg.wait_for_timeout(400); pg.locator('button',has_text='ID 4222').first.dispatch_event('click'); pg.wait_for_timeout(500)
    print('confirm', pg.locator('text=Chép save từ ID 4111 sang 4222').count()); pg.locator('button',has_text=re.compile('^Chép$')).first.dispatch_event('click'); pg.wait_for_timeout(2200); print('doing', pg.locator('.gh-doing').count(), pg.locator('.gh-turning').count()); pg.screenshot(path='q_id2.png'); pg.wait_for_timeout(1500); print(pg.evaluate('CARRY')); b.close()
