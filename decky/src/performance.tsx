import {Focusable,ModalRoot,showModal} from "@decky/ui";
import {useEffect,useState} from "react";
import {callable} from "./calls";
import {Text,Button,Head,AMBER,SUB} from "./kit";
import {Styles} from "./theme";
import type {Whole} from "./data";
import {games} from "./data";
import {GameList} from "./gamelist";

interface Sample {legacy?:boolean;at:number;minutes:number;alerts:number;samples:number;watts?:number;cpuCMax?:number;gpuCMax?:number;gpu?:number;cpu?:number;minutesLeft?:number}
const read=callable<[string,string],Sample[]>("performance_history");
const card={padding:12,background:"#122737",borderRadius:10,marginBottom:8};
function Panel({title,app,closeModal}:{title:string;app:string;closeModal?:()=>void}){
 const [rows,set]=useState<Sample[]>();
 const [error,fail]=useState(false);
 const key=app?"gh-performance-v2/"+app:"gh-performance-v1/"+title;
 const [source,select]=useState("Pin");
 const [profiles,store]=useState<Record<string,number>>(()=>{try{return JSON.parse(localStorage.getItem(key)||localStorage.getItem("gh-performance-v1/"+title)||"{}")||{}}catch{return {}}});
 const goal=profiles[source]??(source==="Pin"?40:60);
 const [saved,message]=useState("");
 useEffect(()=>{void read(title,app).then(v=>Array.isArray(v)?set(v):fail(true),()=>fail(true))},[title,app]);
 const [a,b]=rows??[];
 const delta=!a?.legacy&&!b?.legacy&&a?.watts!=null&&b?.watts!=null?a.watts-b.watts:null;
 return <ModalRoot closeModal={closeModal}><Styles/>
 <Text size={19} bold wrap>{title}</Text>
 <Head>Hiệu năng trên máy này</Head>
 <Focusable style={{display:"flex",flexDirection:"column",gap:7}}>
 <Button open={()=>{select(source==="Pin"?"Cắm sạc":"Pin");message("")}}>Hồ sơ · {source}</Button>
 <Button open={()=>{const next={...profiles,[source]:({30:40,40:60,60:90,90:120,120:30} as Record<number,number>)[goal]??60};try{localStorage.setItem(key,JSON.stringify(next));store(next);message("Đã lưu mục tiêu")}catch{message("Không lưu được mục tiêu")}}}>Mục tiêu · {goal} FPS</Button>
 <Text size={12} wrap color={SUB}>{saved} · Mốc tham khảo để so với benchmark. Không thay giới hạn FPS hay TDP.</Text>
 {error?<Text wrap color={AMBER}>Chưa đọc được lịch sử.</Text>:!rows?<Text>Đang đọc…</Text>:!a?<Text wrap>Chưa có phiên đã kết thúc trên máy này.</Text>:<>
 {delta!=null&&<div style={card}><Text bold wrap>So với phiên trước · {delta>0?"+":""}{delta.toFixed(1)} W</Text>
 <Text wrap size={13}>{a.gpu!=null&&a.gpu>=95?"GPU tải cao. Thử giảm độ phân giải dựng hình và đo lại.":"So sánh ở cùng cảnh và cài đặt đồ họa."}</Text></div>}
 {rows.map((r,i)=><div style={card} key={r.at}>
 <Text bold wrap>{i===0?"Gần nhất · ":""}{new Date(r.at).toLocaleString("vi-VN")}</Text>
 <Text wrap size={13}>{r.legacy?"Lịch sử theo tên · ":""}{r.minutes} phút · {r.samples} mẫu · {r.alerts} dấu hiệu lỗi</Text>
 <Text wrap size={13}>{[r.watts!=null?"APU "+r.watts+" W":"",r.gpu!=null?"GPU "+r.gpu+"%":"",r.cpu!=null?"CPU "+r.cpu+"%":""].filter(Boolean).join(" · ")}</Text>
 <Text wrap size={13}>{[r.gpuCMax!=null?"GPU đỉnh "+r.gpuCMax+"°C":"",r.cpuCMax!=null?"CPU đỉnh "+r.cpuCMax+"°C":""].filter(Boolean).join(" · ")}</Text>
 {r.minutesLeft!=null&&<Text wrap size={13}>Pin lúc kết thúc · còn khoảng {r.minutesLeft} phút nếu giữ mức tải này</Text>}
 </div>)}
 </>}
 <Button open={()=>closeModal?.()}>Đóng</Button>
 </Focusable></ModalRoot>
}
export const openPerformance=(g:Whole)=>{
 const app=(g.shortcut||g.steams?.appid||g.steam||0)>>>0;
 return showModal(<Panel title={g.title} app={app?String(app):""}/>);
};
export const pickPerformance=()=>showModal(<GameList title="Hiệu năng theo game" list={games().filter(g=>g.play||g.installed||g.shortcut)} choose={g=>openPerformance(g)}/>);
