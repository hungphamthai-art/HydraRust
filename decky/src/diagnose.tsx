import {incident} from "./activity";
import { Focusable, ModalRoot, Navigation, showModal } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import { LuCheck, LuMinus, LuX } from "react-icons/lu";

import { callable } from "./calls";
import { change, games, loadSaves, loadTrophies, state } from "./data";
import { chooseProgram } from "./game";
import { GameModal, MissingModal } from "./places";
import { learnTrophies } from "./trophies";
import type { Whole } from "./data";
import { OWN, ask } from "./install";
import { shortcutExe } from "./live";
import { Button, Meter, SUB, Text, grow, line } from "./kit";
import { AMBER, GREEN, connect, explain, say } from "./shared";
import { supportOf } from "./support";
import { Styles } from "./theme";

/** Everything Game Hub can tell about one game, a line for each, so that the
 * user sees which part doesn't work and why. Nothing is changed here. */

type Mark = "good" | "bad" | "none";
type Fix = "program" | "save" | "drive" | "live" | "list";
interface Line {
  name: string;
  mark: Mark;
  text: string;
  /** What the user can do about it from here. */
  fix?: Fix;
}
interface Seen {
  program: boolean;
  folder: boolean;
  prefix: boolean;
  proton: string | null;
  files: { file: string; bytes: number; modified: number; kind: string }[];
  /** Whose files lie beside the game, by their names. */
  beside?: { keepers: { name: string; read: boolean }[]; engine: string | null; told: boolean };
  registry?: { keys: string[]; values: number; engine: string | null } | null;
}
interface Told {
  found?: boolean;
  product?: string | null;
  belongs?: boolean;
  role?: string;
  error?: string;
}
interface Check {
  list?: number;
  record?: string | null;
  recordMs?: number;
  saves?: number;
  read?: number;
  fromSave?: number;
  matched?: number;
  epicMatched?: number;
  error?: string;
}
interface Record {
  engine: string;
  state: string;
  modified: number;
}
const see = callable<[program: string, app: number, places: string[], title: string], Seen>("diagnose");
const check = callable<[title: string, steam: number], Check>("check_trophies");
const probe = callable<[steam: number, shortcut: number], Record[]>("record_probe");
const keep = callable<[title: string, report: object], { file?: string; sent?: boolean; error?: string }>("keep_diagnosis");

const STEPS = ["Đang xem file chạy", "Đang xem Proton và file save", "Đang tìm dấu vết thành tựu", "Đang đối chiếu save với danh sách"];

