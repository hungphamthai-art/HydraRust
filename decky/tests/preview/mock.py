import json,sys
now=__import__('time').time()*1000
def g(t,id,st,sys='windows',conf='high',h=2): return dict(game=t,steamId=id,title=t,system=sys,status=st,confidence=conf,places=['/home/bazzite/.local/share/Steam/steamapps/compatdata/%s/pfx'%id],localFiles=3,localSize=8e6,localModifiedMs=now-h*36e5,versions=[dict(id='1',device='PC',createdMs=now-9e7,files=3,size=9e6,newest=True)],message=None)
gs=[g('Black Myth: Wukong',2358720,'local-newer',h=1),g('ELDEN RING',1245620,'synced',h=30),g('Stardew Valley',413150,'conflict','linux'),g('Hades',1145360,'synced',h=400),g('Hollow Knight',367520,'needs-confirmation',conf='medium'),g('Terraria',105600,'needs-confirmation',conf='medium'),g('Game tự thêm',None,'not-installed')]
o=dict(games=gs,lastSyncMs=now-6e5)
info=dict(connected=True,auto=True); up=dict(current='1.0.6',version='1.0.6',newer=False)
ok=dict(games=[x for x in gs if x['status'] in('synced','local-newer')] ,lastSyncMs=now-1e5)
C='/home/user/.local/share/Steam/steamapps/compatdata/%s/pfx/drive_c/users/steamuser/Saved Games/God of War'
gow=g('God of War',1593500,'synced'); gow['places']=[C%2835922808]; gow['copies']=[dict(prefix=(C%i).split('/drive_c')[0],files=n,size=z,modifiedMs=now-h*36e5,used=u) for i,n,z,h,u in((2835922808,4,9.1e6,3,True),(1593500,6,2.2e7,700,False),(3621667074,1,8e5,1500,False))]
mis=[dict(game='m1',title='Stellar Blade',steamId=None,inRegistry=False,suggested=[C.replace('Saved Games/God of War','AppData/Local/xk12_q')%3000000001]),dict(game='m2',title='Wukong 2025',steamId=None,inRegistry=False,suggested=[])]
o['games']=[gow]+gs[:4]; o['withoutSaves']=mis; o['unknown']=[dict(path=C.replace('Saved Games/God of War','AppData/Roaming/Zorp/Saves')%77,name='Zorp',files=3,size=2e6,modifiedMs=now-9e8,maybe='Spider-Man 2')]
find=dict(step='found',game='m2',title='Wukong 2025',running=True,places=[dict(path=C.replace('Saved Games/God of War','AppData/Local/b1/Saved/SaveGames')%3000000002,files=['slot_1.sav','slot_2.sav'],likely=True,sure=True)])
junk=[dict(path='/a',kind='prefix',id='3621667074',title='God of War',size=4.2e9,modifiedMs=now-5e9,programs=[],recent=False),dict(path='/b',kind='prefix',id='2999999999',title='',size=6.1e10,modifiedMs=now-9e9,programs=['Black Myth Wukong'],recent=False),dict(path='/c',kind='shaders',id='1593500',title='God of War',size=9e8,modifiedMs=now-5e9,programs=[],recent=False)]
base=dict(info=info,check_update=up,live=dict(running=False),status=o,list_junk=dict(junk=junk))
S=[dict(base,finding=find),dict(base,_click='God of War'),dict(base,_click='Wukong 2025'),dict(base,_click='Xem có thể dọn gì')]
D=3.6e6
def e(i,k,t,s,h,p,dev,sy,**x): return dict(id=str(i),kind=k,title=t,steam=s,startedMs=now-h*D,endedMs=now-h*D+p*6e4,playedMs=p*6e4,end='closed',device=dev,system=sy,**x)
en=[e(1,'played','God of War',1593500,1.2,72,'bazzite','linux'),e(2,'restored','God of War',1593500,1.25,0,'bazzite','linux',size=9e6),e(3,'uploaded','God of War',1593500,3,0,'PC-NHA','windows',size=9e6),e(4,'played','God of War',1593500,4,58,'PC-NHA','windows'),e(5,'conflict','Hades',1145360,27,0,'bazzite','linux'),e(6,'played','Hades',1145360,29,95,'bazzite','linux')]
en[0]['end']='running'
gm=lambda t,s,tot,l,r=False: dict(title=t,steam=s,shortcuts=[],totalMs=tot*6e4,todayMs=130*6e4,weekMs=400*6e4,monthMs=0,sessions=3,firstMs=now,lastMs=now-l*D,running=r,devices=[])
import random; random.seed(2)
su=dict(totalMs=7595*6e4,todayMs=130*6e4,weekMs=555*6e4,monthMs=0,sessions=9,averageMs=1,days=[dict(name=str(i),playedMs=random.choice([0,40,90,130,200])*6e4) for i in range(14)],devices=[],games=[gm('God of War',1593500,7000,0,True),gm('Hades',1145360,500,28),gm('Stellar Blade',None,95,90)])
base['live']=dict(running=False,live=dict(phase='done',outcome=o)); base['timeline']=dict(summary=su,entries=en); base['play_settings']=dict(play=True,saves=True)
base['now_playing']=dict(step='ready',title="Assassin's Creed Shadows",steam=None,shortcut=1,modifiedMs=now-9e5,files=4,synced=True,place='')
tr=lambda n,t,d,u=None,p=None,h=False: dict(name=n,title=t,description=d,icon='',hidden=h,percent=p,points=None,unlock=u,device='bazzite' if u else '',own=False)
base['trophies']=dict(games=[dict(key='a',title='God of War',steam=1593500,unlocked=2,points=0,complete=True,trophies=[tr('a','Hành trình bắt đầu','Bảo vệ ngôi nhà',dict(atMs=now-9e9,how='detected',proof='achievements.json')),tr('b','Kẻ hủy diệt','Hạ một con troll',dict(atMs=0,how='detected',proof='stats.bin'),4),tr('c','Vô địch','Hoàn thành mọi thử thách'),tr('d','x','y',None,None,True)]),dict(key='b',title='Hades',steam=1145360,unlocked=7,points=0,complete=False,trophies=[])])

