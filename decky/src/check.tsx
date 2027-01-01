import { Focusable, ModalRoot, showModal } from "@decky/ui";
import { useEffect, useState } from "react";
import { LuCheck, LuRadar, LuX } from "react-icons/lu";

import { callable } from "./calls";
import { dayOf } from "./cups";
import { state } from "./data";
import type { Whole } from "./data";
import { Art, Button, Press, SUB, Text, grow, line } from "./kit";
import { AMBER, GREEN, explain } from "./shared";
import { reads } from "./support";
import { Styles } from "./theme";
import { Ways } from "./ways";

/** Before the first hour: will this copy and this save bring achievements? */
interface Found {
  sure?: boolean;
  list?: number;
  record?: "works" | "ready" | "live" | "on-windows" | "off" | "none" | "without" | null;
  recordMs?: number;
  saves?: number;
  read?: number;
  saveMs?: number;
  fromSave?: number;
  candidates?:number;
  matched?:number;
  checked?:number;
  epicRecord?:boolean;
  epicMatched?:number;
  error?: string;
}
const look = callable<[title: string, steam: number], Found>("check_trophies");

function copyWords(found: Found, steams: boolean): [boolean, string] {
  if (steams) return [true, "Có game trong Steam, cần đối chiếu tài khoản"];
  switch (found.record) {
    case "works":
      return [true, found.recordMs ? `Đang ghi, lần cuối ${dayOf(found.recordMs)}` : "Đang ghi thành tựu"];
    case "ready":
      return [true, "Có bộ ghi, chưa thấy mục nào được mở"];
    case "live":
      return [true, "Cần theo dõi lúc chơi để xác nhận"];
    case "on-windows":
      return [false, "Chỉ nhận được khi chơi trên PC"];
    case "off":
      return [false, "Ghi được, nhưng đang tắt"];
    case "without":
      return [false, "Game này không có thành tựu"];
    case "none":
      return [false, "Chưa thấy bản này ghi thành tựu"];
    default:
      return [false, "Chưa thấy game trên máy này"];
  }
}
function saveWords(found: Found): [boolean, string] {
  if(found.epicRecord)return [!!found.epicMatched,found.epicMatched?`Epic, ${found.epicMatched} mã khớp danh sách`:"Có file Epic, chưa đối chiếu được mã mở khóa"];
  if(found.matched)return [true,`${found.matched} mã mở khóa khớp danh sách`];
  if (!found.saves) return [false, "Chưa tìm thấy save trong thư mục đã biết"];
  if (found.fromSave) return [false, `Có ${found.fromSave} quy tắc đọc save. Xem kết quả ở Đã đạt.`];
  if (found.read) return [false, "Đã đọc save, chưa đối chiếu được thành tựu"];
  return [false, "Có save nhưng chưa đọc được định dạng này"];
}

function Line({ name, good, text, at }: { name: string; good: boolean; text: string; at: number }) {
  return (
    <div style={{ ...line, gap: "12px", padding: "11px 13px", borderRadius: "var(--gh-radius)", background: "#ffffff0d", animation: `gamehub-in .35s ${at * 0.09}s both` }}>
      <div
        style={{
          width: "28px",
          height: "28px",
          flex: "none",
          borderRadius: "50%",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          background: good ? `${GREEN}26` : "#ffffff12",
          color: good ? GREEN : SUB,
        }}
      >
        {good ? <LuCheck size={16} /> : <LuX size={16} />}
      </div>
      <div style={grow}>
        <Text size={11} color={SUB}>
          {name}
        </Text>
        <Text size={14} bold wrap>
          {text}
        </Text>
      </div>
    </div>
  );
}

interface RecordCheck { engine:string; state:string; modified:number; app:number; kind?:string;bytes?:number }
const baseline=new Map<string,string>();
const probe=callable<[steam:number,shortcut:number],RecordCheck[]>("record_probe");
const messages:Record<string,string>={
  folder:"Đã thấy thư mục save. Cần file thành tựu riêng",
  empty:"Có file, chưa ghi nhận mục mở khóa",
  signals:"Có dấu hiệu mở khóa, cần đối chiếu mã",
  binary:"File nhị phân, cần bộ đọc phù hợp",
  unknown:"Định dạng chưa xác định",
  large:"File lớn, bỏ qua kiểm tra nhanh"
};
function Records({steam,shortcut}:{steam:number;shortcut:number}){
  const key=steam+"/"+shortcut;
  const [rows,setRows]=useState<RecordCheck[]>();
  const [changed,setChanged]=useState(false);
  const [problem,setProblem]=useState(false);
  useEffect(()=>{
    let active=true, timer:ReturnType<typeof setTimeout>;
    const read=async()=>{
      try{
        const data=await probe(steam,shortcut);
        if(!active) return;
        if(!Array.isArray(data)) throw new Error();
        const stamp=JSON.stringify(data);
        if(!baseline.has(key)){
          if(baseline.size>=64)baseline.clear();
          baseline.set(key,stamp);
        }
        setChanged(baseline.get(key)!==stamp);
        setRows(data);
        setProblem(false);
      }catch{ if(active) setProblem(true); }
      if(active) timer=setTimeout(read,8000);
    };
    void read();
    return ()=>{active=false;clearTimeout(timer);};
  },[steam,shortcut]);
  return <div style={{marginTop:10}}>
    <Text bold wrap>File thành tựu trong Proton</Text>
    <Text wrap size={12} color={changed?GREEN:SUB}>{problem?"Chưa kiểm tra được file":!rows?"Đang tìm file…":changed?"Khác lần kiểm tra trước. Quét lại để đối chiếu.":rows.length?"Đang theo dõi khi bảng này mở":"Chưa thấy file ở các vị trí mặc định"}</Text>
    {rows?.map((row,i)=><Text key={i} wrap size={12}>{row.engine} {row.kind}, {row.app}, {messages[row.state] ?? "Chưa rõ"}{row.modified?", "+new Date(row.modified).toLocaleString("vi-VN"):""}</Text>)}
    {rows && !problem && <Button open={()=>{baseline.set(key,JSON.stringify(rows));setChanged(false);}}>Lấy mốc trước khi chơi</Button>}
    <Text wrap color={SUB} size={12}>Mở lại sau khi chơi để so sánh trong cùng phiên Decky. File thay đổi chưa chứng minh đã đạt.</Text>
  </div>;
}