/** What was found, in the user's words. Pure, so that it can be checked. */
export function linesOf(
  game: Whole,
  found: { seen?: Seen; told?: Told; check?: Check; records?: Record[]; exe?: string; connected: boolean; syncedMs?: number; epic?: boolean },
): Line[] {
  const { seen, told, check: tried, records, exe } = found;
  const out: Line[] = [];
  const add = (name: string, mark: Mark, text: string, fix?: Fix) => out.push({ name, mark, text, ...(fix && mark === "bad" ? { fix } : {}) });
  const steams = !!game.steams && !game.shortcut;
  const file = exe?.split(/[\\/]/).pop();
  if (steams) add("File chạy", "good", "Steam tự quản lý");
  else if (!exe) add("File chạy", "bad", "Chưa chọn file .exe", "program");
  else if (seen && !seen.program) add("File chạy", "bad", `${file} không còn ở chỗ cũ. Ổ đĩa có thể đang tháo`, "program");
  else if (told?.role && !["game", "launcher"].includes(told.role)) add("File chạy", "bad", `${file} là file phụ, không phải game`, "program");
  else if (told?.product && !told.belongs && !(game.steam === 1593500 && /^gow$/i.test(told.product) && /^gow\.exe$/i.test(file ?? ""))) add("File chạy", "bad", `${file} ghi tên “${told.product}”. Có thể nhầm game`, "program");
  else add("File chạy", "good", file ?? "Đúng");
  add("Trong Steam", steams || game.shortcut ? "good" : "bad", steams ? "Game của Steam" : game.shortcut ? "Đã thêm" : "Chưa thêm vào Steam", "program");
  if (game.steam || found.epic) add("Số của game", "good", [game.steam ? `Steam ${game.steam}` : "", found.epic ? "Epic đã khớp" : ""].filter(Boolean).join(", "));
  else add("Số của game", "bad", "Chưa khớp với game nào trên Steam");
  const linux = !!exe && !/\.(exe|msi|bat)$/i.test(exe);
  if (linux) add("Proton", "none", "Bản Linux, không cần");
  else if (seen?.prefix) add("Proton", "good", seen.proton ? `Đã chạy với ${seen.proton}` : "Đã có thư mục riêng");
  else if (!steams) add("Proton", "bad", "Chưa chạy lần nào trên máy này");
  const beside = seen?.beside;
  if (beside && (beside.engine || beside.keepers.length || beside.told)) {
    const who = beside.keepers.map((one) => one.name).join(", ");
    add(
      "Bản game",
      beside.keepers.some((one) => !one.read) ? "bad" : "none",
      [beside.engine ? `${beside.engine} Engine` : "", who ? `ghi thành tựu kiểu ${who}` : beside.told ? "có dấu Voices38, chưa thấy bộ ghi thành tựu" : ""].filter(Boolean).join(", "),
    );
  }
  const saved = game.save;
  const sample = seen?.files ?? [];
  const likely = sample.filter(f=> f.bytes && !/(^|\/)(logs?|config|crashreportclient|krash|pbzcrashes|album|preferences|system|01realtimebackup)(\/|$)|\.(log|ini|jpg|png|vdf|upipelinecache|bak\d*|backup\d*)$|^(psouploadenv\.txt|profilesettings|player|settings\.celeste|savestoragemanifest.*\.json)$/i.test(f.file));
  if (saved?.localFiles && sample.length && !likely.length) add("Save","none","Mẫu quét chỉ có file phụ. Chưa xác nhận tiến độ");
  else if (saved?.localFiles && !sample.length) add("Save","none",`Lần trước có ${saved.localFiles} file. Chưa xác minh trên ổ.`,"save");
  else if (saved?.localFiles) add("Save", "good", `Có file trên ổ · lần quét trước quản lý ${saved.localFiles} file`);
  else if (saved?.versions.length) add("Save", "bad", "Chỉ có trên Drive, máy này chưa có", "save");
  else add("Save", "bad", game.missing?.suggested.length ? "Thấy chỗ có vẻ đúng, cần bạn xác nhận" : "Chưa tìm thấy", game.missing ? "save" : undefined);
  if (seen?.registry) add("Registry", "none", `${seen.registry.values} mục game tự ghi${seen.registry.engine === "Unity" ? " (Unity PlayerPrefs)" : ""}`);
  if (saved?.status === "ignored") add("Đồng bộ","none","Đang bỏ qua game này");
  else if (!found.connected) add("Đồng bộ", "bad", "Chưa kết nối Google Drive", "drive");
  else if (saved && ["conflict", "needs-confirmation"].includes(saved.status)) add("Đồng bộ", "bad", "Save cần bạn chọn", "save");
  else if (saved && saved.status !== "synced") add("Đồng bộ", saved.status === "busy" ? "none" : "bad", ({"local-newer":"Máy có bản mới","cloud-newer":"Drive có bản mới","local-missing":"Thiếu bản trên máy","not-installed":"Chưa cài game",busy:"Đang xử lý",blocked:"Đã chặn đồng bộ"} as {[key:string]:string})[saved.status] ?? "Chưa xác nhận", "save");
  else add("Đồng bộ",saved?"good":"none",saved?"Khớp ở lần quét trước":"Chưa có save để đồng bộ");
  if (tried) {
    const count = Math.max(tried.list ?? 0, game.trophies?.complete ? game.trophies.total : 0);
    const without = tried.record === "without";
    add(
      "Danh sách thành tựu",
      count ? "good" : without ? "none" : "bad",
      count ? `${count} mục` : without ? "Game này không có thành tựu trên Steam" : "Chưa tải được danh sách",
      game.steam ? "list" : undefined,
    );
    const reached = game.trophies?.trophies.filter((one) => one.unlock && !one.hub && !one.own).length ?? 0;
    const locked = seen?.files.some((one) => one.kind === "locked");
    if (reached) add("Bằng chứng mở khóa", "good", `${reached} mục`);
    else if (records?.some((one) => one.state === "empty")) add("Bằng chứng mở khóa", "none", "File hiện trống, chưa xác nhận cúp");
    else if (records?.some((one) => ["binary", "unknown", "large"].includes(one.state)))
      add("Bằng chứng mở khóa", "bad", "Có file ghi, chưa hỗ trợ định dạng này");
    else if (!without && beside && !beside.keepers.length && !steams)
      add("Bằng chứng mở khóa", "bad", "Chưa tìm thấy nguồn ghi cúp trong lần quét này");
    else if (steams && !without) add("Bằng chứng mở khóa","none","Chưa nhận được cúp từ Steam");
    else if (!without) add("Bằng chứng mở khóa", "bad", "Chưa thấy file ghi thành tựu");
    if (steams) add("Đọc từ save", "none", "Ưu tiên dữ liệu Steam");
    // it has them from elsewhere: that its save tells nothing is no trouble
    else if (reached && !tried.fromSave && !tried.epicMatched && !tried.matched) add("Đọc từ save", "none", "Không cần, đã có nguồn khác");
    else if (tried.fromSave || tried.epicMatched || tried.matched) add("Đọc từ save", "good", "Có bộ đọc cho game này");
    else if (tried.read) add("Đọc từ save", "bad", "Đọc được save, chưa có bộ đọc thành tựu");
    else if (locked) add("Đọc từ save", "bad", "Chưa đọc được nội dung file");
    else if (saved?.localFiles) add("Đọc từ save", "bad", "Chưa hỗ trợ loại save này");
    const step = game.steam ? state.support[game.steam]?.step : undefined;
    if (step === "live") add("Nhận lúc đang chơi", "good", "Đã bật");
    else if (step === "on-windows") add("Nhận lúc đang chơi", "bad", "Đang tắt. Bật ở Cài đặt, Khác, Nhận thành tựu lúc đang chơi", "live");
    else if (step === "works" || step === "ready") add("Nhận lúc đang chơi", "good", "Theo dõi file ghi của game");
  }
  return out;
}

