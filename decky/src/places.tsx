import {
  ButtonItem,
  ConfirmModal,
  Focusable,
  ModalRoot,
  PanelSection,
  PanelSectionRow,
  showModal,
  staticClasses,
} from "@decky/ui";
import { Doing, GoButton as DialogButton } from "./busy";
import { addEventListener, openFilePicker, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import type { ReactNode } from "react";
import { FaCheck, FaFile, FaFolder, FaGamepad, FaSearch, FaTimes } from "react-icons/fa";

import { callable } from "./calls";
import {
  choose,
  AMBER,
  BLUE,
  Bar,
  GREEN,
  Hero,
  WORDS,
  ago,
  confirm,
  describeTrace,
  explain,
  findSave,
  getFinding,
  getTraces,
  ignore,
  minor,
  oneLine,
  row,
  say,
  setFolders,
  size,
  stopFinding,
  status as scanStatus,
  takeBack,
  time,
  useCopy,
} from "./shared";
import { Styles } from "./theme";
import type { Inside } from "./inside";
import type { Version } from "./shared";
import { Compare, Versions } from "./versions";
import type { Copy, Finding, Game, Missing, Trace, Unknown } from "./shared";

type Answer = { error?: string } | void;

export interface PlaceState {
  real?: string;
  prefixOnly?: boolean;
  path: string;
  state: "ok" | "drive" | "gone" | "denied" | "empty";
  count: number;
  newestMs: number;
  bytes: number;
  files: { name: string; bytes: number; modifiedMs: number }[];
}
const placeStates = callable<[paths: string[]], PlaceState[]>("place_states");
/** Why there is nothing to show: four things that are not the same. */
export const REASONS: Record<Exclude<PlaceState["state"], "ok">, [string, string]> = {
  drive: ["Ổ chưa kết nối", "Cắm lại ổ hoặc thẻ nhớ. Vị trí save vẫn được giữ."],
  denied: ["Thiếu quyền đọc", "Game Hub không đọc được thư mục này."],
  gone: ["Chưa thấy save", "Thư mục không còn ở vị trí cũ. Chọn lại hoặc tìm khi chơi."],
  empty: ["Thư mục trống", "Không thấy file phù hợp. Có thể game chưa lưu hoặc file đã bị xóa."],
};
export function usePlaces(paths: string[]): PlaceState[] | undefined {
  const [found, setFound] = useState<PlaceState[]>();
  const key = paths.join("\0");
  useEffect(() => {
    let gone = false;
    if (!paths.length) setFound([]);
    else placeStates(paths).then((answer) => gone || setFound(answer), () => gone || setFound(undefined));
    return () => void (gone = true);
  }, [key]);
  return found;
}
/** The folder's own name; for one that is called as every save folder is, the
 * one it is in too. */
export function placeName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  const last = parts[parts.length - 1] ?? path;
  return /^(save[ds]?|save ?games?|remote|slots?|profiles?|wgs|\d+)$/i.test(last) && parts.length > 1 ? `${parts[parts.length - 2]} / ${last}` : last;
}
const about = (one: PlaceState) => (one.state === "ok" ? `${one.count} file save, ghi ${ago(one.newestMs)}` : REASONS[one.state][0]);

/** What is in a place, before the user says yes to it. */
function PlaceModal({ place, use, closeModal }: { place: PlaceState; use: () => void; closeModal?: () => void }) {
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{placeName(place.path)}</div>
      <div style={minor}>{place.state === "ok" ? `${place.count} file, ${size(place.bytes)}` : REASONS[place.state][1]}</div>
      <Focusable style={{ maxHeight: "44vh", overflowY: "auto", margin: "10px 0" }}>
        {place.files.map((file) => (
          <Focusable key={file.name} onActivate={() => undefined} style={{ ...row, padding: "6px 4px", fontSize: "13px" }}>
            <span style={{ flex: 1, minWidth: 0, overflowWrap: "anywhere" }}>{file.name}</span>
            <span style={{ ...minor, flex: "none" }}>
              {size(file.bytes)}, {ago(file.modifiedMs)}
            </span>
          </Focusable>
        ))}
      </Focusable>
      <div style={{ ...minor, overflowWrap: "anywhere", marginBottom: "10px" }}>{short(place.path)}</div>
      <Focusable style={{ display: "flex", gap: "8px" }}>
        <DialogButton
          disabled={place.state !== "ok"}
          onClick={() => {
            closeModal?.();
            use();
          }}
        >
          <FaCheck /> Dùng thư mục này
        </DialogButton>
        <DialogButton onClick={closeModal}>Đóng</DialogButton>
      </Focusable>
    </ModalRoot>
  );
}
/** Places to choose from, one by one: A looks into one. */
function PlaceList({ paths, likely, working, use }: { paths: string[]; likely?: string[]; working?: boolean; use: (paths: string[]) => void }) {
  const found = usePlaces(paths);
  if (!paths.length) return null;
  const list: PlaceState[] = found ?? paths.map((path) => ({ path, state: "ok", count: 0, newestMs: 0, bytes: 0, files: [] }));
  return (
    <Focusable>
      {list.map((one) => (
        <PathRow
          key={one.path}
          color={one.state !== "ok" ? "#8b95a5" : !likely || likely.includes(one.path) ? GREEN : AMBER}
          title={placeName(one.path)}
          text={found ? about(one) : "Đang xem"}
          open={() => !working && found && showModal(<PlaceModal place={one} use={() => use([one.path])} />)}
        />
      ))}
    </Focusable>
  );
}
/** The state of the places a save is known to be in, when it isn't there. */
function WhyMissing({ paths }: { paths: string[] }) {
  const found = usePlaces(paths);
  const bad = found?.find((one) => one.state !== "ok");
  if (!bad || bad.state === "ok" || found?.some((one) => one.state === "ok")) return null;
  const [name, text] = REASONS[bad.state];
  return (
    <div style={{ ...row, alignItems: "flex-start", margin: "10px 0", padding: "9px 11px", borderRadius: "10px", background: "#ffb84d1f" }}>
      <div>
        <div style={{ fontWeight: 600, color: AMBER }}>{name}</div>
        <div style={minor}>{text}</div>
      </div>
    </div>
  );
}

const importSaves = callable<
  [path: string, game: string],
  { added?: string[]; kept?: string[]; empty?: string[]; error?: string }