import random
base['info']=dict(connected=True,auto=True,device='bazzite')
base['cover']='';base['patches']=dict(offered=[dict(id='1',title='Black Myth: Wukong',steam=2358720,device='PC-NHA',createdMs=now-4e6,size=3.7e9,files=42,matches=[dict(title='Black Myth: Wukong',dir='/home/bazzite/Games/Black Myth Wukong',here=60,equal=60,of=60,sure=True)])],installed=[dict(title='God of War',dir='/home/bazzite/Games/GoW',on=True,kept=True,busy=False,size=4.1e8,files=9,installedMs=now-9e7)],moving=None);base['steam_numbers']={} ; base['notices']=[dict(id=1,at=now-3e5,kind='save',title='Đã tải save lên Drive',text='God of War',read=False,game='God of War'),dict(id=2,at=now-9e6,kind='trophy',title='Mở khóa: Kẻ hủy diệt',text='God of War',read=False,game='God of War'),dict(id=3,at=now-9e7,kind='warn',title='Save xung đột, cần bạn chọn',text='Stardew Valley',read=True)]
su['devices']=[dict(name='bazzite',playedMs=4000*6e4),dict(name='PC-NHA',playedMs=3595*6e4)]; su['averageMs']=42*6e4; su['monthMs']=2100*6e4
for x in su['games']: x['devices']=su['devices']
if 'RDX' in sys.argv: base['now_playing']=dict(step='found',title='Red Dead X',steam=None,shortcut=9,modifiedMs=now,files=2,synced=False,place='/x/pfx/drive_c/users/steamuser/Documents/Rockstar Games/RDX/Profiles'); base['store']=dict(path='/a/b',version='1.0.12',newer='',busy=False,games=[dict(shop='steam',objectId='1',title='Celeste')]); base['learn_trophies']=dict(count=0)