const MARKS: { [mark in Mark]: [any, string] } = { good: [LuCheck, GREEN], bad: [LuX, AMBER], none: [LuMinus, SUB] };

/** Looks at one game. `tell`: which step it is at; `gone`: nobody waits any
 * more. */
export async function inspect(game: Whole, tell: (step: number) => void, gone: () => boolean) {
  const failed: string[] = [];
  // one part that fails doesn't hold up the rest
  const part = async <T,>(at: number, work: () => Promise<T>): Promise<T | undefined> => {
    if (gone()) return undefined;
    tell(at);
    try {
      return await work();
    } catch (error) {
      failed.push(`${STEPS[at]}: ${String(error)}`);
      return undefined;
    }
  };
  const exe = game.shortcut ? await part(0, () => shortcutExe(game.shortcut!)) : undefined;
  const told: Told | undefined = exe ? await part(0, () => ask("program", { path: exe, title: game.title })) : undefined;
  const seen = await part(1, () => see(exe ?? "", game.shortcut ?? game.steams?.appid ?? 0, game.save?.places ?? [], game.title));
  const records = game.steam ? await part(2, () => probe(game.steam!, game.shortcut ?? 0)) : undefined;
  const tried = await part(3, () => check(game.title, game.steam ?? 0));
  if (tried?.error) failed.push(tried.error);
  const lines = linesOf(game, {
    seen,
    told: told?.error ? undefined : told,
    check: tried?.error ? undefined : tried,
    records: Array.isArray(records) ? records : undefined,
    exe,
    connected: !!state.about?.connected,
    syncedMs: state.outcome?.lastSyncMs,
    epic: Object.values(state.epic).some((one) => one.title === game.title),
  });
  const report = {
    title: game.title,
    steam: game.steam,
    exe,
    product: told?.product,
    lines: lines.map((one) => `${one.name}: ${one.text}`),
    check: tried,
    records,
    proton: seen?.proton,
    beside: seen?.beside,
    registry: seen?.registry,
    saveStatus: game.save?.status,
    saveFiles: seen?.files,
    support: game.steam ? state.support[game.steam]?.step : undefined,
    failed,
  };
  return { lines, report, failed };
}

type Saving = { step: "idle" | "busy" | "done" | "failed"; text?: string; sent?: boolean };
/** Writes the report, and says so where nobody can miss it. */
async function write(title: string, report: object, tell: (now: Saving) => void) {
  tell({ step: "busy" });
  const answer = await keep(title, { format: 2, atMs: Date.now(), ...report }).catch((error) => ({ error: String(error), file: undefined }));
  const file = answer?.file?.split("/").pop();
  if (!file) {
    const why = explain(answer?.error ?? "no answer");
    tell({ step: "failed", text: why });
    say("Chưa lưu được báo cáo", why);
    return;
  }
  tell({ step: "done", text: file, sent: "sent" in answer && !!answer.sent });
}

