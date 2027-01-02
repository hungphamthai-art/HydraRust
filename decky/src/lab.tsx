import {pickPerformance} from "./performance";
import {showModal} from "@decky/ui";
import {GameList} from "./gamelist";
import { openIncident,openAllDiagnosis } from "./diagnose";
import { useState } from "react";
import { LuHeartPulse, LuActivity, LuShieldCheck, LuTrophy, LuAlertTriangle, LuHistory, LuMonitorUp } from "react-icons/lu";
import { explain } from "./shared";
import { callable } from "./calls";
import { games,state } from "./data";
import { judge } from "./verdict";
import { Head, List, Nav, Text, GREEN, AMBER } from "./kit";
import type { Go,Page } from "./parts";

type Row={name:string;avg?:number;p99?:number;stutters?:number;low?:number;peak?:number;samples?:number;match?:boolean;error?:string};
const repairFiles=callable<[],{restored?:string[];skipped?:string[];backup?:string;error?:string}>("restore_bundled");
const driveTest=callable<[],{verified?:boolean;cleaned?:boolean;error?:string}>("test_drive");
const inspect=callable<[mode:string],Row[]>("lab_read");
const showResult=(el:HTMLDivElement|null)=>el?.scrollIntoView({block:"nearest"});
export function Lab({go}:{go:Go}){
 const [note,set]=useState(""),[rows,show]=useState<Row[]>([]),[busy,lock]=useState(false);
 const [limit,more]=useState(15);
 const issues: {name:string;reason:string;page:Page}[]=[];
 const list=games();
 for(const g of list){
   const s=g.save, key=g.key, profile=state.graphics[String(g.shortcut||g.steams?.appid||0)];
   if(s && ["blocked","conflict","needs-confirmation","local-missing","cloud-newer"].includes(s.status))
    issues.push({name:g.title,reason:({blocked:"Đang bị chặn",conflict:"Xung đột save","needs-confirmation":"Chọn nguồn save","local-missing":"Thiếu bản trên máy","cloud-newer":"Drive có bản mới"} as Record<string,string>)[s.status],page:{name:"game",key}});
   if(profile && ["pending","moved","installed-unverified"].includes(profile.status) && state.settings.graphics!==false)
    issues.push({name:g.title,reason:profile.status==="pending"?"Cài đặt dang dở":profile.status==="moved"?"Đã đổi thư mục":"Chưa xác minh đồ họa",page:{name:"graphics-game",key}});
 }
 async function checkDrive(){
  if(busy)return;
  lock(true);show([]);set("Đang tải tệp thử lên Drive rồi đọc lại…");
  try {
   const r=await driveTest();
   set(r.error ? explain(r.error) : !r.verified ? "Chưa xác minh được. Kiểm tra phiên bản app." :
    r.cleaned ? "Drive đã tải lên, đọc lại đúng và xóa tệp thử. Save của bạn được giữ nguyên." :
    "Đọc lại đúng. Tệp thử vẫn còn trong GameHub/diagnostics.");
  } catch {set("Chưa nhận được kết quả từ Drive. Kiểm tra kết nối.");}
  finally {lock(false);}
 }
 async function run(mode:string){
  if(busy)return;
  lock(true);show([]);set("Đang đọc trên máy…");
  try{const data=await inspect(mode);show(data);set(mode==="bundle" && data.length ? data.filter(r=>r.match).length+"/"+data.length+" file đúng mã kiểm tra" : data.length?"":"Chưa có file phù hợp hoặc đang có tác vụ khác.");}
  catch{set("Không đọc được. Kiểm tra quyền truy cập thư mục.");}finally{lock(false);}
 }
 const simulate=()=>{
  if(busy)return;
  const base={received:0,readable:true,list:true,keeper:"RUNE",ground:{prefix:true,writable:true,free:1e9}};
  const results=[judge({...base,reachedMs:Date.now()-120000}),judge({...base,received:1}),judge({...base,ground:{prefix:true,writable:false}})];
  set("Mô phỏng · "+results.map(x=>x.title).join(" / "));show([]);
 };
 return <>
 <div style={{background:"linear-gradient(125deg,var(--gh-soft),var(--gh-card))",padding:13,borderRadius:12,border:"1px solid var(--gh-line)"}}>
 <Text bold size={16} wrap>Tổng quan thư viện</Text>
 <Text size={13} wrap>{list.length} game · {issues.length} cảnh báo</Text>
 <Text size={12} wrap>Save và đồ họa · Lần quét gần nhất</Text>
 </div>
 <List>
 <Nav icon={<LuActivity/>} title="Ghi lỗi một phiên" text="Chọn game, mở một lần và gửi báo cáo" open={()=>showModal(<GameList title="Chọn game" list={list.filter(g=>g.shortcut||g.steams)} choose={openIncident}/>)}/>
 <Nav icon={<LuActivity/>} title="Phân tích tất cả game" text="Quét và gửi báo cáo lên Drive" open={openAllDiagnosis}/>
 <Nav icon={<LuHistory/>} title="Lịch sử save" text="Xem theo thời gian và thiết bị" open={()=>go({name:"timeline"})}/>
 </List>
 <Head>Kết nối và bộ cài</Head>

 <List>
 <Nav icon={<LuShieldCheck/>} title="Thử Google Drive" text="Gửi, đọc lại và xóa tệp thử" open={()=>void checkDrive()}/>
 <Nav icon={<LuShieldCheck/>} title="Sửa thành phần thiếu hoặc hỏng" text="ZIP cùng phiên bản · giữ bản cũ trước khi thay" open={async()=>{if(busy)return;lock(true);show([]);set("Đang xác minh ZIP…");try{const r=await repairFiles();set(r.error||("Khôi phục "+(r.restored?.length||0)+" file."+(r.backup?" Bản cũ ở "+r.backup:"")+(r.skipped?.length?" Chưa sửa được "+r.skipped.join(", "):"")))}catch{set("Không đọc được gói cài.")}finally{lock(false)}}}/>
 <Nav icon={<LuShieldCheck/>} title="Kiểm tra gói Full" text="Moonlight, đồ họa và runtime · chỉ đọc" open={()=>void run("bundle")}/>
 </List><Head>Hiệu năng và kiểm thử</Head><List>
 <Nav icon={<LuActivity/>} title="Hiệu năng theo game" text="So sánh phiên chơi, nhiệt độ và pin" open={pickPerformance}/>
 <Nav icon={<LuActivity/>} title="Đọc benchmark" text="12 CSV mới nhất · ~/GameHub-Bench" open={()=>void run("bench")}/>
 <Nav icon={<LuShieldCheck/>} title="So khớp SHA-256" text="Cặp file .sha256 mới nhất · ~/Downloads" open={()=>void run("hash")}/>
 <Nav icon={<LuTrophy/>} title="Thử nhận cúp" text="Ba tình huống giả lập · không ghi dữ liệu" open={simulate}/>
 </List>

 {note&&<div role="status" key={note} ref={showResult} style={{background:"var(--gh-soft)",padding:12,borderRadius:10}}><Text size={13} wrap>{note}</Text></div>}
 {rows.map(r=><div key={r.name} style={{padding:10,marginTop:6,background:"#172636",borderRadius:8,overflowWrap:"anywhere"}}>
 <Text size={12} bold wrap>{r.name}</Text>
 <Text size={12} color={r.error||r.match===false?AMBER:GREEN} wrap>{r.error??(r.avg?`${r.avg} FPS · 1% thấp ${r.low} · ${r.samples} mẫu${r.p99?" · P99 "+r.p99+" ms · "+r.stutters+" khung >50 ms":""}${r.peak?" · "+r.peak+"°C":""}`:r.match?"SHA-256 trùng":"Sai SHA-256 · không cài")}</Text>
 </div>)}
 <Head>Hệ thống</Head>
 {!issues.length && <Text size={12} wrap>Chưa có cảnh báo save hay đồ họa trong dữ liệu đã quét.</Text>}
 <List>
 <Nav icon={<LuHeartPulse/>} title="Kiểm tra ứng dụng" open={()=>go({name:"health"})}/>
 <Nav icon={<LuMonitorUp/>} title="Kết nối PC" open={()=>go({name:"remote"})}/>
 <Nav icon={<LuHistory/>} title="Xem tải xuống" open={()=>go({name:"downloads"})}/>
 </List>
 <Head>{issues.length} mục cần xem</Head>
 <List>{issues.slice(0,limit).map(i=><Nav key={i.name+i.reason+JSON.stringify(i.page)} icon={<LuAlertTriangle/>} title={i.name} text={i.reason} color={AMBER} open={()=>go(i.page)}/>)}
 {issues.length>limit && <Nav icon={<LuAlertTriangle/>} title={"Xem thêm · còn "+(issues.length-limit)} open={()=>more(limit+15)}/>}
 
 {state.settings.graphics!==false&&<Nav icon={<LuMonitorUp/>} title="Quét đồ họa" open={()=>go({name:"graphics"})}/>}</List>
 </>
}