import io
from PIL import Image,ImageDraw
def pic(seed,sz=(200,300)):
    im=Image.new('RGB',sz); d=ImageDraw.Draw(im); random.seed(seed); c=[random.randint(30,170) for _ in range(6)]
    for y in range(sz[1]): d.line([(0,y),(sz[0],y)],fill=tuple(int(c[k]+(c[k+3]-c[k])*y/sz[1]) for k in range(3)))
    b=io.BytesIO(); im.save(b,'PNG'); return b.getvalue()

import colorsys,re

import math
def scene(url,sz):
    k=re.sub(r'\D','',url.split('/apps/')[-1][:12]) if '/apps/' in url else url; random.seed('v3'+k); W,H=sz; im=Image.new('RGB',sz); d=ImageDraw.Draw(im); h=random.random()
    c=lambda h,s,v: tuple(int(255*x) for x in colorsys.hsv_to_rgb(h%1,s,v))
    top,mid=c(h,.75,.28),c(h+.08,.6,.85)
    for y in range(H):
        t=min(1,y/(H*.7)); d.line([(0,y),(W,y)],fill=tuple(int(top[q]+(mid[q]-top[q])*t) for q in range(3)))
    r=int(min(W,H)*.17); x,y=int(W*random.uniform(.25,.75)),int(H*random.uniform(.25,.42)); d.ellipse([x-r,y-r,x+r,y+r],fill=c(h+.12,.25,1))
    for l in range(4):
        base=H*(.52+l*.12); p=[(0,H)]; a=random.random()*9
        for q in range(0,W+9,9): p.append((q,base+math.sin(q/W*(5+l*3)+a)*H*.06+math.sin(q/W*(17+l*7)+a)*H*.025))
        p.append((W,H)); d.polygon(p,fill=c(h+.03*l,.7,.42-.1*l))
    q=int(W*random.uniform(.35,.65)); b=int(H*.9); z=int(H*.2)
    d.polygon([(q-z*.22,b),(q-z*.12,b-z*.75),(q+z*.12,b-z*.75),(q+z*.3,b)],fill=(8,8,12)); d.ellipse([q-z*.1,b-z*.98,q+z*.1,b-z*.76],fill=(8,8,12)); d.line([(q+z*.1,b-z*.6),(q+z*.5,b-z*1.05)],fill=(8,8,12),width=max(2,z//22))
    o=io.BytesIO(); im.save(o,'PNG'); return o.getvalue()
def icon(seed):
    random.seed(seed); im=Image.new('RGB',(128,128)); d=ImageDraw.Draw(im); h=random.random()
    a=[int(255*c) for c in colorsys.hsv_to_rgb(h,.7,.75)]; b2=[int(255*c) for c in colorsys.hsv_to_rgb((h+.12)%1,.8,.2)]
    for y in range(128): d.line([(0,y),(128,y)],fill=tuple(int(a[k]+(b2[k]-a[k])*y/128) for k in range(3)))
    k=random.randint(0,3); c=(255,240,210)
    if k==0: d.polygon([(64,18),(78,54),(110,58),(84,80),(94,112),(64,92),(34,112),(44,80),(18,58),(50,54)],fill=c)
    elif k==1: d.polygon([(64,14),(104,40),(96,92),(64,114),(32,92),(24,40)],outline=c,width=8); d.ellipse([48,46,80,78],fill=c)
    elif k==2: d.rectangle([58,16,70,86],fill=c); d.rectangle([38,80,90,90],fill=c); d.rectangle([58,90,70,112],fill=c)
    else: d.ellipse([28,28,100,100],outline=c,width=9); d.line([(64,40),(64,66),(84,76)],fill=c,width=8)
    b=io.BytesIO(); im.save(b,'PNG'); return b.getvalue()
def T(n,t,d,p,u=None,**x): return dict(name=n,title=t,description=d,icon='https://icon/%s.png'%n,hidden=False,percent=p,points=None,unlock=dict(atMs=now-u*864e5,how='detected',proof='x') if u is not None else None,device='',own=False,**x)
GW=[T('g0','Cha và con','Đạt mọi thành tựu',11.9),T('g1','Hành trình bắt đầu','Bảo vệ ngôi nhà khỏi kẻ lạ mặt',88.5,40),T('g2','Trọng tài của cái chết','Thực hiện mọi đòn kết liễu',21.3,12),T('g3','Bạn của các linh hồn','Giúp đỡ một linh hồn ở Hồ Chín Cõi',64.2,9),T('g4','Nữ hoàng Valkyrie','Đánh bại Sigrun',8.7,3),T('g5','Người lùn hài lòng','Nâng cấp một bộ giáp lên tối đa',31.0,2),T('g6','Quạ của Odin','Hạ toàn bộ quạ ở chín cõi',13.8,None,have=31,need=51),T('g7','Kẻ sưu tầm','Tìm mọi hiện vật ở Midgard',18.2,None,have=12,need=45),T('g8','Lửa và khói','Đạt điểm tối đa ở Muspelheim',17.5),dict(T('g9','x','y',40),hidden=True)]
def pack(k,t,s,n,u,tot):
    L=[T(f'{k}{i}',f'Thành tựu {i+1}','Hoàn thành thử thách trong game',round(90/(i+1),1),(i+1)*random.randint(2,9) if i<u else None) for i in range(tot)]
    return dict(key=k,title=t,steam=s,unlocked=u,total=tot,points=0,complete=True,source='Steam',ways=[],trophies=L)
base['trophies']=dict(epic={},games=[dict(key='gow',title='God of War',steam=1593500,unlocked=5,total=10,points=0,complete=True,source='',ways=[],trophies=GW),pack('h','Hades',1145360,12,9,12),pack('e','ELDEN RING',1245620,42,4,42),pack('s','Stardew Valley',413150,8,8,8)])
def M(n,t,d,h,ne,at): return dict(name='hub-'+n,title=t,description=d,have=h,need=ne,atMs=now-at*864e5 if at else None)
base['trophies']['milestones']={'God of War':[M('hour-10','Nhập cuộc','Chơi 10 giờ',10,10,30),M('day-7','Theo đuổi','Trở lại trong 7 ngày khác nhau',7,7,20),M('hour-25','Am hiểu','Chơi 25 giờ',25,25,11),M('part-25','Đặt nền móng','Đạt 25% thành tựu của game',3,3,9),M('rare-1','Vượt số đông','Đạt một thành tựu dưới 10% người chơi có',1,1,3),M('row-7','Bền bỉ','Chơi 7 ngày liên tiếp',4,7,0),M('hour-50','Thành thạo','Chơi 50 giờ',31,50,0),M('part-50','Nửa chặng đường','Đạt 50% thành tựu',5,5,2),M('hour-100','Tinh thông','Chơi 100 giờ',31,100,0),M('rare-5','Tinh hoa','Đạt 5 thành tựu hiếm',1,5,0),M('part-100','Chinh phục','Đạt mọi thành tựu của game',5,10,0),M('all','Huyền thoại','Đạt mọi cột mốc',6,11,0)]}
base['achievement_support']=dict(games=[dict(title='God of War',steam=1593500,step='works')])
hot=[dict(shop='steam',objectId=str(i),title=t,sources=x) for i,t,x in((4115450,'Phantom Blade Zero',['Nguồn A']),(1903340,'Clair Obscur',['Nguồn B']),(3321460,'Crimson Desert',None),(3357650,'PRAGMATA',['Nguồn A']))]
base['_store']=dict(home=hot,downloads=[dict(shop='steam',objectId='4115450',title='Phantom Blade Zero',step='done',part=1,speed=None,leftMs=None,size=6e10,way='Torrent',error=None,speeds=None,peak=None,server=None,links=None,seeds=None,peers=None,note=None,folder='/home/x/PBZ')],state=dict(sources=[],realDebrid=True,folder='/home/x',free=3e11,places=[]),library=[])
base['search_steam']=[dict(id=4115450,name='Phantom Blade Zero'),dict(id=1,name='Phantom Doctrine')]
base['shortcut_numbers']=[]
base['steam_numbers']={}