function Panel({ game, closeModal }: { game: Whole; closeModal?: () => void }) {
  const [found, setFound] = useState<Found>();
  const steam = game.steam ?? game.trophies?.steam ?? null;
  useEffect(() => {
    look(game.title, steam ?? 0)
      .catch((error) => ({ error: String(error) }) as Found)
      .then(setFound);
  }, []);
  const steams = !!game.steams;
  const sure = !!found?.matched || !!found?.epicMatched || found?.record==="works" || !!game.trophies?.trophies.some(t=>!t.hub && !t.own && !!t.unlock);
  const copy = found && copyWords(found, steams);
  const save = found && saveWords(found);
  const color = !found ? "var(--gh-accent)" : sure ? GREEN : AMBER;
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <style>{"@keyframes gamehub-in{from{opacity:0;transform:translateY(6px)}}@keyframes gamehub-ring{to{transform:rotate(360deg)}}"}</style>
      <Focusable onActivate={closeModal} onClick={closeModal}>
        <div style={{ display: "flex", flexDirection: "column", alignItems: "center", textAlign: "center", marginBottom: "16px" }}>
          <div style={{ position: "relative", width: "92px", height: "92px", marginBottom: "12px" }}>
            <div
              style={{
                position: "absolute",
                inset: 0,
                borderRadius: "50%",
                background: found ? color : `conic-gradient(${color}, transparent 75%)`,
                animation: found ? undefined : "gamehub-ring 1s linear infinite",
                boxShadow: found ? `0 0 26px -4px ${color}` : undefined,
              }}
            />
            <Art title={game.title} steam={steam} shape="tall" style={{ position: "absolute", inset: "4px", borderRadius: "50%", fontSize: "22px" }} />
          </div>
          <Text size={19} bold wrap>
            {!found ? "Đang kiểm tra" : found.error ? "Chưa kiểm tra được" : sure ? "Đã có nguồn đối chiếu" : "Chưa đủ bằng chứng"}
          </Text>
          <Text size={13} color="#c3c9d6" wrap>
            {!found
              ? game.title
              : found.error
                ? explain(found.error)
                : sure
                  ? `Đã tìm thấy dữ liệu hỗ trợ ${game.title}.`
                  : `Hiện chưa nhận được thành tựu của ${game.title}.`}
          </Text>
        </div>
        {found && !found.error && copy && save && (
          <div style={{ display: "flex", flexDirection: "column", gap: "7px" }}>
            <Line at={0} name="Bản game" good={copy[0]} text={copy[1]} />
            {!steams && <Line at={1} name="Save" good={save[0]} text={save[1]} />}
            {!!found.candidates && <Line at={3} name="Quét nhanh" good={!!found.matched} text={`Đã xét ${found.checked??0}/${found.candidates} file, ${found.matched??0} mã khớp`}/>}
            <Line at={2} name="Danh sách" good={!!found.list} text={found.list ? `${found.list} thành tựu` : "Chưa có danh sách"} />
          </div>
        )}
      </Focusable>
      {!!steam && <Records steam={steam} shortcut={game.shortcut ?? 0}/>}
      {found && !found.error && !sure && (
        <div style={{ marginTop: "12px", display: "flex", flexDirection: "column", gap: "8px" }}>
          <Ways game={game} support={steam ? state.support[steam] : undefined} />
        </div>
      )}
    </ModalRoot>
  );
}

/** Small, in the corner of the game's picture; its light says the last word. */
export function openCheck(game:Whole){showModal(<Panel game={game}/>);}
export function CheckButton({ game }: { game: Whole }) {
  const known = reads(game, state.support);
  return (
    <Press
      open={() => showModal(<Panel game={game} />)}
      style={{
        position: "absolute",
        right: "9px",
        top: "9px",
        width: "34px",
        height: "34px",
        borderRadius: "50%",
        background: "#0b0f15b8",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 1,
      }}
    >
      <LuRadar size={17} />
      <span
        style={{
          position: "absolute",
          right: "1px",
          top: "1px",
          width: "9px",
          height: "9px",
          borderRadius: "50%",
          boxShadow: "0 0 0 2px #0b0f15",
          background: known === "yes" ? GREEN : known === "no" ? AMBER : SUB,
        }}
      />
    </Press>
  );
}
