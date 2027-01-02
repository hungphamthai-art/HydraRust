import {LuArrowDownToLine, LuChevronRight, LuAlertCircle, LuActivity} from "react-icons/lu";
import {launchState,subscribeLaunch} from "./launchState";
import { Focusable, Menu, MenuItem, showContextMenu } from "@decky/ui";
import { addEventListener,removeEventListener } from "@decky/api";
import {remote,watchRemote} from "./remote";
import { useEffect,useState,useRef } from "react";
import { getFinding,size } from "./shared";
import type {Finding} from "./shared";
import { useData,loadDownloads } from "./data";
import type {Page} from "./parts";
import {callable} from "./calls";

type Incident={advice?:string[];app?:number;phase?:string;title?:string;error?:string;path?:string;signals?:number};
export const incident=callable<[number,string,string],Incident>("incident");
const percent=(v:number)=>Math.round(Math.max(0,Math.min(1,v))*100);
export function Activity({go,update,tab}:{tab:string;go:(p:Page)=>void;update?:number}){
 const data=useData();
 const [launch,prepare]=useState(launchState);
 useEffect(()=>subscribeLaunch(()=>prepare(launchState())),[]);
 const [slot,rotate]=useState(0);
 const [,refreshRemote]=useState(0);
 useEffect(()=>watchRemote(()=>refreshRemote(n=>n+1)),[]);
 const progress=useRef(new Map<string,{value:string;at:number}>());
 const task=(d:typeof data.downloads[number])=>d.task||d.shop+":"+d.objectId;
 const [stalls,mark]=useState<string[]>([]);
 const snapshot=JSON.stringify(data.downloads.map(d=>[task(d),d.step,d.part,d.bytes,!!d.speed]));
 useEffect(()=>{
   const active=data.downloads.filter(d=>d.step==="loading");
   const old=progress.current, next=new Map<string,{value:string;at:number}>();
   for(const d of active){
      const id=task(d),value=JSON.stringify([d.part,d.bytes]),before=old.get(id);
      next.set(id,!d.speed&&before?.value===value?before:{value,at:Date.now()});
   }
   progress.current=next;
   const check=()=>mark(active.filter(d=>!d.speed&&Date.now()-next.get(task(d))!.at>=120000).map(task));
   check();
   if(active.some(d=>!d.speed)){
      const t=setInterval(check,10000);
      return ()=>clearInterval(t);
   }
   return undefined;
 },[snapshot]);
 const downloading=data.downloads.some(d=>["loading","queued","waiting","unpacking","unpack-queued"].includes(d.step));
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
 const items:{label:string;page:Page;warn:boolean;part?:number; transfer?:{title:string; speed:string; eta:string}}[]=[];
 function push(label:string,page:Page,warn=false,part?:number){items.push({label,page,warn,part});}
 const f=finding;
 if(f?.game&&f.step!=="stopped"){
    const check=f.step==="nothing"||f.step==="found"&&!f.running;
    push(({preparing:"Chuẩn bị dò",waiting:"Chờ mở game",playing:"Đang dò save",found:f.running?"Chờ thoát game":"Xem kết quả dò",nothing:"Chưa thấy save"})[f.step]+" · "+f.title,{name:"saves"},check);
 }
 const conflicts=data.outcome.games?.filter(g=>["conflict","blocked","needs-confirmation","local-missing"].includes(g.status)).length;
 if(conflicts)push(conflicts+" save cần kiểm tra",{name:"saves"},true);
 const warnings=data.notices.filter(n=>!n.read&&n.kind==="warn").length;
 if(warnings)push(warnings+" cảnh báo chưa đọc",{name:"notices"},true);
 const live=data.live;
 if(live&&live.phase!=="done")push(({uploading:"Đang gửi save",downloading:"Đang lấy save",checking:"Kiểm tra Drive",scanning:"Quét save"})[live.phase]+" · "+(live.title||"Thư viện"),{name:"saves"},false,live.total>0?live.done/live.total:undefined);
 else if(data.working)push("Đang đồng bộ",{name:"saves"});
 if(launch)push("Kiểm tra save · "+launch.title,{name:"saves"});
 if(update!=null)push("Tải bản cập nhật",{name:"settings"},false,update);
 for(const d of data.downloads??[]){
   const trouble=d.error||["failed","error"].includes(d.step);
   const stalled=d.step==="loading"&&stalls.includes(task(d))&&!d.speed;
   const label=trouble?"Lỗi tải":stalled?"2 phút chưa tiến triển":({loading:"Đang tải",queued:"Chờ tải",waiting:"Chờ nguồn","unpack-queued":"Chờ giải nén",unpacking:"Giải nén"} as Record<string,string>)[d.step];
   const speed=d.step==="loading"&&d.speed?" · "+size(d.speed)+"/s":"";
   const eta=d.step==="loading"&&d.leftMs?" · ~"+Math.ceil(d.leftMs/60000)+" phút":"";
   if(label)push(label+speed+eta+" · "+d.title,{name:"downloads"},!!trouble||stalled,d.step==="loading"?d.part??undefined:undefined);
   if(d.step==="loading"&&!trouble&&!stalled)items[items.length-1].transfer={
     title:d.title,speed:d.speed?size(d.speed).replace(/\.0(?= )/,"")+"/s":"Đang nối",
     eta:d.leftMs?Math.ceil(d.leftMs/60000)+" phút":""
   };
 }
 if(report?.phase&&["armed","running","sending"].includes(report.phase))push(({armed:"Chờ ghi lỗi",running:"Ghi lỗi",sending:"Gửi báo cáo"} as Record<string,string>)[report.phase]+" · "+report.title,{name:"lab"});
 if(remote.job)push("Kết nối PC · "+remote.job.name,{name:"remote"});
 
 const count=items.length;
 useEffect(()=>{
   if(focus)return;rotate(0);if(count<2)return;
   const timer=setInterval(()=>rotate(n=>(n+1)%count),4500);
   return ()=>clearInterval(timer);
 },[count,focus,tab]);
 if(!items.length)return null;
 items.sort((a,b)=>Number(b.warn)-Number(a.warn));
 const first=items[slot%items.length],color=first.warn?"#ffc979":"var(--gh-accent)", transfer=first.transfer;
 const label=(it:typeof first)=>(it.part!=null?percent(it.part)+"% · ":"")+it.label;
 const open=()=>showContextMenu(<Menu label="Tác vụ và cảnh báo">{launch&&<MenuItem onSelected={launch.cancel}>Hủy mở game · tiếp tục kiểm tra save</MenuItem>}{items.map((it,i)=><MenuItem key={i} onSelected={()=>go(it.page)}>{label(it)}</MenuItem>)}</Menu>);
 return <Focusable className="gh-livebar" onGamepadFocus={()=>highlight(true)} onGamepadBlur={()=>highlight(false)} onActivate={open} onClick={open} onOKActionDescription="Xem tác vụ" style={{color,boxShadow:focus?"inset 0 0 0 2px white":undefined}}>
   {first.warn?<LuAlertCircle/>:transfer?<LuArrowDownToLine/>:<LuActivity/>}
   <span className="gh-live-name">{transfer?.title??first.label}</span>
   {first.part!=null&&<strong>{percent(first.part)}%</strong>}
   {transfer&&<><span>{transfer.speed}</span>{transfer.eta&&<span className="gh-eta">{transfer.eta}</span>}</>}
   {count>1?<b className="gh-count">{count}</b>:<LuChevronRight/>}
   {first.part!=null&&<div className="gh-rail"><div style={{width:percent(first.part)+"%",background:color}}/></div>}
 </Focusable>;
}