>("import_saves");
/** One game's save from a backup, beside the one it has. */
async function fromBackup(path: string, game: string): Promise<{ error?: string }> {
  const answer = await importSaves(path, game);
  if (answer.error || answer.added?.length) return answer;
  return { error: answer.kept?.length ? "same-save" : answer.empty?.length ? "empty-backup" : "zip:" };
}

const FILE = 0;
const FOLDER = 1;
/** Steam's own folder of a prefix, told apart by its number. */
const prefixId = (path: string) => path.match(/compatdata\/(\d+)/)?.[1];
const short = (path: string) =>
  path.replace(/^.*\/compatdata\/(\d+)\/pfx\/drive_c\/users\/[^/]+\//, "[$1] ").replace(/^\/home\/[^/]+\//, "~/");

/** Runs one action, says how it went, and closes. */
function useAction(title: string, done: () => void, closeModal?: () => void) {
  const [working, setWorking] = useState(false);
  const act = async (work: Promise<Answer>, text: string, stay = false) => {
    setWorking(true);
    const answer = (await work.catch((error) => ({ error: String(error) }))) as { error?: string } | undefined;
    setWorking(false);
    say(title, answer?.error ? explain(answer.error) : text);
    if (answer?.error) return;
    if (!stay) closeModal?.();
    done();
  };
  return { working, act };
}

export function PathRow(props: { color: string; title: string; text: string; open: () => void }) {
  const [focused, setFocused] = useState(false);
  return (
    <Focusable
      onActivate={props.open}
      onClick={props.open}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{
        padding: "8px 10px",
        marginBottom: "6px",
        borderRadius: "10px",
        borderLeft: `3px solid ${props.color}`,
        background: focused ? "#ffffff2e" : "#ffffff0d",
        cursor: "pointer",
      }}
    >
      <div style={{ ...oneLine, fontSize: "13px", lineHeight: "17px", fontWeight: 600, color: "#fff" }}>
        {props.title}
      </div>
      <div style={{ ...minor, ...oneLine }}>{props.text}</div>
    </Focusable>
  );
}

function Title({ children }: { children: ReactNode }) {
  return <div style={{ fontWeight: 700, margin: "16px 0 6px" }}>{children}</div>;
}

const column = { display: "flex", flexDirection: "column", gap: "8px" } as const;

/** Where a game's save is: any number of folders and files. */
function Places(props: {
  game: string;
  title: string;
  paths: string[];
  chosen: boolean;
  working: boolean;
  act: (work: Promise<Answer>, text: string, stay?: boolean) => Promise<void>;
  closeModal?: () => void;
}) {
  const [paths, setPaths] = useState(props.paths);
  const save = (next: string[]) => {
    setPaths(next);
    return props.act(setFolders(props.game, next), next.length ? "Đã lưu chỗ save." : "App sẽ tự tìm lại.", true);
  };
  const add = async (kind: number) => {
    const from = paths[0]?.replace(/\/[^/]*$/, "") || "/home";
    const picked = await openFilePicker(kind as any, from, kind === FILE, true, undefined, undefined, true, true).catch(
      () => undefined,
    );
    const path = picked?.realpath || picked?.path;
    if (path && !paths.includes(path)) await save([...paths, path]);
  };
  return (
    <>
      <Title>Nơi lưu save</Title>
      <Focusable style={column}>
        {paths.map((path) => (
          <Focusable key={path} style={{ ...row, gap: "8px" }}>
            <div style={{ flex: 1, minWidth: 0, fontSize: "12px", wordBreak: "break-all" }}>{short(path)}</div>
            <DialogButton
              style={{ width: "40px", minWidth: "40px", padding: "8px" }}
              disabled={props.working}
              onClick={() => save(paths.filter((other) => other !== path))}
            >
              <FaTimes />
            </DialogButton>
          </Focusable>
        ))}
        <Focusable style={{ display: "flex", gap: "8px" }}>
          <DialogButton disabled={props.working} onClick={() => add(FOLDER)}>
            <FaFolder /> Thêm thư mục
          </DialogButton>
          <DialogButton disabled={props.working} onClick={() => add(FILE)}>
            <FaFile /> Thêm file
          </DialogButton>
        </Focusable>
        <DialogButton
          disabled={props.working}
          onClick={async () => {
            await props.act(findSave(props.game), "Đang chuẩn bị. Đợi báo sẵn sàng rồi mở game.");
          }}
        >
          <FaSearch /> Tìm khi chơi: app xem game ghi file ở đâu
        </DialogButton>
        {props.chosen && (
          <DialogButton disabled={props.working} onClick={() => save([])}>
            Bỏ lựa chọn, để app tự tìm
          </DialogButton>
        )}
      </Focusable>
    </>
  );
}

function Copies({
  game,
  working,
  act,
}: {
  game: Game;
  working: boolean;
  act: (work: Promise<Answer>, text: string) => void;
}) {
  const copies = Array.from(new Map([...(game.copies ?? [])].sort((a,b)=>Number(a.used)-Number(b.used)).map(c=>[c.prefix,c])).values());
  if (copies.length < 2) return null;
  const newest = Math.max(...copies.map((copy) => copy.modifiedMs));
  // one folder with a folder for each account, not several prefixes
  const accounts = copies.every((copy) => !/compatdata|[\\/]pfx$/.test(copy.prefix) && /[\\/][\da-f_-]*\d[\da-f_-]*$/i.test(copy.prefix));
  const label = (copy: Copy) =>
    `${exact(copy.modifiedMs)}, ${copy.files} file, ${size(copy.size)}${copy.modifiedMs === newest && copies.filter(c=>c.modifiedMs===newest).length===1 ? ", ghi gần nhất" : ""}`;
  return (
    <>
      <Title>{copies.length} vị trí ở lần quét trước</Title>
      <div style={{ ...minor, marginBottom: "8px" }}>
        {accounts
          ? "Mỗi thư mục số là một ID mà game từng chạy. App tự dùng ID chơi gần nhất và chép save từ máy kia vào đó. Nếu sai thì chọn lại ở đây."
          : "Cùng mã Steam có thể có nhiều thư mục. So sánh đường dẫn bên dưới trước khi đổi."}
      </div>
      <Focusable style={column}>
        {copies.map((copy) => (
          <DialogButton
            key={copy.prefix}
            disabled={working || copy.used}
            style={{ ...cardStyle, border: copy.used ? `1px solid ${GREEN}` : undefined }}
            onClick={() => showModal(<ConfirmModal strTitle="Đổi vị trí đồng bộ?" strDescription={copy.prefix+" · "+label(copy)} strOKButtonText="Đổi vị trí" strCancelButtonText="Hủy" onOK={()=>act(useCopy(game.game,copy.prefix),"Đã đổi vị trí đồng bộ.")}/>)}
          >
            <div style={{ color: copy.used ? GREEN : undefined }}>
              {copy.used ? "Đã chọn: " : "Đổi sang: "}
              {accounts ? `ID ${copy.prefix.split(/[\\/]/).pop()}` : (prefixId(copy.prefix) ?? copy.prefix)}
            </div>
            <div style={detailStyle}>{label(copy)}</div>
            <div style={detailStyle}>{copy.prefix}</div>
          </DialogButton>
        ))}
      </Focusable>
    </>
  );
}

