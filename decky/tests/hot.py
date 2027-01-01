import asyncio,sys,types,tempfile,json,os
from pathlib import Path
sys.path.insert(0,'.')
sys.modules['decky']=types.SimpleNamespace()
from main import Plugin
async def verify():
    with tempfile.TemporaryDirectory() as folder:
        root=Path("../../../../runner38").resolve()
        proc=await asyncio.create_subprocess_exec(str(root/'gamehub-store'),env={'HOME':folder,'PATH':'/usr/bin:/bin','HYDRA_LOG_QUIET':'1','LD_LIBRARY_PATH':str(root)},cwd=folder,stdin=-1,stdout=-1,stderr=-1)
        app=Plugin()
        async def send(op,details):
            if op=='home':return {'error':'offline'}
            proc.stdin.write((json.dumps(dict(id=2,do=op,with_=details)).replace('"with_"','"with"')+'\n').encode())
            while line:=await proc.stdout.readline():
                data=json.loads(line)
                if data.get('id')==2:
                    assert 'answer' in data
                    print('known',len(data['answer']))
                    return data['answer']
        app._store_request=send
        try:
            result=await app.store('home',{'list':'hot'})
            assert isinstance(result,list) and result and all(r['catalogue']=='steam-vn' for r in result)
            print(len(result),result[0]['title'], list(result[0].keys()))
        finally:
            proc.stdin.close()
            await proc.wait()
asyncio.run(verify())
