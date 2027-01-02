import { ConfirmModal, Focusable, Menu, MenuItem, ModalRoot, TextField, showContextMenu, showModal, staticClasses } from "@decky/ui";
import { addEventListener, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { LuArrowUp, LuCompass, LuDownload, LuGauge, LuMoon, LuPause, LuPlay, LuPlus, LuRefreshCw, LuTrash2 } from "react-icons/lu";

import { ask, finish, install, jobOf, openInstaller, playShortcut, sameProgram, useProgram } from "./install";
import { pickFile } from "./browse";
import { blockedFile } from "./detect";
import { saveWords } from "./parts";
import { trackFor } from "./track";
import type { StoreGame } from "./install";
import type { Found } from "./data";
import { openAt } from "./folders";
import { change, games, loadDownloads, loadTrophies } from "./data";
import { state as hub } from "./data";
import { screenOff } from "./dark";
import { InstallLine, NumbersLine } from "./numbers";
import { runs } from "./remote";
import { chooseProgram } from "./game";
import { learnTrophies } from "./trophies";
import { usePageActs, ACCENT, Art, Banner, Button, Card, Empty, Facts, GREEN, Graph, Guard, Head, List, ListRow, Meter, SUB, Tabs, Text, line } from "./kit";
import { Box, Icon, Item, Line, PadRow, Pill, Row, T, Thumb } from "./panel";
import { Styles } from "./theme";
import { ago, AMBER, explain, say, size } from "./shared";

/**
 * Finding, downloading and installing games without leaving the menu. Where
 * they come from is up to the user: the sources they added here or on the PC.
 */

interface Way {
  id: number;
  name: string;
  ready: boolean;
}
interface Option {
  id: string;
  title: string;
  source: string;
  size: string | null;
  date: string | null;
  best: number | null;
  ways: Way[];
}
interface Offer {
  installer?: string;
  gone?: boolean;
  programs?: { path: string; below: string; size: number; role: string; why?: string | null }[];
  sure?: boolean;
  total?: number;
}
interface Loading extends StoreGame {
  /** Tells two apart that are of the same game, or of the same name. */
  task: string;
  step: "loading" | "unpack-queued" | "unpacking" | "done" | "ready" | "waiting" | "queued" | "paused";
  bytes?: number | null;
  /** What to start it with; nothing while that is looked for. */
  offer?: Offer | null;
  program?: string | null;
  part: number | null;
  speed: number | null;
  leftMs: number | null;
  size: number | null;
  way: string | null;
  error: string | null;
  /** Of the one that loads now. */
  speeds: number[] | null;
  peak: number | null;
  server: string | null;
  links: number | null;
  seeds: number | null;
  peers: number | null;
  note: "reconnecting" | "checking" | "metadata" | "stalled" | null;
  folder: string | null;
}
interface State {
  sources: { id: string; name: string; url: string; count: number; pending: boolean }[];
  realDebrid: boolean;
  folder: string;
  free: number | null;
  places: { path: string; free: number | null }[];
  speedLimit?: number | null;
  atOnce?: number;
  keepArchives?: boolean;
}
const refused = (answer: any): string | undefined => (answer && typeof answer.error === "string" ? answer.error : undefined);
export async function get<T>(what: string, details: object = {}): Promise<T> {
  const answer = await ask(what, details);
  const error = refused(answer);
  if (error) throw new Error(error);
  return answer as T;
}
export const why = (error: unknown) => explain(error instanceof Error ? error.message : String(error));

/** What was last seen, so that a page that opens again isn't empty. */
const seenLast = new Map<string, unknown>();
/** Asks again whenever the store says that something changed. */
export function useStore<T>(what: string, details: object = {}, everyMs = 0): [T | undefined, string, () => void] {
  const [value, setValue] = useState<T | undefined>(() => seenLast.get(what + JSON.stringify(details)) as T | undefined);
  const [problem, setProblem] = useState("");
  const key = JSON.stringify(details);
  const sequence=useRef(0);
  const pending=useRef(false);
  /** Something was done while the last answer was on its way: it is old. */
  const again=useRef(false);
  const load = useCallback(() => {
    if(pending.current) { again.current=true; return; }
    pending.current=true;
    const ticket=++sequence.current;
    get<T>(what, details).then(
      (next) => {
        if(ticket!==sequence.current) return;
        if (what === "downloads" || what === "state") seenLast.set(what + key, next);
        // the same again draws nothing anew
        setValue((old) => (old !== undefined && JSON.stringify(old) === JSON.stringify(next) ? old : next));
        setProblem("");
      },
      (error) => {if(ticket===sequence.current) setProblem(why(error));},
    ).finally(()=>{
      if(ticket!==sequence.current) return;
      pending.current=false;
      if(again.current) { again.current=false; load(); }
    });
  }, [what, key]);
  useEffect(() => {
    setValue(seenLast.get(what + key) as T | undefined); setProblem("");
    load();
    const said = addEventListener<[{ event: string }]>("store", ({ event }) => what !== "home" && event !== "ready" && load());
    const timer = everyMs ? setInterval(load, everyMs) : undefined;
    return () => {
      sequence.current++; pending.current=false; again.current=false;
      removeEventListener("store", said);
      clearInterval(timer);
    };
  }, [load, everyMs]);
  return [value, problem, load];
}

export const steamOf = (game: StoreGame) => (game.shop === "steam" ? Number(game.objectId) : null);
export const Small = ({ game }: { game: StoreGame }) => (
  <Art
    title={game.title}
    steam={game.shop === "steam" ? Number(game.objectId) : null}
    shape="small"
    style={{ width: "74px", height: "35px", borderRadius: "6px", flex: "none" }}
  />
);

function Typing(props: { title: string; label: string; secret?: boolean; done: (text: string) => void; closeModal?: () => void }) {
  const [text, setText] = useState("");
  const send = () => {
    props.closeModal?.();
    if (text.trim()) props.done(text.trim());
  };
  return (
    <ModalRoot closeModal={props.closeModal}>
      <Styles />
      <div className={staticClasses.Title}>{props.title}</div>
      <TextField
        label={props.label}
        value={text}
        bIsPassword={props.secret}
        focusOnMount
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event: any) => event.key === "Enter" && send()}
      />
      <div style={{ height: "10px" }} />
      <Button main open={send}>
        Xong
      </Button>
    </ModalRoot>
  );
}

