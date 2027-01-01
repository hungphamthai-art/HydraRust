import sys,types,urllib.request
sys.modules["decky"]=types.SimpleNamespace()
sys.path.insert(0,'.')
from main import Plugin
a=Plugin._epic_list("c4763f236d08423eb47b4c3008779c84")
print(len(a))
assert len(a)>0
for key in ['32','38']:
 r=next(t for t in a if t['name']==key)
 assert r['icon'].startswith('https://')
 with urllib.request.urlopen(r['icon'],context=Plugin._certificates(),timeout=16) as img:
  print(key,r['title'],img.headers.get_content_type(),len(img.read(500000)))
for title in ['Dispatch','Ninja Gaiden 4','Spider-Man']:
 print(Plugin._ask_store(title)[:2])