interface Numbered {
  path: string;
  id: string;
  files: number;
  size: number;
  modifiedMs: number;
  /** The account the save names inside, when it names one. */
  inside?: string;
}
const getIds = callable<[game: string], { ids?: Numbered[][]; error?: string }>("save_ids");
const carrySave = callable<[game: string, source: string, target: string], Answer>("carry_save");

const shareSave = callable<[game: string], Answer>("share_save");

/** Every copy of a game here gets the same save; one that has its own is only
 * written over when the user says so. */
function Together({ game, working, act }: { game: Game; working: boolean; act: (work: Promise<Answer>, text: string) => Promise<void> | void }) {
  const { together = [], parted = [] } = game;
  if (!together.length && !parted.length) return null;
  const short = (path: string) => path.replace(/\\/g, "/").split("/").slice(-4).join("/");
  const all = () =>
    showModal(
      <ConfirmModal
        strTitle="Dùng save này cho mọi chỗ?"
        strDescription={`Save đang đồng bộ (${ago(game.localModifiedMs)}) sẽ thay save ở ${parted.length} chỗ kia. Bản ở đó được cất lại, lấy lại được ở mục Theo dõi save.`}
        strOKButtonText="Dùng chung"
        strCancelButtonText="Không"
        onOK={() => act(shareSave(game.game), "Mọi chỗ đã dùng chung một save.")}
      />,
    );
  return (
    <>
      <Title>Một save cho mọi bản</Title>
      {together.length > 0 && <div style={minor}>{`Lần đồng bộ trước ghi nhận ${together.length + 1} vị trí dùng chung.`}</div>}
      {together.map((path) => <div key={path} style={{ ...minor, overflowWrap: "anywhere" }}>{short(path)}</div>)}
      {parted.length > 0 && (
        <>
          <div style={{ ...minor, marginTop: "8px" }}>Có save khác ở đây, app chưa ghi đè:</div>
          {parted.map((path) => <div key={path} style={{ ...minor, overflowWrap: "anywhere" }}>{short(path)}</div>)}
          <Focusable style={{ marginTop: "8px" }}>
            <DialogButton disabled={working} onClick={all}>Dùng save này cho mọi chỗ</DialogButton>
          </Focusable>
        </>
      )}
    </>
  );
}

/** The same game, run as another account, looks in another numbered folder:
 * the save of one is brought into the other's. */
function Numbers({ game, working, act }: { game: Game; working: boolean; act: (work: Promise<Answer>, text: string) => Promise<void> | void }) {
  const [groups, setGroups] = useState<Numbered[][]>([]);
  const [from, setFrom] = useState<Numbered>();
  useEffect(() => {
    if (game.places.length) getIds(game.game).then((answer) => setGroups(answer.ids ?? []), () => undefined);
  }, []);
  const group = groups.find((one) => !from || one.some((id) => id.path === from.path)) ?? [];
  const wrong = groups.flat().filter((one) => one.inside && one.inside !== one.id);
  const mend = wrong.map((one) => (
    <DialogButton key={one.path} disabled={working} style={{ textAlign: "left" }} onClick={() => act(carrySave(game.game, one.path, one.path), "Đã sửa ID trong save. Mở game kiểm tra lại.")}>
      <div>Sửa ID trong save cho khớp {one.id}</div>
      <div style={minor}>File đang ghi ID {one.inside}, game sẽ không mở. App cất bản cũ trước khi sửa.</div>
    </DialogButton>
  ));
  if (group.length < 2) return mend.length ? <Focusable style={{ ...column, marginTop: "12px" }}>{mend}</Focusable> : null;
  const words = (one: Numbered) => (one.files ? `${one.files} file, ${size(one.size)}, ${ago(one.modifiedMs)}` : "Trống");
  const bring = (to: Numbered) =>
    new Promise<void>((over) =>
      showModal(
        <ConfirmModal
          strTitle={`Chép save từ ID ${from!.id} sang ${to.id}?`}
          strDescription={`Save đang có ở ${to.id} được cất lại, đổi ý lấy lại được ở mục Theo dõi save. Save ở ${from!.id} giữ nguyên.${from!.inside ? " Game này ghi ID trong file save, app sửa luôn cho khớp." : ""}`}
          strOKButtonText="Chép"
          strCancelButtonText="Không"
          onOK={async () => {
            await act(carrySave(game.game, from!.path, to.path), `Đã chép save sang ID ${to.id}.`);
            over();
          }}
          onCancel={() => over()}
        />,
      ),
    );
  return (
    <>
      <Title>{from ? `Chép ID ${from.id} sang đâu?` : "Chép save sang ID khác"}</Title>
      <div style={{ ...minor, marginBottom: "8px" }}>{from ? "Chọn ID mà game đang dùng." : "Dùng khi vào game không thấy save. Chọn ID đang có save cũ."}</div>
      <Focusable style={column}>
        {!from && mend}
        {group
          .filter((one) => (from ? one.path !== from.path : one.files > 0))
          .map((one) => (
            <DialogButton key={one.path} disabled={working} style={{ textAlign: "left" }} onClick={() => (from ? bring(one) : setFrom(one))}>
              <div>ID {one.id}</div>
              <div style={minor}>{words(one)}</div>
            </DialogButton>
          ))}
        {from && <DialogButton onClick={() => setFrom(undefined)}>Chọn lại</DialogButton>}
      </Focusable>
    </>
  );
}