/** The answer to the button, big and in color. */
function Saved({ now }: { now: Saving }) {
  if (now.step !== "done" && now.step !== "failed") return null;
  const good = now.step === "done";
  const color = good ? GREEN : AMBER;
  const Icon = good ? LuCheck : LuX;
  return (
    <div className="gh-come" style={{ ...line, gap: "10px", padding: "11px 12px", marginTop: "10px", borderRadius: "10px", background: `${color}22`, border: `1px solid ${color}` }}>
      <Icon size={24} color={color} style={{ flex: "none" }} />
      <div style={grow}>
        <Text size={15} bold wrap>
          {!good ? "Chưa lưu được báo cáo" : now.sent ? "Đã gửi báo cáo lên Drive" : "Đã lưu báo cáo vào Downloads"}
        </Text>
        <Text size={12} wrap>
          {good && !now.sent ? `${now.text}. Báo cáo sẽ lên Drive ở lần đồng bộ tới.` : now.text}
        </Text>
        {good && (
          <Text size={11} color={SUB} wrap>
            Báo cáo không chứa nội dung save, mật khẩu hay tên tài khoản.
          </Text>
        )}
      </div>
    </div>
  );
}
const LABELS: { [step in Saving["step"]]: string } = { idle: "Gửi báo cáo", busy: "Đang gửi", done: "Gửi lại", failed: "Thử lại" };

const FIXES: { [fix in Fix]: [string, (game: Whole, again: () => void) => unknown] } = {
  program: ["Chọn file", (game, again) => chooseProgram({ shop: game.steam ? "steam" : OWN, objectId: game.steam ? String(game.steam) : "", title: game.title }, game.download?.folder ?? undefined, again)],
  save: [
    "Mở save",
    (game, again) => {
      const done = () => void loadSaves().then(again);
      if (game.save) showModal(<GameModal game={game.save} done={done} />);
      else if (game.missing) showModal(<MissingModal game={game.missing} done={done} />);
    },
  ],
  drive: [
    "Kết nối",
    async (_, again) => {
      const answer = await connect().catch((error) => ({ error: String(error), open: undefined }));
      if (answer.open) Navigation.NavigateToExternalWeb(answer.open);
      else if (answer.error) say("Google Drive", explain(answer.error));
      else again();
    },
  ],
  live: ["Bật", (_, again) => change({ ...state.settings, live: true }).then(again)],
  list: ["Tải lại", (game, again) => learnTrophies(game.title, game.steam!).then(loadTrophies).then(again)],
};

const undoFix=callable<[number],{error?:string;label?:string}>("undo_drive_fix");
const driveFix=callable<[number,string],{error?:string;label?:string;token?:string;undo?:number}>("drive_fix");
function NextRun({game}:{game:Whole}){
 const app=(game.shortcut||game.steams?.appid||game.steam||0)>>>0;
 const [item,set]=useState<Awaited<ReturnType<typeof incident>>>({});
 const [busy,lock]=useState(false);
 const [status,tell]=useState("");
 const [token,approve]=useState("");
 const [undo,canUndo]=useState<number>();
 useEffect(()=>{
   let gone=false;
   const read=()=>incident(app,game.title,"status").then(r=>{if(!gone&&r)set(r)},()=>undefined);
   void read();const timer=setInterval(read,3500);
   return ()=>{gone=true;clearInterval(timer)};
 },[app]);
 if(!app)return <Text size={13} wrap>Cần ID Steam hoặc shortcut để nhận diện phiên.</Text>;
 const armed=item.phase==="armed"||item.phase==="running";
 const action=async(fix:boolean)=>{
   lock(true);tell("");
   try{
     if(fix){
       const r=await driveFix(app,token);if(r.undo)canUndo(r.undo);approve(r.token||"");tell(r.error||r.label||"Chưa có bản sửa.");
     }else{
       const r=await incident(app,game.title,armed?"cancel":"arm");
       if(r.error)tell(r.error);else set(r);
     }
   }catch{tell("Không nhận được phản hồi. Kiểm tra kết nối.");approve("");}
   finally{lock(false);}
 };
 return <Focusable style={{display:"flex",flexDirection:"column",gap:7,padding:12,background:"#152637",borderRadius:12,marginTop:10}}>
   <Text size={14} bold wrap>Chẩn đoán một phiên · {app}</Text>
   <Text size={12} wrap>{item.phase==="armed"?"Sẵn sàng. Mở game một lần.":item.phase==="running"?"Đang ghi. Thoát game để gửi.":item.phase==="sending"?"Đang gửi và xác minh…":item.phase==="sent"?"Đã gửi · "+item.path+" · "+item.signals+" dấu hiệu cần xem":item.error||"Thoát hoặc crash sẽ gửi số liệu hệ thống và dấu hiệu lỗi lên Drive rồi dừng. Không quay màn hình."}</Text>
   {item.advice?.map(hint=><Text key={hint} size={13} wrap>{hint}</Text>)}
   <Button disabled={busy||item.phase==="sending"} open={()=>void action(false)}>{armed?"Hủy ghi phiên này":"Ghi lỗi lần mở tiếp theo"}</Button>
   <Button disabled={busy||armed||item.phase==="sending"} open={()=>void action(true)}>{busy?"Đang kiểm tra…":token?"Áp dụng bản sửa đã xem":"Tìm bản sửa trên Drive"}</Button>
   {status&&<Text size={13} wrap>{status}</Text>}
   {!!undo&&!token&&<Button disabled={busy||armed} open={async()=>{
     lock(true);
     try{const r=await undoFix(app);tell(r.label||r.error||"Chưa hoàn tác.");if(r.label)canUndo(undefined)}
     catch{tell("Chưa nhận được phản hồi.")}finally{lock(false)}
   }}>Hoàn tác · Trả hệ số về x{undo}</Button>}
   {token&&<Button open={()=>{approve("");tell("")}}>Hủy bản sửa</Button>}
 </Focusable>
}