export const isWished = (game: StoreGame) => !!hub.settings.wished?.some((one) => one.shop === game.shop && one.objectId === game.objectId);
export const wish = (game: StoreGame) => {
  const rest = (hub.settings.wished ?? []).filter((one) => one.shop !== game.shop || one.objectId !== game.objectId);
  const own = { shop: game.shop, objectId: game.objectId, title: game.title };
  change({ ...hub.settings, wished: isWished(game) ? rest : [own, ...rest].slice(0, 200) });
};

function Ways(props: { game: Found; option: Option; start: (way: Way) => void; closeModal?: () => void }) {
  return (
    <ModalRoot closeModal={props.closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Tải bằng gì?</div>
      <div style={{ fontSize: "13px", margin: "4px 0 10px" }}>{props.option.title}</div>
      <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
        {props.option.ways.map((way) => (
          <Button
            key={way.id}
            main={way.id === props.option.best}
            disabled={!way.ready}
            open={() => {
              props.closeModal?.();
              props.start(way);
            }}
          >
            {way.ready ? way.name : `${way.name}, chưa có tài khoản`}
          </Button>
        ))}
      </div>
    </ModalRoot>
  );
}

let requestedDownload: {shop:string;objectId:string}|undefined;
function openDownload(game:StoreGame, rows:Loading[]){
  requestedDownload={shop:game.shop,objectId:game.objectId};
  seenLast.set("downloads{}",rows);
}
export function GameOptions({ game, started }: { game: Found; started: () => void }) {
  const [answer, problem] = useStore<{ options: Option[]; pending: boolean }>("options", game);
  const [state] = useStore<State>("state");
  const [starting, setStarting] = useState("");
  const start = async (option: Option, way: Way) => {
    setStarting(option.id);
    try {
      const rows=await get<Loading[]>("start", { ...game, option: option.id, way: way.id });
      if(!Array.isArray(rows)||!rows.some(r=>r.shop===game.shop&&r.objectId===game.objectId))throw new Error("missing-task");
      openDownload(game,rows);
      started();
      // it is in the library from now on, with its achievements
      loadDownloads();
      const steam = steamOf(game);
      if (steam) learnTrophies(game.title, steam).then(loadTrophies).catch(() => undefined);
    } catch (error) {
      if(error instanceof Error&&["already-queued","already-paused","already-loading","still-unpacking","awaiting-source","missing-task"].includes(error.message)){
        const rows=await get<Loading[]>("downloads").catch(()=>[]);
        if(Array.isArray(rows)&&rows.some(r=>r.shop===game.shop&&r.objectId===game.objectId)){
          openDownload(game,rows);
          started();
          say(game.title,why(error));
        }else say(game.title,explain("missing-task"));
      }else say(game.title, why(error));
    }
    setStarting("");
  };
  const options = answer?.options ?? [];
  const wished = isWished(game);
  usePageActs({ y: [() => wish(game), wished ? "Bỏ Muốn chơi" : "Muốn chơi"] });
  return (
    <>
      <Banner title={game.title} steam={steamOf(game)}>
        <Text size={17} bold>
          {game.title}
        </Text>
      </Banner>
      {state && (
        <Card>
          <Facts
            list={[
              [size(state.free ?? 0), "Còn trống"],
              [state.realDebrid ? "Real-Debrid" : "Torrent, link thường", "Cách tải"],
            ]}
          />
          <div style={{ height: "7px" }} />
          <Text size={11} color={SUB} wrap>
            Tải vào {state.folder}
          </Text>
        </Card>
      )}
      {!answer && <Empty>{problem || "Đang xem các nguồn"}</Empty>}
      {answer && !options.length && (
        <Empty>
          {answer.pending
            ? "Nguồn tải đang được đọc, chờ một chút."
            : state && !state.sources.length
              ? "Chưa có nguồn tải nào. Thêm ở Khám phá, Nguồn tải."
              : "Nguồn tải của bạn chưa có game này."}
        </Empty>
      )}
      {options.length > 0 && (
        <>
          <Head right={options.length}>Chọn bản để tải</Head>
          <List>
            {options.map((option) => (
              <ListRow
                key={option.id}
                title={option.title}
                text={
                  starting === option.id
                    ? "Đang chuẩn bị link"
                    : [option.size, option.source, option.date ? new Date(option.date).toLocaleDateString("vi-VN") : ""]
                        .filter(Boolean)
                        .join(", ")
                }
                right={<LuDownload color={GREEN} style={{ flex: "none" }} />}
                open={() =>
                  !starting && showModal(<Ways game={game} option={option} start={(way) => start(option, way)} />)
                }
              />
            ))}
          </List>
        </>
      )}
    </>
  );
}

// ---- what is on its way

const left = (ms: number) => {
  const minutes = Math.ceil(ms / 60000);
  return minutes < 60 ? `còn ${minutes} phút` : `còn ${Math.floor(minutes / 60)} giờ ${minutes % 60} phút`;
};

const NOTES = {
  reconnecting: "Mất kết nối, đang nối lại",
  checking: "Đang kiểm tra file đã tải",
  metadata: "Đang lấy thông tin file",
  stalled: "Máy chủ chưa gửi dữ liệu",
};
const WHYS: Record<string, string> = { known: "Đúng file trong danh sách game", product: "File tự ghi tên game này", name: "Tên file khớp tên game", engine: "File chính của Unreal", only: "File chạy duy nhất" };
/** Never more than is known: no size, no percentage. */
const percent = (one: Loading) => (one.part === null || one.part === undefined || (one.step !== "unpacking" && !one.size) ? (one.bytes ? size(one.bytes) : "—") : `${Math.min(100, Math.max(0, Math.floor(one.part * 100)))}%`);

const GONE: Record<string, string> = { hidden: "Bạn đã bấm Ẩn, file vẫn còn", removed: "Đã xóa hoặc hủy", failed: "Không bắt đầu tải được" };
/** What is no longer in the list, and why: none goes without a word. */
function Left() {
  const [left, setLeft] = useState<{ title: string | null; why: string; error?: string; atMs: number }[]>([]);
  useEffect(() => {
    get<typeof left>("left").then((list) => Array.isArray(list) && setLeft(list.filter((one) => one.title && Date.now() - one.atMs < 3 * 86400e3).slice(0, 4)), () => undefined);
  }, []);
  if (!left.length) return null;
  return (
    <Box style={{ gap: "5px" }}>
      <T size={12} bold>Không còn trong danh sách</T>
      {left.map((one) => <T key={one.atMs} size={11} color={SUB} lines={2}>{`${one.title}: ${GONE[one.why] ?? one.why}${one.error ? `. ${explain(one.error).replace(/\.$/, "")}` : ""}, ${ago(one.atMs)}`}</T>)}
    </Box>
  );
}

function words(one: Loading): string {
  if (one.error) return explain(one.error);
  switch (one.step) {
    case "loading":
      return one.note ? NOTES[one.note] : one.speed ? "Đang tải" : "Đang nối";
    case "unpack-queued":
      return "Đã tải xong, chờ giải nén";
    case "unpacking":
      return "Đang giải nén";
    case "ready":
      return "Sẵn sàng chơi";
    case "waiting":
      return `${one.way ?? "Dịch vụ"} đang chuẩn bị file, có thể mất vài phút`;
    case "queued":
      return "Đang chờ tới lượt";
    case "paused":
      return `Đang dừng ở ${percent(one)}`;
    default:
      if (jobOf(one)) return "Trình cài đã mở";
      if (!one.offer) return "Đang tìm file chạy";
      if (one.offer.gone) return "File tải không còn trên máy";
      if (one.offer.installer) return "Đã tải xong, chờ cài đặt";
      return one.offer.programs?.length ? "Chọn EXE" : "Không thấy file chạy";
  }
}

interface Speed {
  line: number;
  one: number;
  many: number;
  disk: number;
  now: number;
  open: number;
  ranges: boolean;
  why: "app" | "server" | "line" | "disk" | "one-connection" | "offline" | "no-server" | "no-download";
}
const WHY: Record<Speed["why"], string> = {
  app: "Lỗi ở app: cùng file này, cùng mạng này tải thử nhanh hơn hẳn. App vừa nối lại, nếu vẫn chậm thì chụp bảng này gửi mình.",
  server: "Do máy chủ của file: mạng của bạn nhanh hơn nhiều so với tốc độ máy chủ này gửi. Thử bản khác, hoặc đổi máy chủ trong tài khoản Real-Debrid.",
  "one-connection": "Do máy chủ chỉ cho tải một luồng với file này, nên không nhanh hơn được. Thử bản khác của game.",
  line: "Do mạng: máy đang tải gần hết tốc độ mạng hiện có. Thử lại gần Wi-Fi, dùng băng tần 5 GHz hoặc cắm dây.",
  disk: "Do ổ đĩa ghi không kịp. Chọn ổ khác ở Nguồn tải, phần Nơi tải về.",
  offline: "Không vào được mạng để đo.",
  "no-server": "Máy chủ của file không trả lời. Link có thể đã hết hạn, bấm Dừng rồi Tải tiếp.",
  "no-download": "Chỉ đo được mạng và ổ đĩa vì chưa có game nào đang tải.",
};

function SpeedTest() {
  const [working, setWorking] = useState(false);
  const [found, setFound] = useState<Speed>();
  const [problem, setProblem] = useState("");
  const measure = async () => {
    setWorking(true);
    setProblem("");
    try {
      setFound(await get<Speed>("speed"));
    } catch (error) {
      setProblem(why(error));
    }
    setWorking(false);
  };
  const rate = (speed: number) => (speed ? `${size(speed)}/giây` : "Không đo được");
  return (
    <>
      <Button disabled={working} open={measure}>
        {working ? "Đang đo, khoảng 25 giây" : "Kiểm tra tốc độ tải"}
      </Button>
      {problem && <Empty>{problem}</Empty>}
      {found && !working && (
        <Card>
          <Text size={13} bold wrap>
            {WHY[found.why]}
          </Text>
          <div style={{ height: "10px" }} />
          <Facts
            list={[
              [rate(found.line), "Mạng của máy"],
              [rate(found.now), "App đang tải"],
              [rate(found.one), "File này, 1 kết nối"],
              [rate(found.many), `File này, ${found.open} kết nối`],
              [rate(found.disk), "Ổ đĩa ghi"],
              [found.ranges ? "Có" : "Không", "Cho tải nhiều luồng"],
            ]}
          />
        </Card>
      )}
    </>
  );
}

const MB = 1024 * 1024;
/** Leaves some of the line to a game that is played online. */
function SpeedLimit({ now }: { now: number }) {
  const [limit, setLimit] = useState(now);
  const nameOf = (bytes: number) => (bytes ? `${Math.round(bytes / MB)} MB/giây` : "Không giới hạn");
  const set = async (bytes: number) => {
    setLimit(bytes);
    await get("speed-limit", { bytes }).catch((error) => {
      setLimit(now);
      say("Tải xuống", why(error));
    });
  };
  return (
    <List>
      <ListRow
        left={<LuGauge size={17} color="var(--gh-accent2)" />}
        title="Giới hạn tốc độ"
        right={<span style={{ flex: "none", fontSize: "12px", color: SUB }}>{nameOf(limit)}</span>}
        open={() =>
          showContextMenu(
            <Menu label="Giới hạn tốc độ tải">
              {[0, 1, 2, 5, 10, 20, 50].map((mb) => (
                <MenuItem key={mb} onSelected={() => void set(mb * MB)}>
                  {nameOf(mb * MB)}
                </MenuItem>
              ))}
            </Menu>,
          )
        }
      />
    </List>
  );
}

const stepOf = (one: Loading) => (one.step === "ready" ? 4 : one.step === "done" ? (one.error ? 1 : 2) : one.step === "unpacking" || one.step === "unpack-queued" ? 1 : 0);

/** How many load at once, and what becomes of the archives. */
function More({ state, load }: { state: State; load: () => void }) {
  const set = (what: string, details: object) => get(what, details).then(load, (error) => say("Tải xuống", why(error)));
  return (
    <List>
      <ListRow
        left={<LuDownload size={17} color="var(--gh-accent2)" />}
        title="Tải cùng lúc"
        right={<span style={{ flex: "none", fontSize: "12px", color: SUB }}>{state.atOnce ?? 1} game</span>}
        open={() =>
          showContextMenu(
            <Menu label="Tải mấy game cùng lúc?">
              {[1, 2, 3].map((count) => (
                <MenuItem key={count} onSelected={() => void set("at-once", { count })}>{count === state.atOnce ? `✓ ${count} game` : `${count} game`}</MenuItem>
              ))}
            </Menu>,
          )
        }
      />
      <ListRow
        left={<LuTrash2 size={17} color="var(--gh-accent2)" />}
        title="Xóa file nén sau khi giải nén"
        right={<span style={{ flex: "none", fontSize: "12px", color: SUB }}>{state.keepArchives ? "Tắt" : "Bật"}</span>}
        open={() => void set("keep-archives", { on: !state.keepArchives })}
      />
      <ListRow
        left={<LuMoon size={17} color="var(--gh-accent2)" />}
        title="Tắt màn hình xong thì ngủ"
        text="Khi mọi game đã tải và giải nén xong"
        right={<span style={{ flex: "none", fontSize: "12px", color: SUB }}>{hub.settings.sleepAfter ? "Bật" : "Tắt"}</span>}
        open={() => change({ ...hub.settings, sleepAfter: !hub.settings.sleepAfter })}
      />
    </List>
  );
}

/** Where a game is on its way into Steam. */
function Steps({ one }: { one: Loading }) {
  const at = stepOf(one);
  return (
    <div style={{ display: "flex", gap: "5px" }}>
      {["Tải", "Giải nén", "Chọn EXE", "Steam"].map((name, index) => (
        <div key={name} style={{ flex: 1, minWidth: 0 }}>
          <div style={{ height: "4px", borderRadius: "2px", background: index < at ? GREEN : index === at ? ACCENT : "#ffffff1c" }} />
          <Text size={10} color={index === at ? "#fff" : index < at ? GREEN : SUB}>
            {name}
          </Text>
        </div>
      ))}
    </div>
  );
}

export function Downloads({ files, look }: { files: () => void; look: () => void }) {
  const [list, problem, load] = useStore<Loading[]>("downloads", {}, 2000);
  const [state, , loadState] = useStore<State>("state");
  // each by itself: what is done to one doesn't hold the others
  const [working, setWorking] = useState<Record<string, true>>({});
  const [chosen, setTab] = useState<"now" | "next" | "done">();
  const [target,focusTask]=useState(requestedDownload);
  useEffect(()=>{requestedDownload=undefined},[]);
  const switchTab=(to:"now"|"next"|"done")=>{focusTask(undefined);setTab(to)};
  const held = useRef(new Set<string>());
  const act = async (one: Loading, work: () => Promise<unknown>) => {
    if (held.current.has(one.task)) return;
    held.current.add(one.task);
    setWorking((now) => ({ ...now, [one.task]: true }));
    try {
      await work();
    } catch (error) {
      say(one.title, why(error));
    } finally {
      held.current.delete(one.task);
    }
    setWorking(({ [one.task]: _, ...rest }) => rest);
    load();
    void loadDownloads();
  };
  const use = (one: Loading, program: string) => act(one, () => useProgram(one, program));
  const inFolder = (one: Loading) => (one.folder ? <Pill key="folder" wide open={() => { openAt(one.folder!); files(); }} style={{ height: "30px", padding: "0 10px" }}>Thư mục</Pill> : null);
  /** What is left to do for one that came down. */
  const retry=(one:Loading)=>showModal(<ConfirmModal strTitle={"Tải lại "+one.title+"?"}
    strDescription="Tạo lượt tải mới từ nguồn đã chọn, ghi vào thư mục riêng. Không xóa file cũ hoặc save."
    strOKButtonText="Tải lại" strCancelButtonText="Hủy" onOK={()=>act(one,async()=>{
      const rows=await get<Loading[]>("retry-download",{shop:one.shop,objectId:one.objectId,task:one.task});
      const next=rows.find(d=>d.shop===one.shop&&d.objectId===one.objectId&&d.task!==one.task);
      if(!next)throw new Error("missing-task");
      focusTask({shop:one.shop,objectId:one.objectId});setTab(undefined);
    })}/>); 
  const finishing = (one: Loading) => {
    const busy = !!working[one.task];
    const offer = one.offer;
    const pill = (name: string, open: () => unknown, main = false) => <Pill key={name} main={main} wide off={busy} open={open} style={{ height: "30px", padding: "0 10px" }}>{name}</Pill>;
    const hide = pill("Ẩn", () => act(one, () => get("hide", one)));
    const look = pill("Dò lại", () => act(one, () => get("offer-again", one)));
    const remove = pill("Xóa", () => cancel(one));
    const all = (name: string) => pill(name, () => chooseProgram(one, one.folder ?? undefined, load));
    const browse = pill("Duyệt thư mục", () => pickFile(`File chạy của ${one.title}`, one.folder ?? undefined, (path) => void use(one, path)));
    if (one.step === "ready") {
      const own = games().find((game) => one.shop === "steam" && game.steam === Number(one.objectId));
      const track = own && trackFor(own);
      return (
        <>
          <T size={11} color={SUB}>{["Steam ✓", own ? `Save: ${saveWords(own).text}` : "", track ? `Cúp: ${track.short}` : ""].filter(Boolean).join(" · ")}</T>
          <PadRow gap={7}>
            {pill("Chơi", () => act(one, async () => { const id = await sameProgram(one.program ?? ""); if (!id) throw new Error("steam-slow"); playShortcut(id); }), true)}
            {all("Đổi EXE")}
            {hide}
          </PadRow>
        </>
      );
    }
    if (one.error) return <><PadRow gap={7}>{pill("Giải nén lại", () => act(one, () => get("unpack", one)), true)}{remove}</PadRow><PadRow>{pill("Tải lại",()=>retry(one))}</PadRow></>;
    const job = jobOf(one);
    if (job) return <>{runs().some((now) => now.appid >>> 0 === job.app >>> 0) && <InstallLine />}<PadRow gap={7}>{pill("Đã cài xong", () => act(one, () => finish(job)), true)}{pill("Mở lại", () => act(one, () => install(one)))}</PadRow></>;
    if (!offer) return null;
    if (offer.gone) return <PadRow gap={7}>{pill("Tải lại",()=>retry(one),true)}{hide}</PadRow>;
    if (offer.installer) return <><PadRow gap={7}>{pill("Cài đặt", () => openInstaller(one, offer.installer!), true)}{all("Chọn file khác")}</PadRow><PadRow gap={7}>{inFolder(one)}{remove}</PadRow></>;
    const programs = (offer.programs ?? []).filter((program) => !blockedFile(program.path, one.title));
    const first = programs[0];
    const reason = (program: { why?: string | null; size: number }) => [WHYS[program.why ?? ""], size(program.size)].filter(Boolean).join(" · ");
    if (!first) return <><PadRow gap={7}>{browse}{look}</PadRow><PadRow>{pill("Tải lại",()=>retry(one))}</PadRow><PadRow gap={7}>{inFolder(one)}{hide}</PadRow></>;
    if (offer.sure) {
      return (
        <>
          <T size={11.5} bold lines={2}>{first.below}</T>
          <T size={10.5} color={SUB}>{reason(first)}</T>
          <PadRow gap={7}>{pill("Dùng EXE này", () => use(one, first.path), true)}{all("File khác")}</PadRow>
          <PadRow gap={7}>{inFolder(one)}{remove}{hide}</PadRow>
        </>
      );
    }
    return (
      <>
        {programs.map((program) => <Item key={program.path} high={42} open={() => use(one, program.path)} title={program.below} text={reason(program)} right={<T size={11} color={ACCENT} style={{ flex: "none" }}>Dùng</T>} />)}
        <PadRow gap={7}>{all((offer.total ?? 0) > programs.length ? `Xem tất cả ${offer.total}` : "File khác")}{browse}</PadRow>
        <PadRow gap={7}>{remove}{hide}</PadRow>
      </>
    );
  };
  const cancel = (one: Loading) =>
    showModal(
      <ConfirmModal
        strTitle={one.step === "done" ? `Xóa file tải của ${one.title}?` : `Hủy tải ${one.title}?`}
        strDescription="Phần đã tải sẽ bị xóa."
        strOKButtonText="Xóa"
        strCancelButtonText="Không"
        bDestructiveWarning
        onOK={() => act(one, () => get("cancel", one))}
      />,
    );
  const jobs = (Array.isArray(list) ? list : []).filter((one) => one && one.objectId && one.title).map((one) => (one.task ? one : { ...one, task: `${one.shop}:${one.objectId}` }));
  const none = !jobs.length;
  if (none) {
    return (
      <>
        <Card style={{ textAlign: "center", padding: "26px 16px" }}>
          <LuDownload size={30} color="var(--gh-accent2)" />
          <div style={{ height: "8px" }} />
          <Text size={15} bold wrap>
            {problem ? "Chưa đọc được danh sách tải" : list ? "Không có game nào đang tải" : "Đang đọc danh sách tải"}
          </Text>
          <Text size={12} color={SUB} wrap>
            {problem || "Game tải xong được giải nén và tìm sẵn file chạy cho bạn."}
          </Text>
        </Card>
        {problem && <Button open={load}>Thử lại</Button>}
        <Button main={!problem} icon={<LuCompass />} open={look}>
          Khám phá game
        </Button>
        {state && <SpeedLimit now={state.speedLimit ?? 0} />}
          {state && <More state={state} load={loadState} />}
      </>
    );
  }

  const buttons = (one: Loading) => {
    const busy = !!working[one.task];
    return (
      <Focusable flow-children="grid" className="gh-buttons" style={{ marginTop: "11px" }}>
        {(one.step === "loading" || one.step === "waiting") && (
          <Button disabled={busy} icon={<LuPause />} open={() => act(one, () => get("pause", one))}>
            Dừng
          </Button>
        )}
        {(one.step === "paused" || one.step === "queued") && (
          <Button main disabled={busy} icon={<LuPlay />} open={() => act(one, () => get("resume", one))}>
            {one.step === "queued" ? "Tải trước" : "Tải tiếp"}
          </Button>
        )}
        {one.step === "queued" && next[0] !== one && (
          <Button disabled={busy} icon={<LuArrowUp />} open={() => act(one, () => get("sooner", one))}>
            Lên trước
          </Button>
        )}
        {["loading", "waiting", "paused", "queued"].includes(one.step) && (
          <Button disabled={busy} icon={<LuTrash2 />} open={() => cancel(one)}>Hủy</Button>
        )}
      </Focusable>
    );
  };
  const next = jobs.filter((one) => one.step === "queued" || one.step === "paused");
  const done = jobs.filter((one) => one.step === "done" || one.step === "ready");
  // a step this version doesn't know is shown, not lost
  const active = jobs.filter((one) => !next.includes(one) && !done.includes(one));
  // the one that has something in it, until the user says which
  const requested=target&&jobs.find(d=>d.shop===target.shop&&d.objectId===target.objectId);
  const tab = chosen ?? (requested?(next.includes(requested)?"next":done.includes(requested)?"done":"now"):active.length?"now":next.length?"next":done.length?"done":"now");
  if(requested){
    const group=tab==="now"?active:tab==="next"?next:done;
    const i=group.indexOf(requested);
    if(i>0&&tab!=="next")group.unshift(...group.splice(i,1));
  }
  const known=active.filter(one=>one.step==="loading"&&one.size!=null&&one.bytes!=null);
  const remaining=known.reduce((sum,one)=>sum+Math.max(0,one.size!-one.bytes!),0);
  const failures=jobs.filter(one=>one.error);
  const rate = active.reduce((sum, one) => sum + (one.step === "loading" ? (one.speed ?? 0) : 0), 0);
  const many = (step: string, name: string) => {
    const count = active.filter((one) => one.step === step).length;
    return count ? `${count} ${name}` : "";
  };
  const card = (one: Loading) => (
    <Guard key={one.task} page="downloads"><Card>
      <div style={line}>
        <Small game={one} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <Text size={14} bold wrap>{one.title}</Text>
          <Text size={11} color={one.error ? AMBER : SUB} wrap>
            {[words(one), one.size ? size(one.size) : "", one.error ? "" : one.way].filter(Boolean).join(", ")}
          </Text>
        </div>
      </div>
      <div style={{ height: "10px" }} />
      {done.includes(one) ? <><Steps one={one} /><div style={{ height: "8px" }} />{finishing(one)}</> : <><Meter part={one.part ?? 0} />{buttons(one)}</>}
    </Card></Guard>
  );
  const all = hub.settings.classic === true;
  const seen = all || tab === "now";
  if (!all) {
    const shown = tab === "now" ? active : tab === "next" ? next : done;
    const step = stepOf;
    const big = (one: Loading, at: number) => (
      <Guard key={one.task} page="downloads">
        <Box style={{ gap: "7px" }}>
          <Row gap={10} style={{ alignItems: "flex-start" }}>
            <Thumb title={one.title} steam={steamOf(one)} w={62} h={82} />
            <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: "3px" }}>
              <T size={14} lines={2} bold={700}>{one.title}</T>
              <Row gap={4}>
                <T size={11} color={one.error ? AMBER : SUB} style={{ flex: 1 }}>{one.error || one.note || one.step !== "loading" ? words(one) : (one.way ?? "Đang nối")}</T>
                {!done.includes(one) && one.step !== "unpack-queued" && <T size={15} bold={700} color={ACCENT} style={{ flex: "none" }}>{percent(one)}</T>}
              </Row>
              {!done.includes(one) && <Line part={one.part ?? 0} high={4} />}
              <Row gap={4} style={{ marginTop: "2px", height: "15px" }}>
                <T size={11} style={{ flex: 1 }}>{one.step === "loading" ? `${size(one.speed ?? 0)}/giây` : one.size ? size(one.size) : ""}</T>
                <T size={11} style={{ flex: "none" }}>{one.step === "loading" && one.size ? (one.leftMs ? left(one.leftMs) : one.note ? "" : "đang tính") : ""}</T>
              </Row>
            </div>
          </Row>
          <Row gap={4}>
            {["Tải", "Giải nén", "EXE", "Steam"].map((name, index) => {
              const now = index === step(one);
              return (
                <div key={name} style={{ flex: "1 1 0", minWidth: 0, height: "22px", boxSizing: "border-box", borderRadius: "7px", border: `1px solid ${now ? ACCENT : "#2b3043"}`, background: now ? "var(--gh-soft)" : undefined, display: "flex", alignItems: "center", justifyContent: "center", gap: "4px" }}>
                  <T size={10.5} bold color={now ? "#fff" : index < step(one) ? GREEN : SUB}>{index < step(one) ? `✓ ${name}` : name}</T>
                </div>
              );
            })}
          </Row>
          {small(one)}
        </Box>
        {at === 0 && one.step === "loading" && (one.speeds?.length ?? 0) > 1 && tab === "now" && (
          <Row gap={10} style={{ height: "16px" }}>
            <T size={11} color={SUB} style={{ flex: 1 }}>{one.size ? `${size(one.size * (one.part ?? 0))} / ${size(one.size)}` : ""}</T>
            <T size={11} color={SUB} style={{ flex: "none" }}>Cao nhất {size(one.peak ?? 0)}/giây</T>
          </Row>
        )}
      </Guard>
    );
    const small = (one: Loading) => {
      if (done.includes(one)) return finishing(one);
      const busy = !!working[one.task];
      const list: [string, ReactNode, () => void, boolean?][] = [];
      if (one.step === "loading" || one.step === "waiting") list.push(["Tạm dừng", <LuPause />, () => act(one, () => get("pause", one)), true]);
      if (one.step === "paused" || one.step === "queued") list.push([one.step === "queued" ? "Tải trước" : "Tải tiếp", <LuPlay />, () => act(one, () => get("resume", one)), true]);
      if (one.step === "queued" && next[0] !== one) list.push(["Lên trước", <LuArrowUp />, () => act(one, () => get("sooner", one))]);
      if (one.step !== "unpacking" && one.step !== "unpack-queued") list.push(["Hủy", <LuTrash2 />, () => cancel(one)]);
      if (!list.length) return null;
      const line = (list: [string, ReactNode, () => void, boolean?][]) => (
        <PadRow gap={7}>
          {list.map(([name, icon, open, main]) => (
            <Pill key={name} main={main} wide={main || list.length > 2} off={busy} icon={list.length > 2 ? undefined : icon} open={open} style={{ height: "30px", padding: "0 10px" }}>{name}</Pill>
          ))}
        </PadRow>
      );
      return list.length > 3 ? <>{line(list.slice(0, 2))}{line(list.slice(2))}</> : line(list);
    };
    return (
      <>
        <div className="gh-stick">
          <Tabs value={tab} change={switchTab} options={[["now", `Đang tải ${active.length}`], ["next", `Hàng đợi ${next.length}`], ["done", `Xong ${done.length}`]]} />
        </div>
        {problem && <Pill open={load}>Chưa cập nhật được, thử lại</Pill>}
        {!shown.length && <Empty>{tab === "now" ? "Không có game nào đang tải." : tab === "next" ? "Hàng đợi trống." : "Chưa có game nào tải xong."}</Empty>}
        {tab === "now" && active.length > 1 && <T size={11} color={SUB}>{[many("loading", "đang tải"), many("unpacking", "đang giải nén"), many("unpack-queued", "chờ giải nén"), rate ? `${size(rate)}/giây` : ""].filter(Boolean).join(" · ")}</T>}
        {!!failures.length && <T size={12} color={SUB} lines={3}>Cần xem · {failures.map(f=>f.title).join(", ")}</T>}
        {tab==="now"&&remaining>0&&<T size={12} color={SUB}>Còn {size(remaining)} · {known.length} lượt biết dung lượng</T>}
        {tab === "now" && active.length > 0 && <NumbersLine />}
        {shown.map(big)}
        {tab === "now" && active.length > 0 && (
          <Item open={screenOff} high={38} left={<Icon color={ACCENT}><LuMoon /></Icon>} title="Tắt màn hình, máy vẫn tải" text="Bấm nút bất kỳ để mở lại" />
        )}

        {tab === "done" && <Left />}
        {tab === "now" &&
          next.map((one, at) => (
            <Item key={one.task} high={39} left={<Thumb title={one.title} steam={steamOf(one)} w={26} h={28} />} title={one.title} text={[one.size ? size(one.size) : "", one.step === "paused" ? "đã dừng" : "đang chờ"].filter(Boolean).join(" · ")} right={<T size={11} color={SUB} style={{ flex: "none" }}>#{at + 1 + active.length}</T>} open={() => switchTab("next")} />
          ))}
        <div className="gh-z">
          {state && <SpeedLimit now={state.speedLimit ?? 0} />}
          {state && <More state={state} load={loadState} />}
          {active.length > 0 && <SpeedTest />}
          <Text size={12} color={SUB}>Ổ còn trống {size(state?.free ?? 0)}</Text>
        </div>
      </>
    );
  }
  return (
    <>
      {active.length > 0 && <Button icon={<LuMoon />} open={screenOff}>Tắt màn hình, máy vẫn tải</Button>}
      {!all && (
        <Tabs
          value={tab}
          change={switchTab}
          options={[
            ["now", `Đang tải ${active.length || ""}`.trim()],
            ["next", `Hàng đợi ${next.length || ""}`.trim()],
            ["done", `Đã xong ${done.length || ""}`.trim()],
          ]}
        />
      )}
      {problem && <Button open={load}>Chưa cập nhật được, thử lại</Button>}
      {!all && !(tab === "now" ? active : tab === "next" ? next : done).length && <Empty>{tab === "now" ? "Không có game nào đang tải." : tab === "next" ? "Hàng đợi trống." : "Chưa có game nào tải xong."}</Empty>}
      {seen && active.map((one) => (
        <Guard key={one.task} page="downloads"><Card style={{ padding: 0, overflow: "hidden" }}>
          <Banner title={one.title} steam={steamOf(one)} height={124} style={{ borderRadius: 0 }}>
            <div style={{ ...line, alignItems: "flex-end" }}>
              <div style={{ flex: 1, minWidth: 0 }}>
                <Text size={16} bold wrap>
                  {one.title}
                </Text>
                <Text size={12} color={one.error ? AMBER : "#c3c9d6"} wrap>
                  {words(one)}
                </Text>
              </div>
              <Text size={24} bold>
                {percent(one)}
              </Text>
            </div>
          </Banner>
          <Meter part={one.part ?? 0} />
          <div style={{ padding: "11px" }}>
            {one.step === "loading" && (
              <>
                {(one.speeds?.length ?? 0) > 1 && (
                  <div style={{ marginBottom: "10px" }}>
                    <Graph list={one.speeds!} />
                  </div>
                )}
                <Facts
                  list={[
                    [one.speed ? `${size(one.speed)}/giây` : "0", "Tốc độ"],
                    [one.peak ? `${size(one.peak)}/giây` : "0", "Cao nhất"],
                    [
                      one.size ? `${size(one.size * (one.part ?? 0))} / ${size(one.size)}` : percent(one),
                      "Đã tải",
                    ],
                    [one.leftMs ? left(one.leftMs).replace("còn ", "") : "Đang tính", "Còn lại"],
                    [one.way ?? "", "Tải bằng"],
                    one.way === "Torrent"
                      ? [`${one.seeds ?? 0} / ${one.peers ?? 0}`, "Nguồn chia sẻ / máy nối"]
                      : [size(state?.free ?? 0), "Ổ còn trống"],
                    ...(one.way !== "Torrent" && one.server
                      ? ([
                          [String(one.links ?? 0), "Số kết nối"],
                          [one.server, "Máy chủ"],
                        ] as [string, string][])
                      : []),
                  ]}
                />
                <div style={{ height: "11px" }} />
              </>
            )}
            <Steps one={one} />
            {buttons(one)}
          </div>
        </Card></Guard>
      ))}
      {all && next.length > 0 && <Head right={next.length}>Hàng đợi</Head>}
      {(all || tab === "next") && next.map(card)}
      {all && done.length > 0 && <Head right={done.length}>Đã tải xong</Head>}
      {(all || tab === "done") && done.map(card)}
      <Head>Tùy chọn tải</Head>
      {state && <SpeedLimit now={state.speedLimit ?? 0} />}
          {state && <More state={state} load={loadState} />}
      {active.length > 0 && <SpeedTest />}
      {active.length === 0 && state && (
        <Text size={11} color={SUB}>
          Ổ còn trống {size(state.free ?? 0)}
        </Text>
      )}
    </>
  );
}