/** Where the save is, under which account, and what became of it. */
function Track({
  game,
  working,
  act,
}: {
  game: Game;
  working: boolean;
  act: (work: Promise<Answer>, text: string) => void;
}) {
  const [traces, setTraces] = useState<Trace[]>([]);
  useEffect(() => {
    getTraces()
      .then((answer) => setTraces((answer.traces ?? []).filter((one) => one.game === game.game)))
      .catch(() => undefined);
  }, []);
  const back = (one: Trace) =>
    showModal(
      <ConfirmModal
        strTitle={game.title}
        strDescription={`Lấy lại save của máy này như trước lúc ${time(one.atMs)}? Save hiện tại cũng được giữ lại, đổi ý thì lấy lại được.`}
        strOKButtonText="Lấy lại"
        strCancelButtonText="Hủy"
        onOK={() => act(takeBack(game.game, one.backup ?? ""), "Đã lấy lại save trước đó.")}
      />,
    );
  return (
    <>
      <Title>Theo dõi save</Title>
      <div style={{ ...minor, marginBottom: "8px", overflowWrap: "anywhere" }}>
        {game.places.length ? `Đang lưu ở ${game.places.map(short).join(", ")}` : "Chưa có save trên máy này"}
        {game.account ? `. ID đang dùng: ${game.account}` : ""}
        {game.moved ? ". App tự thấy chỗ này khi bạn chơi" : ""}.
      </div>
      <Focusable style={column}>
        {traces.slice(0, 12).map((one) =>
          one.backup || one.what === "unsure" ? (
            <DialogButton
              key={`${one.atMs}${one.what}`}
              disabled={working}
              style={{ textAlign: "left" }}
              onClick={() =>
                one.backup ? back(one) : act(setFolders(game.game, [one.to]), "Đã nhận chỗ save này.")
              }
            >
              <div>{one.backup ? "Lấy lại save trước lúc này" : "Đúng, đây là chỗ save"}</div>
              <div style={minor}>
                {time(one.atMs)}: {describeTrace(one)}
              </div>
            </DialogButton>
          ) : (
            <div key={`${one.atMs}${one.what}`} style={{ ...minor, overflowWrap: "anywhere" }}>
              {time(one.atMs)}: {describeTrace(one)}
            </div>
          ),
        )}
        {!traces.length && <div style={minor}>Chưa có thay đổi nào.</div>}
      </Focusable>
    </>
  );
}

const startLearn = callable<[string,string,string],Answer>("learn_start");
type LearnPreview = {root:string; device:string; count:number; changes:string[]; token:string; error?:string};
const checkLearn = callable<[string],LearnPreview>("learn_check");

const inspectSource = callable<[string,string,string,Record<string, never>],Inside>("look_into");
const detailStyle = {whiteSpace:"normal", overflowWrap:"anywhere", textAlign:"left", fontSize:13, lineHeight:"19px"} as const;
const cardStyle = {...detailStyle, height:"auto", minHeight:48, padding:"10px 14px", scrollMarginBlock:65} as const;
const exact = (n:number) => n ? new Date(n).toLocaleString("vi-VN",{
  day:"2-digit",month:"2-digit",year:"numeric",hour:"2-digit",minute:"2-digit",second:"2-digit",hourCycle:"h23",
}) : "Chưa rõ giờ";
const bytes = (n:number) => n.toLocaleString("vi-VN")+" byte";

function SourceDetails({game,v,other,begin}:{game:Game; v:Version; other?:Version; begin:()=>void}){
  const [info,setInfo]=useState<Inside>();
  const [error,fail]=useState("");
  const [limit,more]=useState(8);
  const [retry,again]=useState(0);
  useEffect(()=>{
    let active=true;
    setInfo(undefined);fail("");
    inspectSource(game.game,game.system,v.id,{}).then(r=>{
      if(!active)return;
      if(r?.error || !Array.isArray(r?.spots))fail(r?.error?explain(r.error):"Chưa đọc được bản này.");
      else setInfo(r);
    }).catch(()=>{if(active)fail("Không đọc được chi tiết. Kiểm tra kết nối rồi thử lại.");});
    return ()=>{active=false;};
  },[game.game,game.system,v.id,retry]);
  const files=(info?.spots??[]).flatMap(s=>s.files.map(f=>({...f,at:s.at}))).sort((a,b)=>b.modifiedMs-a.modifiedMs);
  const count=(state:string)=>files.filter(f=>f.state===state).length;
  return <Focusable style={{...column,...detailStyle,background:"#162435",borderRadius:10,padding:12}}>
    <div>Mã bản sao lưu · {v.id}</div>
    <div>{bytes(v.size)} · {game.system}</div>
    {other && <DialogButton style={cardStyle} onClick={()=>showModal(<Compare game={game} older={other.createdMs<=v.createdMs?other:v} newer={other.createdMs<=v.createdMs?v:other}/>)}>
      So với bản {other.device} · {exact(other.createdMs)}
    </DialogButton>}
    {error ? <><div style={{color:AMBER}}>{error}</div><DialogButton onClick={()=>again(retry+1)}>Thử lại</DialogButton></> :
      !info ? <div>Đang đọc thông tin file…</div> : <>
      {info.spots.map(s=><div key={s.at}>
        <div style={{color:BLUE}}>Nguồn {s.at+1}{s.savedId?" · ID "+s.savedId:""}</div>
        <div>{s.place}</div>
        <div>Vị trí dự kiến trên máy · {s.folder || "Chưa xác định"}</div>
        {s.error && <div style={{color:AMBER}}>{explain(s.error)}</div>}
      </div>)}
      <div>So với vị trí dự kiến · {count("same")} trùng · {count("changed")} khác · {count("new")} mới · {count("")} chưa rõ</div>
      {info.running && <div style={{color:AMBER}}>Đóng game rồi mở lại chi tiết.</div>}
      {files.length>0 && <div>File ghi gần nhất · {exact(files[0].modifiedMs)}</div>}
      <DialogButton style={cardStyle} disabled={info.running || !files.length} onClick={begin}>Chọn bản này để học vị trí</DialogButton>
      {files.slice(0,limit).map((f,i)=><div key={i} style={{borderTop:"1px solid #ffffff30",paddingTop:6}}>
        <div>{f.relative}</div>
        <div style={{color:f.state==="changed"?AMBER:"#cad7e8"}}>{({same:"Trùng",changed:"Khác",new:"Mới","":"Chưa rõ"})[f.state]} · {exact(f.modifiedMs)} · {bytes(f.size)}</div>
      </div>)}
      {files.length>limit && <DialogButton onClick={()=>more(limit+12)}>Xem thêm file ({files.length-limit})</DialogButton>}
    </>}
  </Focusable>;
}

