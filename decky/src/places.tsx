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
  takeBack,
  time,
  useCopy,
} from "./shared";
import { Styles } from "./theme";
import { Versions } from "./versions";
import type { Copy, Finding, Game, Missing, Trace, Unknown } from "./shared";

type Answer = { error?: string } | void;

export interface PlaceState {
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
  empty: ["Chưa lưu lần đầu", "Thư mục đã có nhưng game chưa ghi save. Hãy lưu một lần trong game."],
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
  const copies = game.copies ?? [];
  if (copies.length < 2) return null;
  const newest = Math.max(...copies.map((copy) => copy.modifiedMs));
  // one folder with a folder for each account, not several prefixes
  const accounts = copies.every((copy) => !/compatdata|[\\/]pfx$/.test(copy.prefix) && /[\\/][\da-f_-]*\d[\da-f_-]*$/i.test(copy.prefix));
  const label = (copy: Copy) =>
    `${ago(copy.modifiedMs)}, ${copy.files} file, ${size(copy.size)}${copy.modifiedMs === newest ? ", chơi gần nhất" : ""}`;
  return (
    <>
      <Title>Có {copies.length} bản save trên máy này</Title>
      <div style={{ ...minor, marginBottom: "8px" }}>
        {accounts
          ? "Mỗi thư mục số là một ID mà game từng chạy. App tự dùng ID chơi gần nhất và chép save từ máy kia vào đó. Nếu sai thì chọn lại ở đây."
          : "Mỗi lần thêm lại game vào Steam là một bản mới. App chỉ đồng bộ một bản, các bản kia vẫn nằm yên."}
      </div>
      <Focusable style={column}>
        {copies.map((copy) => (
          <DialogButton
            key={copy.prefix}
            disabled={working || copy.used}
            style={{ textAlign: "left", border: copy.used ? `1px solid ${GREEN}` : undefined }}
            onClick={() => act(useCopy(game.game, copy.prefix), "Đã đổi bản save.")}
          >
            <div style={{ color: copy.used ? GREEN : undefined }}>
              {copy.used ? "Đang dùng: " : "Dùng bản này: "}
              {accounts ? `ID ${copy.prefix.split(/[\\/]/).pop()}` : (prefixId(copy.prefix) ?? copy.prefix)}
            </div>
            <div style={minor}>{label(copy)}</div>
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
      {together.length > 0 && <div style={minor}>{`Đang dùng chung ở ${together.length + 1} chỗ. Chơi bản nào cũng có save mới nhất.`}</div>}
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

function LearnPicker({game, act}: {game:Game; act:(work:Promise<Answer>,text:string)=>void}) {
  const [open,setOpen]=useState(false);
  if(!game.versions.length)return null;
  return <Focusable style={column}>
    <DialogButton onClick={()=>setOpen(!open)}>{open?"Đóng danh sách nguồn":"Học vị trí save"}</DialogButton>
    {open && <div style={minor}>Chọn bản cần lấy. Đóng game trước. Tự đồng bộ toàn máy sẽ tắt đến khi bạn bật lại.</div>}
    {open && game.versions.map(v=><DialogButton key={v.id} onClick={()=>showModal(<ConfirmModal strTitle="Học vị trí save?" strDescription={game.title+" · "+v.device+" · "+ago(v.createdMs)+" · Chờ báo sẵn sàng rồi mới mở game."} strOKButtonText="Bắt đầu dò" strCancelButtonText="Hủy" onOK={()=>act(startLearn(game.game,game.system,v.id),"Đang chuẩn bị. Tự đồng bộ đã tắt.")}/>)}>
      {v.device} · {ago(v.createdMs)} · {v.files} file
    </DialogButton>)}
  </Focusable>;
}

function LearnResult({end}:{end:()=>Promise<void>}){
  const [preview,setPreview]=useState<LearnPreview>();
  const [busy,setBusy]=useState(false);
  const [text,setText]=useState("Kiểm tra trước khi thay save.");
  const run=async(token:string)=>{
    setBusy(true);
    try{
      const result=await checkLearn(token);
      setPreview(undefined);
      if(result.error){setText(result.error);return;}
      if(token){setText("Đã kiểm tra file. Mở Load Game để thử. Bản cũ ở lịch sử save.");return;}
      setPreview(result);
      setText(result.changes.length?result.device+" → "+result.root+" · Thay "+result.changes.length+"/"+result.count+" file · "+result.changes.slice(0,4).join(", "):"Nội dung trùng khớp. Không cần chép.");
    }catch{setText("Không đọc được kết quả. Kiểm tra lại trước khi tiếp tục.");}finally{setBusy(false);}
  };
  return <PanelSectionRow><Focusable style={column}>
    <div style={{...minor,wordBreak:"break-word"}}>{text}</div>
    {preview?.changes.length?<DialogButton disabled={busy} onClick={()=>showModal(<ConfirmModal strTitle="Đúng tài khoản và phiên bản?" strDescription={text} strOKButtonText="Sao lưu và chép" strCancelButtonText="Hủy" onOK={()=>run(preview.token)}/>)}>Sao lưu và chép</DialogButton>:<DialogButton disabled={busy} onClick={()=>run("")}>Kiểm tra file</DialogButton>}
    <DialogButton disabled={busy} onClick={end}>Kết thúc học</DialogButton>
  </Focusable></PanelSectionRow>
}

export function GameModal({ game, closeModal, done }: { game: Game; closeModal?: () => void; done: () => void }) {
  const { working, act } = useAction(game.title, done, closeModal);
  const newest = game.versions.find((one) => one.newest) ?? game.versions[0];
  const unlinked = game.status === "needs-confirmation" || game.status === "ignored";
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>{game.title}</div>
      <div>
        {WORDS[game.status]}
        {game.message ? `: ${explain(game.message)}` : ""}
      </div>
      {working && <Doing />}
      <LearnPicker game={game} act={act} />
      {!game.localFiles && <WhyMissing paths={game.places} />}
      {unlinked && (
        <Focusable style={{ marginTop: "12px" }}>
          <DialogButton disabled={working} onClick={() => act(confirm([game.game]), "Đã xác nhận.")}>
            <FaCheck /> Đúng là save của game này
          </DialogButton>
        </Focusable>
      )}
      {["local-missing", "cloud-newer"].includes(game.status) && newest && (
        <Focusable style={{ marginTop: "12px" }}>
          <DialogButton disabled={working} onClick={() => act(choose(game.game, game.system, newest.id), "Đã khôi phục. Mở game kiểm tra đúng chỗ chưa.")}>
            <div>Khôi phục từ Drive</div>
            <div style={minor}>{newest.device}, {ago(newest.createdMs)}, {newest.files} file, {size(newest.size)}</div>
          </DialogButton>
        </Focusable>
      )}
      {game.status === "not-installed" && game.message !== "other-kind" && <div style={{ ...minor, marginTop: "8px" }}>Chưa cài game này. Cài và mở game một lần, app sẽ có chỗ để chép save vào.</div>}
      <Copies game={game} working={working} act={act} />
      <Together game={game} working={working} act={act} />
      <Numbers game={game} working={working} act={act} />
      <Track game={game} working={working} act={act} />
      {!unlinked && <Versions game={game} working={working} act={act} done={done} />}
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
    await stopFinding();
    setClosed(true);
  };
  const use = async (paths: string[]) => {
    const answer = await setFolders(now.game, paths);
    say(now.title, answer?.error ? explain(answer.error) : "Đã nhận chỗ save.");
    if (answer?.error) return;
    await end();
    done();
  };
  const learning = (now as Finding & {learning?:boolean}).learning;
  const likely = now.places.filter((place) => place.likely).map((place) => place.path);
  const cards = {
    preparing: ["Đang chuẩn bị", "Ghi nhớ hiện trạng, chờ một chút rồi mới mở game."],
    waiting: ["Giờ mở game đi", "Vào game và lưu một lần. App đang theo dõi."],
    playing: ["Đang theo dõi game", "Hãy lưu trong game. Chưa thấy file save nào."],
    found: ["Đã tìm thấy save", now.running ? "Bạn có thể đóng game." : "Bấm dưới để dùng chỗ này."],
    nothing: ["Chưa thấy save", "Chọn một chỗ khả nghi bên dưới, hoặc tự chọn thư mục."],
  }[now.step];
  const color = now.step === "found" ? GREEN : now.step === "nothing" ? AMBER : BLUE;
  return (
    <PanelSection>
      <PanelSectionRow>
        <Hero
          color={color}
          icon={now.step === "found" ? <FaCheck /> : now.step === "playing" ? <FaGamepad /> : <FaSearch />}
          title={cards[0]}
          text={now.title}
          detail={learning ? "Tự đồng bộ đang tắt. "+(now.running?"Lưu ở slot trống rồi thoát game.":now.step==="found"?"Game đã đóng.":cards[1]) : cards[1]}
        >
          {color === BLUE && <Bar color={BLUE} />}
        </Hero>
      </PanelSectionRow>
      {!learning && ["found", "nothing"].includes(now.step) && <PlaceList paths={now.places.map((place) => place.path)} likely={likely} use={use} />}
      {learning && !now.running && now.step==="found" ? <LearnResult key={now.game} end={end}/> : <PanelSectionRow>
        <ButtonItem layout="below" onClick={end}>
          {now.step === "nothing" || now.step === "found" ? "Đóng" : "Dừng tìm"}
        </ButtonItem>
      </PanelSectionRow>}
    </PanelSection>
  );
}
