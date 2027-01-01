import subprocess,json,sys
from mock import *
from playwright.sync_api import sync_playwright
import re
subprocess.run('node_modules/.bin/esbuild pop.jsx --bundle --outfile=pop.js --alias:@decky/ui=./ui.jsx --alias:@decky/api=./api.js --alias:react=./node_modules/react --alias:react/jsx-runtime=./node_modules/react/jsx-runtime.js --alias:react-icons/fa=./node_modules/react-icons/fa --alias:react-icons/lu=./node_modules/react-icons/lu --jsx=automatic --log-level=error',shell=True,check=True)
OWN={'2358720':'wukong','4115450':'pbz','1145360':'hades','1593500':'gow'}
import os
def art(u,t):
    k=re.sub(r'\D','',u.split('/apps/')[-1][:12]) if '/apps/' in u else ''
    f=f'/home/claude/design/art/{OWN.get(k,"pbz")}-{"p" if t else "w"}.jpg'
    return open(f if os.path.exists(f) else f'/home/claude/design/art/pbz-{"p" if t else "w"}.jpg','rb').read()
P=dict(game='Phantom Blade Zero',title='Phantom Blade Zero',steam=4115450)
H=dict(title='Hades',steam=1145360)
W=dict(title='Black Myth: Wukong',steam=2358720)
L=[
('Vừa mở game, save ổn',dict(P,kind='save',sort='ready',text='Save đã đồng bộ',more='12/57 thành tựu')),
('Vừa mở game, chưa biết save',dict(P,kind='save',sort='watch',text='Đang nhận diện save',more='12/57 thành tựu')),
('Tìm ra save khi đang chơi',dict(P,kind='save',sort='ready',text='Đã nhận diện save')),
('Không tìm ra save',dict(P,kind='warn',sort='warn',text='Chưa nhận diện được save',more='Vào mục Save để chọn')),
('Thoát game, đang gửi save',dict(W,kind='save',sort='sync',text='Đang sao lưu tiến trình',more='Chờ xong rồi hãy tắt máy')),
('Gửi save xong',dict(W,kind='save',sort='upload',text='Đã sao lưu tiến trình',more='Đã có trên Google Drive')),
('Lấy save mới về',dict(W,kind='save',sort='restore',text='Đã khôi phục tiến trình',more='Google Drive')),
('Hai máy khác save',dict(H,kind='warn',sort='conflict',text='Save có hai phiên bản',more='Chọn bản muốn giữ')),
('Mất mạng khi sao lưu',dict(H,kind='warn',sort='warn',text='Chưa có mạng để sao lưu',more='Tự thử lại sau')),
('Mở cúp thường',dict(kind='trophy',title='Nhát kiếm đầu tiên',text='+15 XP',more='Phantom Blade Zero',cup='bronze',steam=4115450)),
('Mở cúp hiếm',dict(kind='trophy',title='Không một vết xước',text='+90 XP',more='Phantom Blade Zero',cup='gold',rare=True,steam=4115450)),
('Lên cấp',dict(kind='trophy',sort='level',level=9,title='Thợ săn · Level 9',text='Đã đạt cấp độ mới')),
('Cài đồ họa xong',dict(P,kind='done',sort='tool',text='XeMFG ×3 + FSR 4.1',more='Đã cài. Trong game bấm Insert')),
('Cài đồ họa lỗi',dict(P,kind='warn',sort='tool',text='Chưa cài được đồ họa',more='Game đang chạy. Đóng game rồi thử lại.')),
('Cài runtime xong',dict(P,kind='done',sort='tool',text='Đã cài 3 runtime',more='Có thể khởi chạy game')),
('Tải game xong',dict(H,kind='done',sort='download',text='Đã tải xong',more='Mở Tải xuống để cài đặt')),
('Thêm game vào Steam',dict(H,kind='done',sort='added',text='Đã thêm vào Steam')),
('Tin nhắn chung',dict(kind='done',title='Khám phá',text='Đã cập nhật danh sách')),
]
if __name__=='__main__':
  with sync_playwright() as pw:
    b=pw.chromium.launch(executable_path='/usr/bin/google-chrome',args=['--no-sandbox'])
    def new(w,h,bg='#20242c'):
        pg=b.new_page(viewport=dict(width=w,height=h),device_scale_factor=2); pg.on('pageerror',lambda e:print('ERR',str(e)[:300]))
        pg.route('**/*',lambda r: r.fulfill(body=art(r.request.url,'600x900' in r.request.url)) if r.request.resource_type=='image' else r.fulfill(body='<html></html>',content_type='text/html'))
        pg.goto('http://local.test/'); pg.set_content(f'<body style="margin:0;background:{bg}"><div id=r></div>'); pg.evaluate('()=>{window.MOCK={game_runtimes:{good:3}}}'); pg.add_script_tag(path='pop.js'); return pg
    pg=new(980,700); pg.evaluate('l=>sheet(l)',L); pg.wait_for_timeout(900); pg.locator('#r > div').screenshot(path='popups143.png')
    # in Steam's own small window, whatever its size and whatever Steam does to its bar
    pg=new(400,900,'#333')
    for w,h in ((340,80),(320,60),(300,44),(300,40),(500,120),(160,40)):
        print((w,h),pg.evaluate('([p,w,h])=>steam(p,w,h)',[L[1][1],w,h]))
    pg.wait_for_timeout(300); pg.screenshot(path='popsteam.png')
    b.close()