function LearnPicker({game, act}: {game:Game; act:(work:Promise<Answer>,text:string)=>void}) {
  const [open,setOpen]=useState(false);
  const [picked,pick]=useState("");
  if(!game.versions.length)return null;
  const list=[...game.versions].sort((a,b)=>b.createdMs-a.createdMs || a.id.localeCompare(b.id));
  const heads=list.filter(v=>v.newest).length;
  return <Focusable style={{...column,marginTop:12}}>
    <DialogButton style={cardStyle} onClick={()=>{setOpen(!open);pick("");}}>{open?"Đóng danh sách nguồn":"Học vị trí save"}</DialogButton>
    {open && <>
      <div style={detailStyle}>{list.length} bản sao lưu · Giờ trên máy. Chọn để xem file trước. Bản sao lưu mới nhất có thể là lần chơi mới.</div>
      {heads>1 && <div style={{...detailStyle,color:AMBER}}>Có {heads} nhánh tiến độ. Hãy so sánh trước khi chọn.</div>}
      {list.map((v,i)=>{
        const selected=picked===v.id;
        const title="Bản "+(i+1)+" · "+v.device+" · "+exact(v.createdMs);
        const other=list[i===0?1:0];
        return <Focusable key={v.id} style={column}>
          <DialogButton style={{...cardStyle,border:selected?"2px solid "+GREEN:"1px solid #ffffff35"}}
            onClick={()=>pick(selected?"":v.id)}>
            <div style={detailStyle}>
              <div style={{fontWeight:700}}>{title}</div>
              <div>{v.files} file · {size(v.size)} · #{v.id.slice(-8)}{v.newest?(heads>1?" · Đầu nhánh":" · Mới nhất"):""}{v.pinned?" · Đã ghim":""}</div>
              {v.note && <div>Ghi chú · {v.note}</div>}
              <div>{selected?"Thu gọn":"Xem chi tiết và so sánh"}</div>
            </div>
          </DialogButton>
          {selected && <SourceDetails game={game} v={v} other={other} begin={()=>showModal(<ConfirmModal strTitle="Học vị trí save?" strDescription={game.title+" · "+title+" · "+bytes(v.size)+" · #"+v.id.slice(-8)+". Đóng game trước. Tạm dừng đồng bộ. Khi kết thúc, app chỉ tự bật lại nếu khớp bản Drive hiện tại. Đợi báo sẵn sàng rồi mở game. Chưa ghi đè ở bước này."} strOKButtonText="Bắt đầu dò" strCancelButtonText="Hủy" onOK={()=>act(startLearn(game.game,game.system,v.id),"Đang chuẩn bị. Tự đồng bộ đã tắt.")}/>)}/>}
        </Focusable>
      })}
    </>}
  </Focusable>;
}
function LearnResult({end,now}:{end:()=>Promise<void>;now:Finding}){
  const [attempt,setAttempt]=useState(0);
  const [copied,finish]=useState(false);
  const [details,show]=useState(false);
  const options=now.places.filter(p=>p.payload&&p.likely);
  const reason=!options.length?"Chưa thấy thư mục có dữ liệu tiến độ phù hợp.":options.length>1?"Có "+options.length+" nơi có thể chứa tiến độ. Chưa chọn đích.":!options[0].sure?"Chưa xác nhận game ghi vào thư mục này.":"Có một vị trí phù hợp. Cần so sánh với bản nguồn.";

  const [preview,setPreview]=useState<LearnPreview>();
  const [busy,setBusy]=useState(false);
  const [text,setText]=useState("");
  const run=async(token:string)=>{
    if(busy||copied)return;
    setBusy(true);setAttempt(n=>n+1);setText(token?"Đang sao lưu và chép…":"Đang so sánh với bản nguồn…");
    try{
      const result=await checkLearn(token);
      setPreview(undefined);
      if(result.error){setText(result.error);return;}
      if(token){finish(true);setText("Đã chép và kiểm tra file. Mở Load Game để thử. Bản cũ ở lịch sử save.");return;}
      setPreview(result);
      setText(result.changes.length?result.device+" → "+result.root+" · Thay "+result.changes.length+"/"+result.count+" file · "+result.changes.slice(0,4).join(", "):"Nội dung trùng khớp. Không cần chép.");
    }catch{setPreview(undefined);setText(token?"Mất kết nối. Hãy kiểm tra lại file trên máy trước khi thử tiếp.":"Không đọc được kết quả. Chưa yêu cầu chép file.");}finally{setBusy(false);}
  };
  useEffect(()=>{if(options.length===1&&options[0].sure)void run("");},[]);
  return <PanelSectionRow><Focusable style={column}>
    <div role="status" style={{...detailStyle,background:"#142333",borderLeft:"3px solid "+(copied?GREEN:busy?BLUE:AMBER),borderRadius:9,padding:10}}>
      <b>{busy?"Đang xử lý":copied?"Đã chép":preview?preview.changes.length?"Chờ bạn xác nhận":"Nội dung giống nhau":attempt?"Kiểm tra lần "+attempt+" · Dừng trước khi chép":"Chưa chép save"}</b>
      {!preview&&!copied&&<div>{reason}</div>}
      {text&&<div style={{marginTop:5}}>{text}</div>}
      {!!attempt&&!busy&&!preview&&!copied&&<div style={{marginTop:6}}>Xem đường dẫn bên dưới. Nếu chưa rõ, kết thúc học rồi dò lại bằng một lần lưu vào ô trống.</div>}
    </div>
    {!copied&&(preview?.changes.length?<DialogButton style={cardStyle} disabled={busy} onClick={()=>showModal(<ConfirmModal strTitle="Đúng tài khoản và phiên bản?" strDescription={text} strOKButtonText="Sao lưu và chép" strCancelButtonText="Hủy" onOK={()=>run(preview.token)}/>)}>Sao lưu và chép</DialogButton>:<DialogButton style={cardStyle} disabled={busy} onClick={()=>{show(true);void run("")}}>{busy?"Đang kiểm tra…":attempt?"Kiểm tra lại":"Kiểm tra file"}</DialogButton>)}
    <DialogButton style={cardStyle} onClick={()=>show(!details)}>{details?"Thu gọn":"Xem chi tiết"} · {now.places.length} vị trí đã dò</DialogButton>
    {details&&now.places.map((p,i)=><div key={p.path+i} style={{...detailStyle,padding:10,borderRadius:8,background:"#ffffff10"}}>
      <b>{i+1} · {!p.payload?"Chưa thấy dữ liệu tiến độ":!p.likely?"Ít khả năng là save":!p.sure?"Chưa xác minh game ghi":"Có dấu hiệu game ghi save"}</b>
      <div>{p.path}</div>
      <div style={{opacity:.8}}>{p.files.length} file được ghi nhận</div>
      {p.files.map(f=><div key={f}>• {f}</div>)}
    </div>)}
    {details&&preview&&preview.changes.map(f=><div style={detailStyle} key={f}>Sẽ thay · {f}</div>)}
    <DialogButton disabled={busy} onClick={end}>Kết thúc học</DialogButton>
  </Focusable></PanelSectionRow>
}

