import assert from 'node:assert/strict';
import {verifiedList,sourceName,strictMarks} from '../src/evidence.ts';
import {blockedFile} from '../src/detect.ts';
const list=["a","b","c"].map(name=>({name,percent:4,unlock:{how:"detected"}}));
const game={complete:true,total:3,trophies:list};
assert.equal(strictMarks(game).length,2);
assert.ok(strictMarks(game).every(c=>c.have===3 && c.need===3));
assert.deepEqual(strictMarks({...game,complete:false}),[]);
assert.deepEqual(strictMarks({...game,total:4}),[]);
const dirty=verifiedList({...game,trophies:[...list,{own:true,unlock:{how:"detected"}},{hub:true,unlock:{how:"detected"}}]});
assert.equal(dirty.unlocked,3);
assert.equal(dirty.total,3);
for (const patch of [{way:"hours"},{way:"hand"},{trust:"manual"},{unlock:null}]){
 const one=strictMarks({...game,trophies:[...list.slice(0,2),{...list[2],...patch}]});
 assert.equal(one[0].have,2);
}
assert.equal(sourceName({unlock:{proof:"save:slot.sav"}}),"slot.sav");
assert.equal(sourceName({unlock:{proof:"/private/slot.sav"}}),"");
for(const name of ['UnityCrashHandler64.exe','UE4PrereqSetup_x64.exe','vc_redist.x64.exe','crashpad_handler.exe','Play God of War III.exe']){
 assert.ok(blockedFile("C:\\Program Files\\games\\"+name,"Dispatch"),name);
}
assert.equal(blockedFile("/install/Dispatch/Dispatch.exe","Dispatch"),"");
console.log("1.1.0 evidence, totals, challenge and EXE checks passed");
