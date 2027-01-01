from shots import *
W='CLICK'
def go(pg,i): pg.evaluate(f"()=>document.querySelectorAll('.gh-foot-one')[{i}].click()"); pg.wait_for_timeout(900)
def press(pg,t,sel='.gh-mid .gh-press,.gh-mid .gh-row'): pg.evaluate("([t,s])=>{const x=[...document.querySelectorAll(s)].find(x=>x.textContent.includes(t));if(!x)throw Error('no '+t);x.click()}",[t,sel]); pg.wait_for_timeout(900)
if __name__=='__main__':
  with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    pg=page(b,_data=dict(now_playing=None)); names=[]
    def shot(n): pg.screenshot(path=f'n_{n}.png'); names.append(n)
    go(pg,5)
    for t in ['Tải xuống','Quản lý file','Dọn dung','Việt hóa','Thống kê','Lịch sử','Dấu ấn','Nguồn tải','Cài đặt','Đồ họa và']:
        press(pg,t); shot('t'+str(len(names))); pg.evaluate("document.querySelector('#arrow').click()"); pg.wait_for_timeout(500); assert pg.evaluate('CLOSED')==0
    go(pg,3); shot('saves'); press(pg,'Stardew'); shot('conf'); go(pg,4); shot('trophies'); go(pg,2); shot('discover')
    pg.evaluate("()=>document.querySelector('.gh-mid').scrollTop=170"); pg.wait_for_timeout(600); shot('disc2')
    pg.evaluate("()=>document.querySelector('.gh-title .gh-press:last-child').click()")
    b.close()
  from PIL import Image
  R=(len(names)+4)//5
  o=Image.new('RGB',(5*480,R*560),'#555')
  for i,n in enumerate(names): o.paste(Image.open(f'n_{n}.png').resize((465,540)),((i%5)*480,(i//5)*560))
  o.save('n2.png')