export function GameModal({ game: initial, closeModal, done }: { game: Game; closeModal?: () => void; done: () => void }) {
  const [game,update]=useState(initial);
  const [scanning,scan]=useState(false);
  const [notice,report]=useState("");
  const [places,showPlaces]=useState<PlaceState[]>([]);
  const [checked,stamp]=useState(0);
  const [locations,details]=useState<boolean|undefined>();
  const [advanced,toggle]=useState(false);
  const [expanded,expand]=useState("");
  const [readAt,setReadAt]=useState(0);
  const [failed,fail]=useState(false);
  const [missingGame,lost]=useState(false);
  const allPaths=Array.from(new Set([...game.places,...(game.together??[]),...(game.parted??[]),...(game.copies??[]).map(c=>c.prefix)])).filter(p=>p.startsWith("/") && p!=="/");
  const paths=allPaths.slice(0,12);
  const pathKey=JSON.stringify(paths);
  useEffect(()=>{
    let closed=false;
    setReadAt(0);showPlaces([]);
    let timer:ReturnType<typeof setTimeout>;
    const read=async()=>{
      try {
        const result:PlaceState[]=paths.length ? await placeStates(paths) : [];
        if(!closed){
          const ok=Array.isArray(result) && paths.every(path=>result.some(r=>r.path===path));
          fail(!ok);showPlaces(Array.isArray(result)?result:[]);setReadAt(Date.now());
        }
      } catch { if(!closed){showPlaces([]);fail(true);setReadAt(Date.now());} }
      if(!closed)timer=setTimeout(read,5000);
    };
    void read();
    return ()=>{closed=true;clearTimeout(timer);};
  },[pathKey,checked]);
  const rescan=async()=>{
    if(scanning)return;
    scan(true);report("");
    try{
      const result=await scanStatus();
      if(result.error){report(explain(result.error));return;}
      const fresh=result.games?.find(g=>g.game===initial.game && g.system===initial.system);
      lost(!fresh);
      if(!fresh){done();report("Lượt quét này không còn thấy game. Các bản bên dưới là lịch sử cũ.");return;}
      update(fresh);
      report(result.offline ? "Đã quét máy. Chưa xác minh được Drive." : "Đã quét lại. Không chép hay khôi phục save.");
      done();
    }catch{ report("Chưa quét lại được. Hãy đóng game và thử lại."); }
    finally{stamp(Date.now());scan(false);}
  };
  const missing=places.some(p=>p.state!=="ok");
  const fewer=game.localFiles>0 && places.length>0 && game.places.every(p=>places.some(x=>x.path===p)) && places.filter(p=>game.places.includes(p.path)).reduce((n,p)=>n+p.count,0)<game.localFiles;
  const unique=Array.from(new Map(places.filter(p=>p.state==="ok"&&!p.prefixOnly&&p.count>0).map(p=>[p.real||p.path,p])).values());
  const stale=missingGame||missing||fewer||(game.copies??[]).some(c=>places.some(p=>!p.prefixOnly&&p.path===c.prefix && p.count<c.files));
  const incomplete=failed||!readAt||allPaths.length>paths.length||!unique.length||scanning;
  const safe=!stale&&!incomplete;
  const diskText=!readAt?"Đang kiểm tra…":failed?"Chưa đọc đủ vị trí":!paths.length?"Chưa có đường dẫn":unique.length?unique.length+" thư mục có file":"Chưa thấy file save";
  const panel={...detailStyle,background:"#152331",borderRadius:12,padding:12,marginBottom:10};


  const { working, act } = useAction(game.title, done, closeModal);
  const heads=game.versions.filter(v=>v.newest);
  const newest=heads.length===1?heads[0]:undefined;
  const unlinked = game.status === "needs-confirmation" || game.status === "ignored";
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div style={{...detailStyle, paddingBlock:10}}>
        <div style={{fontSize:20,lineHeight:"26px",fontWeight:700,marginBottom:6}}>{game.title}</div>
        <div style={{display:"grid",gridTemplateColumns:"repeat(auto-fit,minmax(min(100%,210px),1fr))",gap:8}}>
          <div style={{...panel,borderLeft:"3px solid "+(safe?GREEN:AMBER)}}>
            <b>Trên máy</b><div>{diskText}</div>
            <div style={minor}>{readAt&&!failed?"Kiểm tra lúc "+new Date(readAt).toLocaleTimeString("vi-VN"):"Chưa xác minh"}</div>
          </div>
          <div style={{...panel,borderLeft:"3px solid "+BLUE}}>
            <b>Google Drive</b><div>{game.versions.length} bản trong danh sách</div>
            <div style={minor}>{newest?newest.device+" · "+bytes(newest.size)+" · "+exact(newest.createdMs)+" · #"+newest.id.slice(-8):heads.length>1?heads.length+" nhánh tiến độ":game.versions.length?"Chưa xác minh bản hiện tại":"Chưa thấy bản sao lưu"}</div>
          </div>
        </div>
        {(stale||!unique.length)&&readAt>0&&<div style={minor}>Xóa Proton không xóa lịch sử trên Drive. Kiểm tra thiết bị và thời điểm trước khi khôi phục.</div>}
      </div>
      {heads.length>1&&<div style={{...panel,color:AMBER}}>Nhiều tiến độ khác nhau. So sánh trong Lịch sử trước khi chọn. Chưa tự chọn nguồn.</div>}
      {working && <Doing />}
      <Focusable style={column}>
        <DialogButton style={cardStyle} disabled={working||scanning} onClick={rescan}>{scanning?"Đang quét…":"Quét lại save · không ghi đè"}</DialogButton>
        {notice && <div style={detailStyle}>{notice}</div>}
        {stale && <div style={{...detailStyle,color:AMBER}}>Vị trí save đã thay đổi hoặc không đọc được. Chưa nên đổi nguồn. Kiểm tra các đường dẫn bên dưới.</div>}
        {allPaths.length>paths.length && <div>Chỉ kiểm tra 12 trong {allPaths.length} vị trí.</div>}
        {!!places.length&&<DialogButton style={cardStyle} onClick={()=>details(!(locations??stale))}>{(locations??stale)?"Thu gọn vị trí":"Chi tiết trên máy"} · {places.length} đường dẫn</DialogButton>}
        {(locations??stale)&&places.map((p,i)=>{
          const proton=prefixId(p.path);
          const account=p.path.match(/\/users\/(\d+)\//i)?.[1];
          const same=places.findIndex(o=>(o.real||o.path)===(p.real||p.path));
          const title=p.state==="gone"?"Đã mất đường dẫn":p.state!=="ok"?REASONS[p.state]?.[0]:p.prefixOnly?"Còn thư mục Proton · chưa xác minh save":same<i?"Trùng thư mục "+(same+1):p.count+" file · "+size(p.bytes);
          return <Focusable key={p.path} style={{...panel,marginBottom:0}}>
            <div style={{fontWeight:700,color:p.state==="ok"?undefined:AMBER}}>{i+1}. {title}</div>
            <div>{[proton?"Proton "+proton:"Ngoài đường dẫn compatdata",account?"ID game "+account:"",p.newestMs?"Sửa "+exact(p.newestMs):""].filter(Boolean).join(" · ")}</div>
            <div style={{...detailStyle,opacity:.8}}>{p.path}</div>
            {p.real && p.real!==p.path && <div style={{color:BLUE}}>Trỏ tới {p.real}</div>}
            {!!p.files?.length && <DialogButton style={cardStyle} onClick={()=>expand(expanded===p.path?"":p.path)}>{expanded===p.path?"Thu gọn":"Xem "+p.files.length+" file gần nhất"}</DialogButton>}
            {expanded===p.path && p.files?.map(f=><div key={f.name} style={{...detailStyle,paddingBlock:4,borderBottom:"1px solid #ffffff26"}}>{f.name} · {size(f.bytes)} · {exact(f.modifiedMs)}</div>)}
          </Focusable>
        })}
      </Focusable>
      <Title>Học vị trí từ bản sao lưu</Title>
      <LearnPicker game={game} act={act} />
      {!game.localFiles && <WhyMissing paths={game.places} />}
      {unlinked && (
        <Focusable style={{ marginTop: "12px" }}>
          <DialogButton disabled={working} onClick={() => act(confirm([game.game]), "Đã xác nhận.")}>
            <FaCheck /> Đúng là save của game này
          </DialogButton>
        </Focusable>
      )}
      {!missingGame && !failed && !scanning && !game.parted?.length && ["local-missing", "cloud-newer"].includes(game.status) && newest && (
        <Focusable style={{ marginTop: "12px" }}>
          <DialogButton disabled={working} onClick={() => showModal(<ConfirmModal strTitle="Khôi phục từ Drive?" strDescription={newest.device+" · "+bytes(newest.size)+" · "+exact(newest.createdMs)+" · #"+newest.id.slice(-8)+" · Có thể thay file trên máy."} strOKButtonText="Khôi phục" strCancelButtonText="Hủy" onOK={()=>act(choose(game.game, game.system, newest.id), "Đã khôi phục. Mở game kiểm tra đúng chỗ chưa.")}/>)}>
            <div>Khôi phục từ Drive</div>
            <div style={minor}>{newest.device}, {ago(newest.createdMs)}, {newest.files} file, {size(newest.size)}</div>
          </DialogButton>
        </Focusable>
      )}
      {game.status === "not-installed" && game.message !== "other-kind" && <div style={{ ...minor, marginTop: "8px" }}>Chưa cài game này. Cài và mở game một lần, app sẽ có chỗ để chép save vào.</div>}
      <Title>Lịch sử</Title>
      <div style={panel}>Lần quét gần nhất · {WORDS[game.status]} · {game.localFiles} file trên máy lúc quét
        {game.message && <div>{explain(game.message)}</div>}
      </div>
      {!unlinked && <Versions key={String(checked)} hideLocal={!safe} game={game} working={working||scanning} act={act} done={done} />}
      <Focusable style={{marginTop:14}}><DialogButton style={cardStyle} onClick={()=>toggle(!advanced)}>{advanced?"Ẩn tùy chọn":"Quản lý vị trí và đồng bộ"}</DialogButton></Focusable>
      {advanced && <>
      {safe && <Copies game={game} working={working} act={act} />}
      {safe && <Together game={game} working={working} act={act} />}
      <Numbers game={game} working={working} act={act} />
      <Track game={game} working={working} act={act} />

      <Places
        game={game.game}
        title={game.title}
        paths={game.places}
        chosen
        working={working}
        act={act}
        closeModal={closeModal}
      />
      {!unlinked && (
        <Focusable style={{ marginTop: "16px" }}>
          <DialogButton
            disabled={working}
            onClick={async () => {
              const file = await openFilePicker(FILE as any, "/home", true, true, undefined, ["zip"]).catch(() => undefined);
              if (file) await act(fromBackup(file.realpath || file.path, game.game), "Đã đưa bản này lên Drive. Chọn bản muốn chơi ở trên.");
            }}
          >
            Thêm bản save từ backup Ludusavi (.zip)
          </DialogButton>
        </Focusable>
      )}
      {game.status !== "ignored" && (
        <Focusable style={{ marginTop: "16px" }}>
          <DialogButton disabled={working} onClick={() => act(ignore(game.game), "Đã bỏ qua.")}>
            Không đồng bộ game này
          </DialogButton>
        </Focusable>
      )}
      </>}
    </ModalRoot>
  );
}