function Panel({ game, closeModal }: { game: Whole; closeModal?: () => void }) {
  const [step, setStep] = useState(0);
  const [lines, setLines] = useState<Line[]>();
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState<Saving>({ step: "idle" });
  const report = useRef<object>({});
  const turn = useRef(0);
  const again = async () => {
    const mine = ++turn.current;
    const gone = () => mine !== turn.current;
    setLines(undefined);
    setNote("");
    setSaving({ step: "idle" });
    const found = await inspect(game, (at) => !gone() && setStep(at), gone);
    if (gone()) return;
    report.current = found.report;
    if (found.failed.length) setNote(`${found.failed.length} bước chưa xong. Bấm Kiểm tra lại để thử lại.`);
    setLines(found.lines);
    // Drive has it at once: nothing to carry over by hand
    void write(game.title, found.report, (now) => !gone() && setSaving(now));
  };
  useEffect(() => {
    void again();
    return () => void turn.current++;
  }, []);
  const bad = lines?.filter((one) => one.mark === "bad").length ?? 0;
  const reader = supportOf(game, state.support);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <Text size={18} bold wrap>
        {game.title}
      </Text>
      <Text size={13} color={lines && !bad ? GREEN : SUB} wrap>
        {!lines ? `${STEPS[step]}… ${step + 1}/${STEPS.length}` : bad ? `${bad} mục cần để ý` : "Chưa phát hiện lỗi trong các mục đã đọc"}
      </Text>
      <NextRun game={game}/>
      {lines && (
        <Focusable style={{ display: "flex", flexDirection: "column", gap: "2px", margin: "10px 0" }}>
          {lines.map((one) => {
            const [Icon, color] = MARKS[one.mark];
            const fix = one.fix && FIXES[one.fix];
            const run = () => fix && void fix[1](game, () => void again());
            return (
              <Focusable
                key={one.name}
                focusClassName="gh-on"
                className="gh-row"
                noFocusRing
                onActivate={run}
                onClick={run}
                {...(fix ? { onOKActionDescription: fix[0] } : {})}
                style={{ ...line, gap: "10px", padding: "7px 8px", borderRadius: "8px" }}>
                <Icon size={17} color={color} style={{ flex: "none" }} />
                <div style={grow}>
                  <Text size={11} color={SUB}>
                    {one.name}
                  </Text>
                  <Text size={13} wrap>
                    {one.text}
                  </Text>
                </div>
                {fix && (
                  <span style={{ flex: "none", padding: "4px 11px", borderRadius: "var(--gh-radius)", background: "var(--gh-main)", color: "var(--gh-main-text)", fontSize: "12px", fontWeight: 700 }}>{fix[0]}</span>
                )}
              </Focusable>
            );
          })}
        </Focusable>
      )}
      {reader && lines && (
        <Text size={12} color={SUB} wrap>
          {reader.long}
        </Text>
      )}
      {note && (
        <Text size={12} color={AMBER} wrap>
          {note}
        </Text>
      )}
      <Saved now={saving} />
      <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px", marginTop: "10px" }}>
        <Button main disabled={!lines || saving.step === "busy"} open={() => void write(game.title, report.current, setSaving)}>
          {LABELS[saving.step]}
        </Button>
        <Button disabled={!lines} open={() => void again()}>
          Kiểm tra lại
        </Button>
        <Button open={() => closeModal?.()}>Đóng</Button>
      </Focusable>
    </ModalRoot>
  );
}

