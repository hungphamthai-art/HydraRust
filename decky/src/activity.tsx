import { Focusable, Menu, MenuItem, showContextMenu } from "@decky/ui";
import { addEventListener,removeEventListener } from "@decky/api";
import { useEffect,useState } from "react";
import { getFinding } from "./shared";
import type {Finding} from "./shared";
import { useData,loadDownloads } from "./data";
import type {Page} from "./parts";
import {callable} from "./calls";

type Incident={app?:number;phase?:string;title?:string;error?:string;path?:string;signals?:number};
export const incident=callable<[number,string,string],Incident>("incident");
const percent=(v:number)=>Math.round(Math.max(0,Math.min(1,v))*100);
export function Activity({go}:{go:(p:Page)=>void}){
 const data=useData();
 const downloading=data.downloads.some(d=>["loading","queued","waiting","unpacking"].includes(d.step));
 useEffect(()=>{
   if(!downloading)return;
   let stopped=false,t:ReturnType<typeof setTimeout>;
   const poll=async()=>{await loadDownloads();if(!stopped)t=setTimeout(poll,4000)};
   t=setTimeout(poll,4000);
   return ()=>{stopped=true;clearTimeout(t)};
 },[downloading]);
 const [finding,set]=useState<Finding>();
 const [report,show]=useState<Incident>();
 const [focus,highlight]=useState(false);
 useEffect(()=>{
   let active=true,seq=0;
   const refresh=async()=>{
     const n=++seq;
     const [f,r]=await Promise.all([getFinding().catch(()=>undefined),incident(0,"","status").catch(()=>undefined)]);
     if(active&&seq===n){set(f);show(r);}
   };
   void refresh();
   const listener=addEventListener<[Finding]>("finding",f=>{seq++;set(f)});
   const watch=addEventListener<[Incident]>("incident_state",r=>show(r));
   const done=addEventListener<[Incident]>("incident_done",r=>show(r));
   return ()=>{active=false;removeEventListener("finding",listener);removeEventListener("incident_state",watch);removeEventListener("incident_done",done)};
 },[]);
 const items:{label:string;page:Page;warn:boolean;part?:number}[]=[];
 function push(label:string,page:Page,warn=false,part?:number){items.push({label,page,warn,part});}
 const f=finding;
 if(f?.game&&f.step!=="stopped"){
    const check=f.step==="nothing"||f.step==="found"&&!f.running;
    push(({preparing:"Chuẩn bị dò",waiting:"Chờ mở game",playing:"Đang dò save",found:f.running?"Chờ thoát game":"Xem kết quả dò",nothing:"Chưa thấy save"})[f.step]+" · "+f.title,{name:"saves"},check);
 }
 const conflicts=data.outcome.games?.filter(g=>["conflict","blocked","needs-confirmation"].includes(g.status)).length;
 if(conflicts)push(conflicts+" save cần kiểm tra",{name:"saves"},true);
 const warnings=data.notices.filter(n=>!n.read&&n.kind==="warn").length;
 if(warnings)push(warnings+" cảnh báo chưa đọc",{name:"notices"},true);
 const live=data.live;
 if(live&&live.phase!=="done")push(({uploading:"Đang gửi save",downloading:"Đang lấy save",checking:"Kiểm tra Drive",scanning:"Quét save"})[live.phase]+" · "+(live.title||"Thư viện"),{name:"saves"},false,live.total>0?live.done/live.total:undefined);
 else if(data.working)push("Đang đồng bộ",{name:"saves"});
 for(const d of data.downloads??[]){
   if(["loading","unpacking","queued","waiting","failed","error"].includes(d.step))
    push((d.step==="loading"?"Đang tải":d.step==="unpacking"?"Giải nén":["failed","error"].includes(d.step)?"Lỗi tải":"Chờ tải")+" · "+d.title,{name:"downloads"},["failed","error"].includes(d.step),d.step==="loading"?d.part??undefined:undefined);
 }
 if(report?.phase&&["armed","running","sending"].includes(report.phase))push(({armed:"Chờ ghi lỗi",running:"Ghi lỗi",sending:"Gửi báo cáo"} as Record<string,string>)[report.phase]+" · "+report.title,{name:"lab"});
 if(!items.length)return null;
 items.sort((a,b)=>Number(b.warn)-Number(a.warn));
 const first=items[0],color=first.warn?"#ffc979":"#8bd8ff";
 const label=(it:typeof first)=>(it.part!=null?percent(it.part)+"% · ":"")+it.label;
 const open=()=>showContextMenu(<Menu label="Tác vụ và cảnh báo">{items.map((it,i)=><MenuItem key={i} onSelected={()=>go(it.page)}>{label(it)}</MenuItem>)}</Menu>);
 return <Focusable className="gh" onGamepadFocus={()=>highlight(true)} onGamepadBlur={()=>highlight(false)} onActivate={open} onClick={open} onOKActionDescription="Xem tác vụ" style={{position:"sticky",top:0,zIndex:3,flex:"none",padding:"7px 10px",borderRadius:9,background:focus?"#34516c":"#152534",boxShadow:focus?"inset 0 0 0 2px white":"none",color,display:"flex",alignItems:"center",gap:8,cursor:"pointer",fontSize:13}}>
 <b>{first.warn?"!":"●"} {items.length}</b><div style={{flex:1,minWidth:0,whiteSpace:"nowrap",textOverflow:"ellipsis",overflow:"hidden"}}>{label(first)}</div><b>›</b>
 {first.part!=null&&<div style={{position:"absolute",bottom:0,left:0,height:2,width:percent(first.part)+"%",background:color}}/>}
 </Focusable>;
}