// ---- sources, account, folder

export function Sources() {
  const [state, problem, load] = useStore<State>("state");
  const [working, setWorking] = useState("");
  if (!state) return <Empty>{problem || "Đang xem"}</Empty>;
  const act = async (name: string, what: string, details: object, done?: string) => {
    setWorking(name);
    try {
      await get(what, details);
      if (done) say("Nguồn tải", done);
    } catch (error) {
      say("Nguồn tải", why(error));
    }
    setWorking("");
    load();
  };
  return (
    <>
      <Card>
        <Text size={13} bold wrap>
          Lấy từ Hydra trên PC
        </Text>
        <Text size={12} color={SUB} wrap>
          Trên PC mở Game Hub, vào Save game, bấm Chuyển Hydra sang máy khác. Rồi bấm nút dưới: nguồn tải, thư viện và
          Real-Debrid qua hết.
        </Text>
      </Card>
      <Button main disabled={!!working} icon={<LuRefreshCw />} open={() => act("sync", "sync", {}, "Đã xem lại.")}>
        {working === "sync" ? "Đang lấy" : "Lấy từ PC và làm mới nguồn"}
      </Button>
      <Head right={state.sources.length}>Nguồn tải</Head>
      {state.sources.length > 0 && (
        <List>
          {state.sources.map((source) => (
            <ListRow
              key={source.id}
              title={source.name}
              text={source.pending ? "Đang đọc" : `${source.count.toLocaleString("vi-VN")} bản tải`}
              right={<LuTrash2 color={SUB} style={{ flex: "none" }} />}
              open={() =>
                showModal(
                  <ConfirmModal
                    strTitle={`Bỏ nguồn ${source.name}?`}
                    strDescription={source.url}
                    strOKButtonText="Bỏ"
                    strCancelButtonText="Hủy"
                    onOK={() => act(source.id, "remove-source", { id: source.id })}
                  />,
                )
              }
            />
          ))}
        </List>
      )}
      <Button
        disabled={!!working}
        icon={<LuPlus />}
        open={() =>
          showModal(
            <Typing title="Thêm nguồn tải" label="Địa chỉ của nguồn" done={(url) => act("add", "add-source", { url }, "Đã thêm nguồn.")} />,
          )
        }
      >
        {working === "add" ? "Đang đọc nguồn" : "Thêm nguồn"}
      </Button>
      <Head>Real-Debrid</Head>
      <Button
        disabled={!!working}
        open={() =>
          showModal(
            <Typing
              title="Real-Debrid"
              label="API token, lấy ở real-debrid.com/apitoken"
              secret
              done={(token) => act("debrid", "real-debrid", { token }, "Đã lưu token trên máy này.")}
            />,
          )
        }
      >
        {state.realDebrid ? "Đã có tài khoản, bấm để đổi" : "Nhập token"}
      </Button>
      <Head>Nơi tải về</Head>
      <List>
        {state.places.map((place) => (
          <ListRow
            key={place.path}
            title={place.path}
            text={`Còn trống ${size(place.free ?? 0)}`}
            right={<span style={{ color: GREEN, flex: "none" }}>{place.path === state.folder ? "Đang dùng" : ""}</span>}
            open={() => act("folder", "folder", { path: place.path })}
          />
        ))}
      </List>
    </>
  );
}