export const openIncident = (game: Whole) => showModal(<IncidentPanel game={game}/>);
function IncidentPanel({game,closeModal}:{game:Whole;closeModal?:()=>void}){
 return <ModalRoot closeModal={closeModal}><Styles/><Text size={17} bold wrap>{game.title}</Text><NextRun game={game}/><Button open={()=>closeModal?.()}>Đóng</Button></ModalRoot>;
}
export const openDiagnosis = (game: Whole) => showModal(<Panel game={game} />);

/** The same for every game on the device, into one file. */
function AllPanel({ closeModal }: { closeModal?: () => void }) {
  const [list] = useState(() => games().filter((game) => game.installed || game.shortcut));
  const [at, setAt] = useState(0);
  const [saving, setSaving] = useState<Saving>({ step: "idle" });
  const reports = useRef<object[]>([]);
  const results = useRef<{game:Whole; warnings:string[]}[]>([]);
  const [limit,more]=useState(12);
  const left = useRef(false);
  const done = at >= list.length;
  const save = () => void write("tat ca game", { games: reports.current }, (now) => !left.current && setSaving(now));
  useEffect(() => {
    left.current = false;
    void (async () => {
      reports.current = [];results.current=[];
      for (const [n, game] of list.entries()) {
        if (left.current) return;
        setAt(n);
        const found = await inspect(game, () => undefined, () => left.current).catch((error) => ({ report: { title: game.title, failed: [String(error)] } }));
        if(left.current)return;
        reports.current.push(found.report);
        const warnings="lines" in found ? found.lines.filter(l=>l.mark==="bad"||l.fix==="save").map(l=>l.name+" · "+l.text) : [];
        results.current.push({game,warnings:[...warnings,...found.report.failed]});
      }
      if (left.current) return;
      setAt(list.length);
      if(list.length)save();

    })();
    return () => void (left.current = true);
  }, []);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <Text size={18} bold wrap>
        {!list.length ? "Chưa có game nào trên máy" : !done ? `Đang kiểm tra ${at + 1}/${list.length}` : `Đã kiểm tra ${list.length} game`}
      </Text>
      {!done && (
        <Text size={14} color={SUB} wrap>
          {list[at]?.title}
        </Text>
      )}
      {!!list.length && (
        <div style={{ margin: "10px 0" }}>
          <Meter part={at / list.length} />
        </div>
      )}
      {done&&!!list.length&&<Text size={14} bold wrap>{results.current.filter(r=>r.warnings.length).length} game cần xem · Chọn game để phân tích riêng</Text>}
      <Saved now={saving} />
      <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px", marginTop: "10px" }}>
        {done && !!list.length && (
          <Button main disabled={saving.step === "busy"} open={save}>
            {LABELS[saving.step]}
          </Button>
        )}
        <Button open={() => closeModal?.()}>{done ? "Đóng" : "Hủy"}</Button>
      </Focusable>
      {done && <Focusable style={{display:"flex",flexDirection:"column",gap:8,marginTop:12}}>
        {[...results.current].sort((a,b)=>b.warnings.length-a.warnings.length).slice(0,limit).map(({game,warnings})=>
          <div key={game.key} style={{background:"#142333",borderRadius:10,padding:10,borderLeft:"3px solid "+(warnings.length?AMBER:GREEN)}}>
            <Button open={()=>openDiagnosis(game)}>{game.title}</Button>
            <Text size={13} wrap>{warnings.join(" • ")||"Chưa thấy cảnh báo trong dữ liệu đọc được"}</Text>
          </div>)}
        {limit<results.current.length&&<Button open={()=>more(limit+12)}>Xem thêm kết quả</Button>}
      </Focusable>}
    </ModalRoot>
  );
}
export const openAllDiagnosis = () => showModal(<AllPanel />);