export function MissingModal({ game, closeModal, done }: { game: Missing; closeModal?: () => void; done: () => void }) {
  const { working, act } = useAction(game.title, done, closeModal);
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{game.title}</div>
      <div>Chưa biết game này lưu ở đâu.</div>
      {working && <Doing />}
      {game.suggested.length > 0 && (
        <>
          <Title>Vừa ghi khi bạn chơi</Title>
          <Focusable style={column}>
            <PlaceList paths={game.suggested} working={working} use={(paths) => void act(setFolders(game.game, paths), "Đã nhận vị trí save.")} />
          </Focusable>
        </>
      )}
      <Places
        game={game.game}
        title={game.title}
        paths={[]}
        chosen={false}
        working={working}
        act={act}
        closeModal={closeModal}
      />
    </ModalRoot>
  );
}

export function UnknownModal(props: {
  save: Unknown;
  games: Game[];
  missing: Missing[];
  closeModal?: () => void;
  done: () => void;
}) {
  const { save, games, missing } = props;
  const { working, act } = useAction(save.name, props.done, props.closeModal);
  const known = [
    ...missing.map((game) => ({ id: game.game, title: game.title, places: [] as string[] })),
    ...games.map((game) => ({ id: game.game, title: game.title, places: game.places })),
  ].filter((game, at, all) => all.findIndex((other) => other.id === game.id) === at);
  known.sort((a, b) => Number(b.title === save.maybe) - Number(a.title === save.maybe));
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>Save này của game nào?</div>
      <div style={{ fontSize: "12px", wordBreak: "break-all" }}>{short(save.path)}</div>
      <div style={{ ...minor, margin: "4px 0 12px" }}>
        {save.files} file, {size(save.size)}, {ago(save.modifiedMs)}
      </div>
      {working && <Doing />}
      <Focusable style={column}>
        {known.map((game) => (
          <DialogButton
            key={game.id}
            disabled={working}
            onClick={() => act(setFolders(game.id, [...game.places, save.path]), `Đã gán cho ${game.title}.`)}
          >
            {game.title}
          </DialogButton>
        ))}
        {!known.length && <div>Chưa có game nào để gán.</div>}
      </Focusable>
    </ModalRoot>
  );
}

