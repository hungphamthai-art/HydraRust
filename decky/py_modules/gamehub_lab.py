"""Local, read-only. Only immediate children of the user's fixed inboxes."""
import csv
import hashlib
import json
import math
import os
import re
import stat
from pathlib import Path

def bench(stream):
    values = []
    temps = []
    for n, row in enumerate(csv.reader(stream)):
        if n > 300000:
            break
        cols = [x.strip().lower() for x in row]
        key = next((k for k in ('frametime_ms', 'frametime', 'fps') if k in cols), None)
        if key:
            temp = cols.index('gpu_temp') if 'gpu_temp' in cols else None
            index = cols.index(key)
            key_type = key
            continue
        if 'index' not in locals():
            continue
        try:
            x = float(row[index])
            if not 0.01 <= x <= 10000:
                continue
            values.append(1000/x if key_type == 'fps' else x)
            if temp is not None and 0 < float(row[temp]) < 150:
                temps.append(float(row[temp]))
        except (IndexError,ValueError):
            continue
    if len(values) < 30:
        return {'error':'Cần ít nhất 30 mẫu FPS hoặc frametime (ms)'}
    values.sort()
    worst = values[-math.ceil(len(values)/100):]
    rate = lambda a: round(1000*len(a)/sum(a),1)
    return dict(p99=round(values[math.ceil(.99*len(values))-1],2),stutters=sum(t>50 for t in values),avg=rate(values), low=rate(worst), peak=max(temps,default=None), samples=len(values))

def inspect(home, mode):
    base = Path(home).resolve()
    folder = base / ('GameHub-Bench' if mode=='bench' else 'Downloads')
    if not folder.is_dir() or folder.resolve()!=folder:
        return []
    def valid(p):
        s=p.lstat()
        return stat.S_ISREG(s.st_mode) and s.st_uid==base.stat().st_uid
    def read(p):
        return os.fdopen(os.open(p,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK),'rb')
    out=[]
    for p in sorted(folder.glob('*.csv' if mode=='bench' else '*.sha256'),key=lambda f:f.lstat().st_mtime,reverse=True)[:(12 if mode=='bench' else 1)]:
        item={'name':p.name}
        try:
            if not valid(p):continue
            if mode=='bench':
                import io
                if p.stat().st_size>32<<20:raise ValueError()
                with read(p) as file:
                    item.update(bench(io.TextIOWrapper(file,encoding='utf-8-sig',errors='replace')))
            else:
                with read(p) as file: expected=file.read(1024).decode().split()[0].lower()
                target=p.with_suffix('')
                if not re.fullmatch('[a-f0-9]{64}',expected) or not valid(target):raise ValueError()
                h=hashlib.sha256()
                with read(target) as file:
                    before=os.fstat(file.fileno())
                    for chunk in iter(lambda:file.read(2**20),b''):h.update(chunk)
                    if before.st_mtime_ns!=os.fstat(file.fileno()).st_mtime_ns or not os.path.samestat(before,target.lstat()):raise ValueError()
                item.update(name=target.name,match=h.hexdigest()==expected)
        except (OSError,ValueError,IndexError,csv.Error):
            item.update(error='Kiểm tra lại tên, kích thước và định dạng file')
        out.append(item)
    return out

def performance(folder, title, app=""):
    """Only sessions of the requested game. Percentages are approximate."""
    rows=[]
    for path in sorted(Path(folder).glob('*.json'),reverse=True)[:200]:
        if len(rows)>=6:
            break
        try:
            if not stat.S_ISREG(path.lstat().st_mode) or path.stat().st_size>1<<20:
                continue
            with path.open(encoding="utf8") as f:
                session=json.load(f)
            if not session.get("over"):
                continue
            if app and session.get("app"):
                if str(session["app"])!=str(app):
                    continue
            elif session.get("title")!=title:
                continue
            points=session["points"]
            row={"legacy":not session.get("app"),"at":session["startedMs"],"minutes":round((session["endedMs"]-session["startedMs"])/60000,1),
                 "alerts":len(session.get("signs",[])),"samples":len(points)}
            for i,k in enumerate(("watts","gpuC","cpuC","gpu","cpu","battery"),1):
                values=[p[i] for p in points if len(p)>i and type(p[i]) in (int,float) and math.isfinite(p[i])]
                if values:
                    row[k]=round(sum(values)/len(values),1)
                    if k in ("gpuC","cpuC"):
                        row[k+"Max"]=round(max(values),1)
            battery=[(p[0],p[6]) for p in points if len(p)>6 and type(p[6]) in (float,int) and 0<=p[6]<=100]
            if len(battery)>2 and all(a[1]>=b[1] for a,b in zip(battery,battery[1:])):
                delta=battery[0][1]-battery[-1][1]
                elapsed=(battery[-1][0]-battery[0][0])/60000
                if delta>=3 and elapsed>=5:
                    row["minutesLeft"]=round(elapsed*battery[-1][1]/delta)
            rows.append(row)
        except (OSError,ValueError,KeyError,TypeError,IndexError,AttributeError):
            continue
    return rows

def advice(evidence,free):
    kinds={e["what"] for e in evidence if "what" in e}
    hints=[]
    if "gpu" in kinds:
        hints.append("Có dấu hiệu GPU bị đặt lại trong phiên. Thử tắt Frame Generation và overlay rồi mở lại.")
    if "memory" in kinds:
        hints.append("Hệ thống báo thiếu bộ nhớ. Đóng ứng dụng nền và thử giảm chất lượng texture.")
    if free<2*1024**3:
        hints.append("Phân vùng thư mục người dùng còn dưới 2 GB. Kiểm tra dung lượng trước khi tải hoặc cập nhật.")
    if kinds.intersection({"dump","report"}):
        hints.append("Có báo cáo lỗi trong khoảng thời gian chơi. Đối chiếu thời điểm lỗi trước khi áp dụng bản sửa.")
    return hints or ["Chưa đủ bằng chứng để xác định nguyên nhân. Kiểm tra runtime và đường dẫn game."]
