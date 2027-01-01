const ts=require('typescript'),fs=require('fs'),assert=require('node:assert/strict');
const mods={}, modals=[], calls=[], entries=[], effects=[];
const h=(type,props,...children)=>({type,props:props||{},children});
global.window={SP_REACT:{createElement:h},SteamClient:{Apps:new Proxy({}, {get:(_,prop)=>(...args)=>{calls.push(prop);return prop==='AddShortcut'?21:undefined}})}};
global.localStorage={getItem:()=>null,setItem(){}};
let pos=0,values=[];
mods.react={useState(v){const i=pos++;if(!(i in values))values[i]=v;return [values[i],x=>values[i]=x]},useRef:v=>({current:v}),useEffect:f=>{if(!values[pos++]){values[pos-1]=true;effects.push(f)}}};
mods['@decky/ui']={showModal:m=>modals.push(m),staticClasses:{},Focusable:'focus',DialogButton:'button'};
mods['react-icons/lu']={};
mods['@decky/api']={callable:n=>async (op,params)=>{
 if(n==='art')return {};
 if(n==='search_steam')return [{id:99,name:"Vesper"}];
 calls.push(op);
 if(op==='places')return {roots:[{path:'/games'}]};
 if(op==='list'){entries.push(params.path);return {entries:[],up:params.path.slice(0,params.path.lastIndexOf('/'))}};
 if(op==='programs')return {programs:[{path:'/games/Vesper/Vesper.exe',role:'game'},{path:'/games/Vesper/setup.exe',role:'setup'}]};
 if(op==='plan'||op==='installed')return {program:'/games/Vesper/Vesper.exe'};
 return {};
}};
mods['./busy']={GoButton:'button',Doing:'doing'};mods['./kit']={shortcutOf:()=>undefined};mods['./steamtime']={shortcuts:()=>[]};
mods['./data']={state:{},notify(){},loadTrophies(){},loadDownloads(){},loadSaves(){}};
mods['./live']={catchLive(){}};mods['./trophies']={learnTrophies:async()=>{}};mods['./shared']={size:String,explain:x=>x,say(){}};
function load(name){
 if(mods[name])return mods[name];
 const path=['.tsx','.ts'].map(end=>'src/'+name.slice(2)+end).find(one=>fs.existsSync(one));
 const code=ts.transpileModule(fs.readFileSync(path,'utf8'),{compilerOptions:{module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2020,jsx:ts.JsxEmit.React,jsxFactory:'window.SP_REACT.createElement',jsxFragmentFactory:'window.SP_REACT.Fragment'}}).outputText;
 const out=mods[name]={};new Function("exports","require",code)(out,load);return out;
}
const install=load('./install'),game=load('./game'),browser=load('./browse');
const render=async (m,reset=false)=>{if(reset)values=[];pos=0;const node=m.type(m.props);effects.splice(0).forEach(f=>f());await new Promise(r=>setImmediate(r));return node};
const find=(node,type)=>Array.isArray(node)?node.flatMap(n=>find(n,type)): !node?.children?[]:[...(node.type===type?[node]:[]),...find(node.children,type)];
(async()=>{
 const g={title:'Vesper',shop:'steam',objectId:'99'};
 await install.install(g);await install.finish(g);
 assert.deepEqual(modals.map(m=>m.type.name),['Sheet','Sheet']);
 assert(!calls.includes('AddShortcut'));
 game.toSteam({program:'/games/Vesper/Vesper.exe'});
 await render(modals.pop(),true);const sheet=modals.pop();assert.equal(sheet.props.game.objectId,'99');
 const ui=await render(sheet,true);const save=find(ui,'button').find(x=>x.children.includes('Thêm vào Steam'));
 await Promise.all([save.props.onClick(),save.props.onClick()]);
 assert.equal(calls.filter(x=>x==='AddShortcut').length,1);
 assert.equal(calls.filter(x=>x==='choose').length,1);
 assert(!calls.includes('clean'));
 browser.pickFile('file','/games/Vesper',()=>{});const m=modals.pop();let closed=0;m.props.closeModal=()=>closed++;
 await render(m,true);let tree=await render(m);
 await find(tree,'button').find(x=>x.children.includes('Quét .exe')).props.onClick();
 tree=await render(m);assert(JSON.stringify(tree).includes('Vesper.exe'));assert(!JSON.stringify(tree).includes('setup.exe'));
 for(let i=0;i<4;i++){
 const evt={stopPropagation(){},preventDefault(){},detail:{}};
 find(tree,'focus')[0].props.onCancelButton(evt);tree=await render(m);
 assert.equal(closed,i===3?1:0);
 }
 assert.deepEqual(entries,['/games/Vesper','/games']);
 console.log('Simulated Decky flow passed',calls);
})().catch(e=>{console.error(e);process.exitCode=1});