/** The search while playing: it goes on when this page is closed. */
export function FindCard({ done }: { done: () => void }) {
  const [now, setNow] = useState<Finding>();
  const [closed, setClosed] = useState(false);
  const look = useCallback(async () => {
    setNow(await getFinding().catch(() => undefined));
  }, []);
  useEffect(() => {
    look();
    const listener = addEventListener<[Finding]>("finding", (finding) => {
      setClosed(false);
      setNow(finding);
    });
    return () => {
      removeEventListener("finding", listener);
    };
  }, [look]);
  if (!now?.game || closed || now.step === "stopped") return null;
  const end = async () => {
    const wasLearning=now.learning;
    const answer=await stopFinding().catch(()=>({error:"Chưa kết thúc được. Hãy thử lại.",resumed:false}));
    if(answer?.error){say(now.title,answer.error);return;}
    setClosed(true);done();
    if(wasLearning)say(now.title,answer?.resumed?"Đã khớp bản Drive và bật lại đồng bộ.":"Đồng bộ vẫn tắt. Kiểm tra nguồn rồi bật trong Cài đặt đồng bộ.");
  };
  const use = async (paths: string[]) => {
    const answer = await setFolders(now.game, paths);
    say(now.title, answer?.error ? explain(answer.error) : "Đã nhận chỗ save.");
    if (answer?.error) return;
    await end();
    done();
  };
  const learning = now.learning;
  const likely = now.places.filter((place) => place.likely).map((place) => place.path);
  const cards = {
    preparing: ["Đang chuẩn bị", "Ghi nhớ hiện trạng, chờ một chút rồi mới mở game."],
    waiting: ["Giờ mở game đi", "Vào game và lưu một lần. App đang theo dõi."],
    playing: ["Đang theo dõi game", "Hãy lưu trong game. Chưa thấy file save nào."],
    found: ["Đã tìm thấy save", now.running ? "Bạn có thể đóng game." : "Bấm dưới để dùng chỗ này."],
    nothing: ["Chưa thấy save", "Chọn một chỗ khả nghi bên dưới, hoặc tự chọn thư mục."],
  }[now.step];
  if(learning && now.step==="nothing") cards[1]="Lượt dò đã kết thúc. Chưa chép bản nguồn. Chọn Kết thúc học rồi dò lại khi game đã đóng.";
  if(learning&&now.step==="found")cards[0]=now.running?"Đã thấy file thay đổi":"Đã dò xong · "+now.places.length+" vị trí";
  const color = now.step === "found" ? learning?BLUE:GREEN : now.step === "nothing" ? AMBER : BLUE;
  return (
    <PanelSection>
      <PanelSectionRow>
        <Hero
          color={color}
          icon={now.step === "found" && !learning ? <FaCheck /> : now.step === "playing" ? <FaGamepad /> : <FaSearch />}
          title={cards[0]}
          text={now.title}
          detail={learning ? "Tự đồng bộ đang tắt. "+(now.running?"Lưu ở slot trống rồi thoát game.":now.step==="found"?"Game đã đóng.":cards[1]) : cards[1]}
        >
          {color === BLUE && now.step!=="found" && <Bar color={BLUE} />}
        </Hero>
      </PanelSectionRow>
      {!learning && ["found", "nothing"].includes(now.step) && <PlaceList paths={now.places.map((place) => place.path)} likely={likely} use={use} />}
      {learning && !now.running && now.step==="found" ? <LearnResult key={JSON.stringify([now.game,now.places])} now={now} end={end}/> : <PanelSectionRow>
        <ButtonItem layout="below" onClick={end}>
          {learning ? "Kết thúc học" : now.step === "nothing" || now.step === "found" ? "Đóng" : "Dừng tìm"}
        </ButtonItem>
      </PanelSectionRow>}
    </PanelSection>
  );
}
