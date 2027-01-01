import { ConfirmModal, Focusable, ModalRoot, ToggleField, showModal, staticClasses } from "@decky/ui";
import { FileSelectionType, addEventListener, openFilePicker, removeEventListener } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { LuAlertTriangle, LuArrowUp, LuCheck, LuDownload, LuFolderOpen, LuPackage, LuPlay, LuScan, LuUndo2, LuX, LuZap } from "react-icons/lu";

import { callable } from "./calls";
import type { Backend, GraphicsProfile, Source, Tuning, Upscale } from "./contracts";
import { games, loadGraphics, notify, state } from "./data";
import type { Whole } from "./data";
import { AMBER, Art, Bar2, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, RED, SUB, Tabs, Text, line, grow } from "./kit";
import { changeExe } from "./install";
import { details, editOptions, isShortcut, readOptions } from "./launchOptions";
import type { Go } from "./parts";
import { isNow, start, starts } from "./parts";
import { Behind, Box, Choice, DIM, FINE, Icon, Item, PadRow, Pill, Row as Line1, T, Tag, WARN } from "./panel";
import { check, fault, note as jot, recording } from "./recorder";
import { say, size } from "./shared";
import { Switch, Tunes, tuned } from "./tunes";
import { Styles } from "./theme";

/** Frame generation for one game at a time. Nothing is brought along: the
 * packages are the user's, and what is written can be taken back. */

interface Row {
  key: string;
  title: string;
  state: string;
  installId?: string;
  suggestion?: string;
  reason?: string;
  api?: string;
  profile?: GraphicsProfile;
}
interface Seen {
  error?: string;
  detail?: string;
  program: string;
  installId: string;
  render: string;
  bits: number;
  /** The same program for 64 bits, when this one isn't. */
  better?: string | null;
  api: string;
  apiSeen?: string;
  fgInput: boolean;
  fsrFg?: boolean;
  dlssFg?: boolean;
  ownFg?: boolean;
  antiCheat?: string[];
  running: boolean;
  writable?: boolean;
  makoReady: boolean;
  makoVersion: string;
  packages: Record<string, boolean>;
  said: { api?: string; fgInput?: boolean; ownFgOff?: boolean };
  suggestion: string;
  reason: string;
  others: { name: string; who: string }[];
  profile: GraphicsProfile;
}
interface Plan {
  error?: string;
  detail?: string;
  planId: string;
  installId: string;
  oldOptions: string;
  newOptions: string;
  files: { path: string; bytes: number; replaces: boolean }[];
  bytes: number;
  blockers: { code: string; detail?: string }[];
  proxy: string;
  freeProxies: string[];
}
interface Pack {
  id: string;
  name: string;
  version: string;
  file: string;
  size: number;
  source: string;
  ready: boolean;
  ownPlugin: boolean;
  brought?: boolean;
  installed?: string;
}
type Refused = { error?: string; detail?: string };
interface Left {
  waiting: { installId: string; receiptId?: string; app: number; oldOptions: string; newOptions: string; why: string }[];
  undone: { installId: string; app: number; oldOptions: string; newOptions: string }[];
}

const exportMako = callable<[], {name?:string; error?:string}>("export_mako");
const getState = callable<[], Refused & { packages?: Pack[]; left?: Left }>("graphics_state");
const scanAll = callable<[games: object[]], { jobId: string; total: number }>("graphics_scan");
const cancelScan = callable<[job: string], void>("graphics_cancel");
const bring = callable<[path: string], Refused & { added?: string[]; unknown?: string[] }>("graphics_import");
const fetchAll = callable<[], Refused & { added?: string[] }>("graphics_fetch");
const tune = callable<[install: string, extra: Tuning, sr?: Upscale | null, multiplier?: number | null], Refused & Partial<GraphicsProfile>>("graphics_tune");
const lookAt = callable<[program: string, choice: object | null], Seen>("graphics_look");
const makePlan = callable<[program: string, app: number, shortcut: boolean, options: string, sr: Upscale, fg: Backend, multiplier: number, proxy: string, extra: Tuning, takeover?: boolean], Plan>("graphics_plan");
const applyPlan = callable<[install: string, plan: string, options: string], Refused & { receiptId?: string; newOptions?: string }>("graphics_apply");
const commit = callable<[install: string, receipt: string, options: string], Refused & Partial<GraphicsProfile>>("graphics_commit");
const verify = callable<[install: string, since: number], Refused & { status?: string; model?: string; multiplier?: number | null; evidence?: string[]; missing?: string[] }>("graphics_verify");
const rollback = callable<[install: string, receipt: string, options: string | null], Refused & { restored?: number; conflicts?: string[]; options?: string | null; note?: string; newOptions?: string }>("graphics_rollback");

/** Every reason has words; a new one shows its code. */
export const REASON: Record<string, string> = {
  GAME_RUNNING: "Game đang chạy. Đóng game rồi thử lại.",
  ANTI_CHEAT: "Game có anti-cheat. Game Hub không can thiệp để tránh bị khóa tài khoản.",
  READ_ONLY: "Không ghi được vào thư mục game.",
  EMULATOR: "Trình giả lập: chỉ dùng được MAKO.",
  NOT_X64: "File chạy không phải bản 64-bit. Đổi sang EXE 64-bit nếu game có.",
  API_NOT_IN_VALIDATED_BASELINE: "Chưa xác nhận game chạy DirectX 12.",
  FG_INPUT_REQUIRED: "Cần game có DLSS hoặc FSR Frame Generation và đã bật trong cài đặt của game.",
  XEMFG_ARC_ONLY_BASELINE: "XeFG gốc chỉ có ×2 trên máy này. Muốn ×3 cần MFG Unlocker.",
  MULTIPLIER_NOT_ADVERTISED: "Mức nhân này chưa được hỗ trợ.",
  OPTISCALER_MISSING: "Chưa có gói OptiScaler.",
  MFG_PAIR_REQUIRED: "Chưa có gói MFG Unlocker 1.8.2.",
  MAKO_MISSING: "Chưa cài MAKO Renderer. Cài plugin MAKO Decky, mở nó và chọn Install MAKO Renderer.",
  TURN_OFF_OWN_FG: "Game có Frame Generation riêng. Tắt trong game, rồi bật xác nhận bên dưới.",
  ALREADY_INSTALLED: "Game này đã có cấu hình. Hoàn tác trước khi đổi.",
  PENDING: "Lần cài trước chưa xong. Hoàn tác rồi thử lại.",
  PROXY_TAKEN: "File này đã thuộc mod khác",
  OTHER_MANAGER: "Đã có OptiScaler do công cụ khác cài. Gỡ bằng chính công cụ đó trước",
  OTHER_FG_WRAPPER: "Launch Options đã có bộ Frame Generation khác",
  OVERRIDE_CONFLICT: "WINEDLLOVERRIDES đang quy định khác cho file này",
  LAUNCH_REVIEW: "Launch Options phức tạp nên Game Hub không tự sửa. Mở Properties trong Steam để xem.",
  ALREADY_THERE: "MAKO đã có trong Launch Options.",
  NO_SPACE: "Không đủ dung lượng trống.",
  PLAN_OLD: "Game hoặc Launch Options vừa thay đổi. Xem lại thay đổi rồi cài.",
  CHANGED_MEANWHILE: "File trong thư mục game vừa bị thay đổi. Chưa cài gì.",
  PACKAGE_UNKNOWN: "Gói này không khớp phiên bản và mã hash đã kiểm tra.",
  PACKAGE_UNSAFE: "Gói có đường dẫn không an toàn nên đã bị từ chối.",
  PACKAGE_DAMAGED: "Gói bị hỏng.",
  NETWORK: "Không tải được, xem lại mạng rồi thử lại",
  SOURCE_GONE: "Tác giả đã gỡ bản này. Nhập từ GameHub-Graphics.zip",
  NOT_READY: "Chưa cài xong nên chưa chỉnh được.",
  INI_UNKNOWN: "OptiScaler.ini không có khóa cần dùng",
  DRIVE_GONE: "Ổ chứa game chưa kết nối. Cắm lại rồi hoàn tác.",
  EXE_LOST: "Không thấy file chạy của game.",
  OPTIONS_DIFFER: "Steam chưa giữ Launch Options mới.",
  DISK: "Lỗi khi đọc hoặc ghi ổ đĩa.",
  NO_LOG: "Chưa có log. Mở game, vào cảnh 3D một lúc rồi đóng game và xác minh lại.",
  OLD_LOG: "Log cũ hơn lần cài này. Chạy game một lần rồi xác minh lại.",
  FG_OFF: "Frame Gen đang tắt, chỉ dùng nâng ảnh.",
  FG_NOT_SEEN: "Log chưa cho thấy Frame Generation chạy. Trong game phải bật Frame Generation, và chọn DLSS nếu nguồn là DLSS.",
  MULTIPLIER_UNPROVEN: "Đã bật XeFG. Log chưa xác nhận đúng hệ số đã chọn.",
  FSR_UNPROVEN: "Đã xác nhận hệ số XeFG. Chưa thấy FSR 4 khởi tạo thành công trong cùng phiên.",
  FILES_GONE: "Thiếu file đã cài, có thể game vừa cập nhật. Hoàn tác rồi cài lại.",
  SEE_MAKO_STATUS: "Xem Live Status trong plugin MAKO khi game đang chạy.",
};
export const why = (code?: string, detail?: string) => `${REASON[code ?? ""] ?? `Chưa làm được (${code})`}${detail && /[^.]$/.test(REASON[code ?? ""] ?? "") ? `: ${detail}` : ""}`;

const blocked = (plan: Plan) => plan.blockers.map((one) => why(one.code, one.detail)).join(" ");

const STATUS: Record<GraphicsProfile["status"], [string, string]> = {
  off: ["Chưa cài", SUB],
  pending: ["Chưa hoàn tất", AMBER],
  "installed-unverified": ["Đã cài · Chưa xác minh", AMBER],
  "active-verified": ["Đã xác minh", GREEN],
  moved: ["Thư mục game đã đổi", AMBER],
};
const SR: Record<Upscale, string> = { native: "Của game", fsr4: "FSR 4.1", fsr3: "FSR 3.1", xess: "XeSS" };
const FG: Record<Backend, string> = { off: "Tắt", mako: "MAKO FG", xefg: "XeFG", "xemfg-mod": "XeMFG" };
export const words = (one: GraphicsProfile) => (one.fg === "off" ? "Tắt" : one.multiplier < 2 ? "Frame Gen tắt" : `${one.fg === "mako" ? "MAKO" : FG[one.fg]} ×${one.multiplier}`);
const said = (one: GraphicsProfile) => (one.status === "off" ? "Chưa cài" : `${FG[one.fg]} ×${one.multiplier} · ${STATUS[one.status][0]}`);

export const graphicsOn = () => state.settings.graphics !== false;

/** How far the packages are on their way; the same on every page. */
interface Coming {
  name: string;
  part: number;
  unpacking?: boolean;
}
let coming: Coming | undefined;
const waits = new Set<() => void>();
let fetching: Promise<string> | undefined;
/** Brings what is missing from its authors' pages. "" when all is there, else why not. */
export function bringPackages(): Promise<string> {
  fetching ??= (async () => {
    coming = { name: "", part: 0 };
    waits.forEach((run) => run());
    const heard = addEventListener<[Coming]>("graphics_fetch", (now) => {
      coming = now;
      waits.forEach((run) => run());
    });
    const answer = await fetchAll().catch((error) => ({ error: String(error), detail: "" }) as Refused);
    removeEventListener("graphics_fetch", heard);
    coming = undefined;
    fetching = undefined;
    waits.forEach((run) => run());
    return answer.error ? why(answer.error, answer.detail) : "";
  })();
  return fetching;
}
function useComing(): Coming | undefined {
  const [, again] = useState(0);
  useEffect(() => {
    const run = () => again((count) => count + 1);
    waits.add(run);
    return () => void waits.delete(run);
  }, []);
  return coming;
}
const Arriving = ({ now }: { now: Coming }) => (
  <Card>
    <Text bold>{now.unpacking ? `Đang giải nén ${now.name}` : `Đang tải ${now.name || "gói"}, ${Math.floor(now.part * 100)}%`}</Text>
    <div style={{ height: "7px" }} />
    <Meter part={now.part} />
  </Card>
);

/** An installation goes on while its page is closed: Steam takes the panel away
 * for every window it opens over it. Its step and its end are kept here, and
 * the page shows them whenever it is there. */
interface Work {
  step: "" | "fetch" | "plan" | "install" | "steam" | "undo" | "verify" | "tune";
  /** How the last one ended; stays until the next one, or until it is read. */
  end?: { good: boolean; text: string };
}
const works = new Map<string, Work>();
const workers = new Set<() => void>();
function work(key: string, now: Work): void {
  works.set(key, now);
  jot("graphics", { game: key, step: now.step || "idle", end: now.end });
  if (now.end && !now.end.good) fault("graphics", `Đồ họa chưa làm được: ${now.end.text}`, { game: key });
  workers.forEach((run) => run());
}
function useWork(key: string): Work {
  const [, again] = useState(0);
  useEffect(() => {
    const run = () => again((count) => count + 1);
    workers.add(run);
    return () => void workers.delete(run);
  }, []);
  return works.get(key) ?? { step: "" };
}
const STEPS: Record<Exclude<Work["step"], "">, string> = {
  fetch: "Đang tải gói",
  plan: "Đang kiểm tra game",
  install: "Đang chép file vào game",
  steam: "Đang ghi Launch Options",
  undo: "Đang hoàn tác",
  verify: "Đang đọc log",
  tune: "Đang lưu",
};
/** What was seen of a game the last time: its page is there at once. */
const looked = new Map<string, { place: { app: number; program: string }; seen: Seen }>();

async function takeAway(place: { app: number }, install: string, receipt: string) {
  const options = await readOptions(place.app);
  const done = await rollback(install, receipt, options ?? null).catch((error) => ({ error: String(error) }) as Awaited<ReturnType<typeof rollback>>);
  if (!done.error && typeof done.options === "string") {
    const old = done.options;
    await editOptions(place.app, (now) => (now === done.newOptions ? old : undefined));
  }
  return done;
}
/** All of an installation: the files, then Steam's line, then the receipt. */
async function putIn(game: Whole, place: { app: number }, plan: Plan, what: string): Promise<void> {
  const failed = (text: string) => {
    work(game.key, { step: "", end: { good: false, text } });
    notify("warn", game.title, `Chưa cài được đồ họa. ${text}`, game.title, !workers.size ? { sort: "tool", text: "Chưa cài được đồ họa", more: text.split(". ")[0].slice(0, 60) } : false);
  };
  work(game.key, { step: "install" });
  try {
    const done = await applyPlan(plan.installId, plan.planId, plan.oldOptions);
    if (done.error || !done.receiptId) return failed(why(done.error, done.detail));
    work(game.key, { step: "steam" });
    // Steam last: only if its line is still the one that was shown
    const edited = await editOptions(place.app, (now) => (now === plan.oldOptions || now === plan.newOptions ? plan.newOptions : undefined));
    const kept = edited.ok && edited.after === plan.newOptions;
    const ended = kept ? await commit(plan.installId, done.receiptId, plan.newOptions).catch((error) => ({ error: String(error) }) as Refused) : ({ error: "OPTIONS_DIFFER" } as Refused);
    if (ended.error) {
      work(game.key, { step: "undo" });
      await takeAway(place, plan.installId, done.receiptId);
      return failed(`${why(ended.error)} Đã trả game về như cũ.`);
    }
    await loadGraphics();
    work(game.key, { step: "", end: { good: true, text: `Đã cài ${what}. Trong game bấm Insert để mở bảng.` } });
    notify("done", game.title, `Đã cài ${what}. Trong game bấm Insert để mở bảng OptiScaler.`, game.title, !workers.size ? { sort: "tool", text: what, more: "Đã cài. Trong game bấm Insert" } : false);
  } catch (error) {
    failed(String(error));
  }
}

/** What Steam starts for a game: its own program, or the folder it is in. */
async function programOf(game: Whole): Promise<{ app: number; program: string }> {
  const app = game.shortcut || game.steams?.appid || 0;
  if (!app) return { app: 0, program: game.owned?.program ?? "" };
  const found = (await details(app)) as { strShortcutExe?: string; strInstallFolder?: string } | undefined;
  return { app, program: (found?.strShortcutExe || found?.strInstallFolder || "").trim().replace(/^"|"$/g, "") };
}

let rows: Row[] = [];
let job = "";
let progress = { scanned: 0, total: 0 };

export function GraphicsPage({ go }: { go: Go }) {
  const [, again] = useState(0);
  const [tab, setTab] = useState<"all" | "ready" | "files">("all");
  const [packs, setPacks] = useState<Pack[]>([]);
  const [shown, setShown] = useState(20);
  const redraw = () => again((count) => count + 1);
  useEffect(() => {
    getState().then((answer) => setPacks(answer.packages ?? []), () => undefined);
    const heard = addEventListener<[{ jobId: string; scanned?: number; total?: number; row?: Row; done?: boolean }]>("graphics_progress", (now) => {
      if (now.jobId !== job) return;
      if (now.row) {
        rows = [...rows.filter((one) => one.key !== now.row!.key), now.row];
        progress = { scanned: now.scanned ?? 0, total: now.total ?? 0 };
      }
      if (now.done) job = "";
      redraw();
    });
    return () => removeEventListener("graphics_progress", heard);
  }, []);
  const scan = async () => {
    rows = [];
    progress = { scanned: 0, total: 0 };
    job = "…";
    redraw();
    const list: object[] = [];
    for (const game of games().filter((one) => one.installed || one.shortcut)) {
      const { app, program } = await programOf(game);
      list.push({ key: game.key, title: game.title, app, program, steams: !!game.steams });
    }
    const answer = await scanAll(list).catch(() => undefined);
    job = answer?.jobId ?? "";
    progress.total = answer?.total ?? 0;
    redraw();
  };
  const stop = async () => {
    const now = job;
    job = "";
    redraw();
    if (now) await cancelScan(now).catch(() => undefined);
  };
  const missing = packs.filter((one) => !one.ready && !one.ownPlugin);
  const needs = (one: Row) => (one.suggestion === "mako" && packs.some((p) => p.ownPlugin && !p.ready));
  const usable = (one: Row) => ["xemfg-mod", "mako", "choose"].includes(one.suggestion ?? "") && one.reason !== "NO_EXE";
  const list = rows.filter((one) => (tab === "all" ? true : tab === "ready" ? usable(one) && !needs(one) : needs(one)));
  const words = (one: Row): [string, string] => {
    if (one.profile && one.profile.status !== "off") return [said(one.profile), STATUS[one.profile.status][1]];
    if (one.suggestion === "blocked") return ["Có anti-cheat, không can thiệp", RED];
    if (one.suggestion === "lost") return ["Không thấy file chạy", AMBER];
    if (one.reason === "NO_EXE") return ["Cần chọn EXE", AMBER];
    if (one.suggestion === "xemfg-mod") return [one.reason === "DLSSG_LIKELY" ? "DX12 · DLSS FG → XeMFG ×3" : "DX12 · FSR FG → XeMFG ×3", GREEN];
    if (one.suggestion === "choose") return ["DX12, chỉ thấy FSR nâng ảnh", SUB];
    return ["MAKO ×2", SUB];
  };
  return (
    <>
      {job ? (
        <Card>
          <Text bold>Đang xem {progress.scanned}/{progress.total || "…"} game</Text>
          <Text size={12} color={SUB} wrap>
            Chỉ đọc file. Nếu bạn đang chơi, việc quét chờ tới khi đóng game.
          </Text>
          <div style={{ height: "8px" }} />
          <Meter part={progress.total ? progress.scanned / progress.total : 0} />
          <Bar2 style={{ marginTop: "10px" }}>
            <Button icon={<LuX />} open={stop}>
              Dừng
            </Button>
          </Bar2>
        </Card>
      ) : (
        <Button main icon={<LuScan />} open={scan}>
          Quét tất cả game
        </Button>
      )}
      <Tabs
        value={tab}
        change={setTab}
        options={[
          ["all", `Tất cả ${rows.length || ""}`.trim()],
          ["ready", "Sẵn sàng"],
          ["files", "Cần MAKO"],
        ]}
      />
      {!rows.length && !job && <Empty>Quét để xem game nào dùng được XeMFG hoặc MAKO. Việc quét không thay đổi file nào.</Empty>}
      {!!rows.length && !list.length && <Empty>Không có game nào trong nhóm này.</Empty>}
      <List>
        {list.slice(0, shown).map((one) => {
          const game = games().find((other) => other.key === one.key);
          const [text, color] = words(one);
          return (
            <ListRow
              key={one.key}
              left={<Art title={one.title} steam={game?.steam} shape="small" style={{ width: "62px", height: "34px", borderRadius: "6px", fontSize: "12px", flex: "none" }} />}
              title={one.title}
              text={text}
              color={color}
              open={() => go({ name: "graphics-game", key: one.key })}
            />
          );
        })}
      </List>
      {list.length > shown && <Button open={() => setShown(shown + 20)}>Xem thêm</Button>}
      <List>
        <ListRow left={<LuPackage size={20} color="var(--gh-accent2)" style={{ flex: "none" }} />} title="Quản lý gói" text={missing.length ? `Thiếu ${missing.map((one) => one.name).join(", ")}` : "Đủ gói đã kiểm tra"} color={missing.length ? AMBER : GREEN} open={() => go({ name: "packages" })} />
      </List>
    </>
  );
}

const ADDED: Record<string, string> = { optiscaler: "OptiScaler", optipatcher: "OptiPatcher", "mfg-unlocker": "MFG Unlocker", mako: "MAKO Decky", "vc_redist.x64.exe": "Visual C++ x64", "vc_redist.x86.exe": "Visual C++ x86", "directx_Jun2010_redist.exe": "DirectX 06/2010" };

export function Packages() {
  const [packs, setPacks] = useState<Pack[]>();
  const [working, setWorking] = useState(false);
  const load = () => getState().then((answer) => setPacks(answer.packages ?? []), () => setPacks([]));
  useEffect(() => void load(), []);
  const now = useComing();
  const download = async () => {
    const problem = await bringPackages();
    say("Quản lý gói", problem || "Đã tải và kiểm tra xong.");
    await load();
  };
  const lacks = packs?.filter((one) => !one.ready && !one.ownPlugin) ?? [];
  const take = async () => {
    const file = await openFilePicker(FileSelectionType.FILE, "/home", true, true, undefined, ["zip", "7z"]).catch(() => null);
    if (!file) return;
    setWorking(true);
    const answer = await bring(file.realpath || file.path).catch((error) => ({ error: String(error), detail: "", added: undefined }));
    setWorking(false);
    if (answer.error) say("Quản lý gói", why(answer.error, answer.detail));
    else say("Quản lý gói", `Đã nhập ${(answer.added ?? []).map((one) => ADDED[one] ?? one).join(", ")}`);
    await load();
  };
  return (
    <>
      {now ? (
        <Arriving now={now} />
      ) : (
        lacks.length > 0 && (
          <Button main icon={<LuDownload />} open={download}>
            Chuẩn bị gói, {size(lacks.reduce((sum, one) => sum + one.size, 0))}
          </Button>
        )
      )}
      <Button disabled={working || !!now} icon={<LuPackage />} open={async () => {
        setWorking(true);
        try {
          const answer = await exportMako();
          say("MAKO",answer.error || "Đã có " + answer.name + " trong Downloads. Cài bằng Decky → Developer → Install from ZIP.");
        } catch { say("MAKO","Chưa xuất được gói."); } finally { setWorking(false); }
      }}>Xuất MAKO vào Downloads</Button>
      <Button disabled={working || !!now} icon={<LuFolderOpen />} open={take}>
        {working ? "Đang kiểm tra và giải nén" : "Nhập từ file ZIP có sẵn"}
      </Button>
      <Text size={12} color={SUB} wrap>
        Ưu tiên gói đi kèm, kiểm tra SHA-256 trước khi dùng. Chỉ tải nếu thiếu file.
      </Text>
      {!packs && <Empty>Đang xem</Empty>}
      <List>
        {packs?.map((one) => (
          <ListRow
            key={one.id}
            left={one.ready ? <LuCheck color={GREEN} size={20} style={{ flex: "none" }} /> : <LuAlertTriangle color={AMBER} size={20} style={{ flex: "none" }} />}
            title={`${one.name} ${one.version.split(" ")[0]}`}
            text={one.ownPlugin ? (one.ready ? `Renderer ${one.installed || "đã cài"}` : "Plugin riêng: Decky, Developer, Install from ZIP. Sau đó mở MAKO, chọn Install MAKO Renderer.") : one.ready ? `Đã kiểm tra · ${size(one.size)}` : `Cần ${one.file}`}
            color={one.ready ? GREEN : SUB}
            right={<span />}
          />
        ))}
      </List>
    </>
  );
}

function Diff({ name, text }: { name: string; text: string }) {
  return (
    <div style={{ marginTop: "8px" }}>
      <Text size={12} color={SUB}>
        {name}
      </Text>
      <div style={{ fontFamily: "monospace", fontSize: "12px", lineHeight: "17px", padding: "7px 9px", borderRadius: "8px", background: "#0e151f", overflowWrap: "anywhere" }}>{text || "(trống)"}</div>
    </div>
  );
}

function PlanModal({ plan, run, rival, closeModal }: { plan: Plan; /** Another tool's OptiScaler is there. */ rival?: boolean; run: () => void; closeModal?: () => void }) {
  const replaces = plan.files.filter((one) => one.replaces);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className="gh" style={{ padding: 0 }}>
        <div className={staticClasses.Title}>{plan.blockers.length ? "Chưa cài được" : "Thay đổi sẽ thực hiện"}</div>
        {plan.blockers.map((one) => (
          <Text key={one.code + one.detail} size={13} color={AMBER} wrap>
            {why(one.code, one.detail)}
          </Text>
        ))}
        {!plan.blockers.length && (
          <>
        {rival && (
          <Text size={13} color={AMBER} wrap>
            Game đang có OptiScaler do công cụ khác cài. Bản đó được cất lại, bấm Tắt và hoàn tác là trở về như cũ.
          </Text>
        )}
        <Diff name="Launch Options hiện tại" text={plan.oldOptions} />
        <Diff name="Launch Options mới" text={plan.newOptions} />
        <Text size={13} wrap>
          {plan.files.length ? `Thêm ${plan.files.length} file, ${size(plan.bytes)}, cạnh file chạy của game${replaces.length ? `. Sao lưu ${replaces.length} file đang có` : ""}.` : "Không thêm file nào vào thư mục game."}
        </Text>
        {!!plan.files.length && (
          <Focusable style={{ maxHeight: "24vh", overflowY: "auto" }}>
            {plan.files.map((one) => (
              <Focusable key={one.path} onActivate={() => undefined} style={{ ...line, justifyContent: "space-between", fontSize: "12px", padding: "2px 0" }}>
                <span style={{ minWidth: 0, overflowWrap: "anywhere" }}>{one.path}</span>
                <span style={{ flex: "none", color: SUB }}>{size(one.bytes)}</span>
              </Focusable>
            ))}
          </Focusable>
        )}
          </>
        )}
        <Bar2>
          {!plan.blockers.length && (
            <Button
              main
              open={() => {
                closeModal?.();
                run();
              }}
            >
              Cài và áp dụng
            </Button>
          )}
          <Button open={() => closeModal?.()}>{plan.blockers.length ? "Đóng" : "Hủy"}</Button>
        </Bar2>
      </div>
    </ModalRoot>
  );
}

const branchOf = (seen?: Seen): "dx12" | "mako" =>
  !seen ? "dx12" : seen.profile.status !== "off" ? (seen.profile.fg === "mako" ? "mako" : "dx12") : ["xemfg-mod", "choose"].includes(seen.suggestion) || seen.api === "dx12" ? "dx12" : "mako";

/** 1: no frames are added. */
const TIMES: [string, string][] = [["1", "Tắt"], ["2", "×2"], ["3", "×3"], ["4", "×4"], ["5", "×5"], ["6", "×6"]];
const SOURCES: [Source, string][] = [["dlss", "DLSS FG"], ["fsr", "FSR FG"], ["upscaler", "Không có FG"]];
const SOURCE_SAYS: Record<Source, string> = { dlss: "Trong game: chọn DLSS, bật Frame Generation", fsr: "Trong game: chọn FSR, bật Frame Generation", upscaler: "Trong game: bật DLSS, FSR hoặc XeSS. Dễ nhòe HUD" };
const SRS: [Upscale, string][] = [["native", "Của game"], ["fsr4", "FSR 4.1"], ["fsr3", "FSR 3.1"], ["xess", "XeSS"]];
/** How many dots are drawn before the picture is enlarged; 0: the game says. */
const QUALITY: [string, string][] = [["0", "Tự động"], ["1.5", "Nét"], ["1.7", "Vừa"], ["2", "Nhanh"], ["3", "Tối đa"]];

export function GraphicsGame({ game, go }: { game: Whole; go: Go }) {
  const [place, setPlace] = useState(looked.get(game.key)?.place);
  const [seen, setSeen] = useState(looked.get(game.key)?.seen);
  const [problem, setProblem] = useState("");
  const [branch, setBranch] = useState<"dx12" | "mako">(() => branchOf(looked.get(game.key)?.seen));
  const [sr, setSr] = useState<Upscale>("fsr4");
  const [times, setTimes] = useState(3);
  const [proxy, setProxy] = useState("dxgi.dll");
  const { step: working, end } = useWork(game.key);
  const setWorking = (step: Work["step"]) => work(game.key, { step });
  const [note, setNote] = useState("");
  const gone = useRef(false);
  const [launch, setLaunch] = useState<string>();
  const app = place?.app;
  useEffect(() => {
    if (app) void readOptions(app, 1).then((now) => !gone.current && setLaunch(now));
  }, [app, working]);
  const [tab, setTab] = useState<"main" | "more" | "log">("main");
  const [extra, setExtra] = useState<Tuning>({});
  const arriving = useComing();
  const source = extra.source ?? (seen?.profile.status === "off" ? undefined : seen?.profile.source) ?? (seen?.dlssFg ? "dlss" : "fsr");
  const load = async (program?: string, choice: object | null = null) => {
    const where = place ?? (await programOf(game));
    const path = program ?? where.program;
    if (gone.current) return;
    setPlace({ ...where, program: path });
    if (!path) return setProblem("Chưa biết file chạy của game. Chọn EXE.");
    const found = await lookAt(path, choice).catch((error) => ({ error: String(error) }) as Seen);
    if (gone.current) return;
    if (found.error) return setProblem(why(found.error, found.detail));
    setProblem("");
    setSeen(found);
    looked.set(game.key, { place: { ...where, program: path }, seen: found });
    return found;
  };
  useEffect(() => {
    gone.current = false;
    void load().then((found) => {
      if (!found) return;
      if (found.profile.extra) setExtra(found.profile.extra);
      setBranch(branchOf(found));
    });
    return () => void (gone.current = true);
  }, []);
  const was = useRef(working);
  useEffect(() => {
    if (was.current && !working) void load();
    was.current = working;
  }, [working]);
  const pick = async () => {
    const file = await openFilePicker(FileSelectionType.FILE, place?.program.replace(/\/[^/]*$/, "") || "/home", true, true, undefined, ["exe"]).catch(() => null);
    if (file) await load(file.realpath || file.path);
  };
  if (problem) {
    return (
      <>
        <Empty>{problem}</Empty>
        <Button main icon={<LuFolderOpen />} open={pick}>
          Chọn EXE
        </Button>
      </>
    );
  }
  if (!seen || !place) {
    return state.settings.classic ? <Empty>Đang xem game</Empty> : (
      <>
        <Behind title={game.title} steam={game.steam} high={92} dim />
        <Box><T size={12.5} bold>Đang đọc file của game</T><T size={11} color={DIM}>Lần đầu mất vài giây, lần sau hiện ngay</T></Box>
      </>
    );
  }
  const { profile } = seen;
  const [status, color] = STATUS[profile.status];
  const fg: Backend = branch === "mako" ? "mako" : times > 2 ? "xemfg-mod" : "xefg";
  const tell = (patch: object) => void load(place.program, { ...seen.said, ...patch });
  const inSteam = !!place.app;
  const before = state.graphics[String(place.app)];
  const moved = before?.status === "moved" && before.installId ? before : undefined;

  // another tool's OptiScaler makes way, and comes back when ours is taken back
  const rival = seen.others.some((one) => one.who === "OptiScaler");
  const old = branch === "dx12" && ["dx11", "vulkan"].includes(seen.apiSeen ?? "");
  const running = branch === "mako" && /mako-(run|launch)/.test(launch ?? "");
  const plan = async () => {
    // what is missing comes by itself: nobody has to look for a file
    if (branch !== "mako" && (!seen.packages.optiscaler || (times > 2 && !seen.packages["mfg-unlocker"]) || (source === "dlss" && !seen.packages.optipatcher))) {
      setWorking("fetch");
      const problem = await bringPackages();
      if (problem) return work(game.key, { step: "", end: { good: false, text: problem } });
      await load();
    }
    setWorking("plan");
    const options = await readOptions(place.app);
    if (options === undefined) return work(game.key, { step: "", end: { good: false, text: "Steam chưa cho đọc Launch Options. Thử lại sau ít phút." } });
    const found = await makePlan(place.program, place.app, isShortcut(place.app), options, branch === "mako" ? "native" : sr, fg, branch === "mako" ? 2 : times, proxy, branch === "mako" ? {} : { ...extra, source }, rival && branch !== "mako").catch((error) => ({ error: String(error) }) as Plan);
    setWorking("");
    if (found.error) return work(game.key, { step: "", end: { good: false, text: why(found.error, found.detail) } });
    const what = branch === "mako" ? "MAKO ×2" : `${FG[fg]} ×${times}${sr === "native" ? "" : ` + ${SR[sr]}`}`;
    jot("graphics plan", { game: game.title, what, blockers: found.blockers, files: found.files.length, bytes: found.bytes, old: found.oldOptions, new: found.newOptions });
    if (found.blockers.length) fault("graphics", `Đồ họa bị chặn: ${blocked(found)}`, { game: game.title });
    showModal(<PlanModal plan={found} rival={rival && branch !== "mako"} run={() => putIn(game, place, found, what)} />);
  };
  const undo = async () => {
    setWorking("undo");
    const done = await takeAway(place, seen.installId, profile.receiptId ?? "");
    await loadGraphics();
    if (done.error) return work(game.key, { step: "", end: { good: false, text: why(done.error, done.detail) } });
    const left = [done.conflicts?.length ? `Giữ lại ${done.conflicts.join(", ")} vì bạn đã sửa.` : "", done.note ? "Launch Options đã được sửa sau khi cài nên không đổi lại." : ""].filter(Boolean).join(" ");
    work(game.key, { step: "", end: { good: true, text: `Đã hoàn tác. ${left}`.trim() } });
  };
  const check = async () => {
    setWorking("verify");
    const found = await verify(seen.installId, 0).catch((error) => ({ error: String(error) }) as Awaited<ReturnType<typeof verify>>);
    setWorking("");
    setNote(found.error ? why(found.error) : found.status === "active-verified" ? `Đã chạy ×${found.multiplier}${found.model ? `, ${found.model}` : ""}. ${found.evidence?.[0] ?? ""}` : (found.missing ?? []).map((one) => why(one)).join(" "));
    await load();
    void loadGraphics();
  };
  /** Written at once: nothing has to be pressed after it. */
  const choose = async (now: { sr?: Upscale; multiplier?: number; ratio?: number; source?: Source }) => {
    const next = "ratio" in now ? { ...extra, ratio: now.ratio } : now.source ? { ...extra, source: now.source } : extra;
    if (now.source === "dlss" && !seen.packages.optipatcher) {
      setWorking("fetch");
      const problem = await bringPackages();
      if (problem) return work(game.key, { step: "", end: { good: false, text: problem } });
    }
    setWorking("tune");
    const answer = await tune(seen.installId, next, now.sr ?? null, now.multiplier ?? null).catch((error) => ({ error: String(error), detail: "" }) as Refused);
    if (!answer.error) setExtra(next);
    const end = answer.error
      ? { good: false, text: why(answer.error, answer.detail) }
      : { good: true, text: `Đã lưu ${"multiplier" in now ? (now.multiplier! > 1 ? `Frame Gen ×${now.multiplier}` : "tắt Frame Gen") : now.source ? `nguồn ${SOURCES.find(([one]) => one === now.source)?.[1]}` : now.sr ? SR[now.sr] : `mức ảnh ${QUALITY.find(([one]) => one === String(now.ratio ?? 0))?.[1] ?? ""}`}. Mở game là có tác dụng.` };
    await load();
    work(game.key, { step: "", end });
    void loadGraphics();
  };
  const save = async () => {
    setWorking("tune");
    const answer = await tune(seen.installId, { ...extra, source }).catch((error) => ({ error: String(error), detail: "" }) as Refused);
    setWorking("");
    say(game.title, answer.error ? why(answer.error, answer.detail) : "Đã lưu. Có tác dụng từ lần mở game sau.");
    await load();
  };
  if (state.settings.classic !== true && !seen.antiCheat?.length) {
    const off = profile.status === "off";
    const taken = seen.others.find((one) => one.name.toLowerCase() === proxy);
    const ask = () => showModal(<ConfirmModal strTitle="Tắt và hoàn tác?" strDescription="Gỡ các file đã thêm, trả lại file cũ và Launch Options cũ. OptiScaler.ini bạn đã đổi được cất một bản." strOKButtonText="Hoàn tác" strCancelButtonText="Hủy" onOK={() => void undo()} />);
    return (
      <>
        <Behind title={game.title} steam={game.steam} high={92} dim />
        <div className="gh-stick" style={{ background: "none", position: "relative" }}>
          <Tabs value={tab} change={setTab} options={[["main", "Cấu hình"], ["more", "Nâng cao"], ["log", "Nhật ký"]]} />
        </div>
        {/* always there and always as high: what it says changes, nothing below moves */}
        <div style={{ height: "34px", flex: "none", boxSizing: "border-box", display: "flex", alignItems: "center", padding: "0 9px", borderRadius: "10px", background: "#10121cd9", border: `1px solid ${working ? "var(--gh-accent)" : end ? (end.good ? FINE : WARN) : "#2b3043"}` }}>
          {working || end ? (
            <T size={11} bold color={working ? undefined : end!.good ? FINE : WARN} lines={2} style={{ lineHeight: "14px" }}>
              {working ? (working === "fetch" && arriving ? (arriving.unpacking ? "Đang giải nén gói" : `Đang tải gói, ${Math.floor(arriving.part * 100)}%`) : STEPS[working]) : end!.text}
            </T>
          ) : (
            <Line1 gap={6} style={{ height: "21px", overflow: "hidden" }}>
              <Tag>{!off ? words(profile) : { dx12: "DX12", "dx12?": "DX12?", dx11: "DX11", vulkan: "Vulkan" }[seen.apiSeen ?? ""] ?? "Chưa rõ DX"}</Tag>
              {off ? (
                <Tag icon={<LuPackage />} color={seen.packages.optiscaler ? FINE : undefined}>{seen.packages.optiscaler ? "Đủ gói" : "Chưa chuẩn bị"}</Tag>
              ) : (
                <Tag icon={profile.status === "active-verified" ? <LuCheck /> : <LuAlertTriangle />} color={profile.status === "active-verified" ? FINE : WARN}>{status}</Tag>
              )}
              {off ? (seen.dlssFg || seen.fsrFg) && <Tag>{seen.dlssFg ? "Có DLSS FG" : "Có FSR FG"}</Tag> : <Tag>{SR[profile.sr]}</Tag>}
            </Line1>
          )}
        </div>
        {moved && (
          <Item
            left={<Icon color={WARN}><LuAlertTriangle /></Icon>}
            title="Bỏ hồ sơ đồ họa cũ"
            text="Thư mục game đã đổi tên hoặc bị xóa. Trả lại Launch Options cũ rồi cài lại được"
            open={async () => {
              setWorking("undo");
              const done = await takeAway(place, moved.installId!, moved.receiptId ?? "");
              await loadGraphics();
              work(game.key, { step: "", end: done.error ? { good: false, text: why(done.error, done.detail) } : { good: true, text: "Đã bỏ hồ sơ cũ. Cài lại được rồi." } });
            }}
          />
        )}
        {seen.better && inSteam && isShortcut(place.app) && (
          <Item
            left={<Icon color={WARN}><LuAlertTriangle /></Icon>}
            title="Đổi sang EXE 64-bit"
            text="Steam đang mở bản 32-bit, không dùng được Frame Gen"
            open={async () => {
              const to = seen.better!;
              if (!(await changeExe(place.app, to))) return say(game.title, "Steam chưa nhận EXE mới. Thử lại sau ít giây.");
              say(game.title, "Đã đổi sang EXE 64-bit.");
              await load(to);
            }}
          />
        )}
        {tab === "main" && off && (
          <>
            <Box>
              <T size={12.5} bold>GPD WIN 5 · Chọn nhanh</T>
              <Choice value={branch === "mako" ? "m" : sr === "fsr4" ? String(times) : ""} options={[["2","FSR4 ×2"],["3","FSR4 ×3"],["4","×4 thử"],["m","MAKO"]]} change={(v) => {
                setBranch(v === "m" ? "mako" : "dx12");
                if (v !== "m") { setSr("fsr4"); setTimes(Number(v)); }
              }} />
              <T size={11} color={DIM}>{branch === "mako" ? "Game thường · dùng renderer riêng" : "XeFG · xem điều kiện trước khi cài"}</T>
            </Box>
            <Box style={{ borderColor: "var(--gh-accent)", background: "var(--gh-soft)", paddingBottom: "10px" }}>
              <Line1 gap={6}>
                <Icon size={15} color="var(--gh-accent)"><LuZap /></Icon>
                <T size={12.5} bold={700} style={{ flex: 1 }}>Frame Gen</T>
                <T size={10.5} color={branch === "mako" ? (seen.makoReady ? DIM : WARN) : old || times > 3 ? WARN : DIM}>
                  {branch === "mako" ? (seen.makoReady ? "Mức Balanced" : "Cần cài plugin MAKO") : old ? "Cần DX12, hãy chọn MAKO" : times > 3 ? "Trễ hơn, nên có 60 FPS gốc" : times === 3 ? "×3 · cần kiểm tra sau khi chơi" : "Ít trễ nhất"}
                </T>
              </Line1>
              <Choice value={branch === "mako" ? "mako" : String(times)} options={[...TIMES.slice(1), ["mako", "MAKO"]]} change={(one) => { setBranch(one === "mako" ? "mako" : "dx12"); if (one !== "mako") setTimes(Number(one)); }} />
            </Box>
            {branch === "dx12" && (
              <Box>
                <Line1 gap={6}>
                  <Icon size={15} color="#8fc7ff"><LuArrowUp /></Icon>
                  <T size={12.5} bold={700} style={{ flex: 1 }}>Upscaling</T>
                  <T size={11} color={DIM}>Nâng độ phân giải</T>
                </Line1>
                <Choice value={sr} options={SRS} change={setSr} />
              </Box>
            )}
            {branch === "dx12" && (
              <Box>
                  <T size={12.5} bold={700}>Nguồn khung hình</T>
                  <T size={10.5} color={DIM} lines={2}>{SOURCE_SAYS[source]}</T>
                  <Choice value={source} options={SOURCES} change={(one) => setExtra({ ...extra, source: one })} />
                </Box>
            )}
            {!inSteam && <Empty>Thêm game vào Steam trước khi cài.</Empty>}
            <Pill main off={!inSteam || !!working || seen.running || old || running} icon={<LuCheck />} open={plan}>
              {working ? "Đang làm, chờ một chút" : seen.running ? "Đóng game để tiếp tục" : old ? "Game này không dùng DirectX 12" : running ? "MAKO đang bật sẵn" : rival && branch !== "mako" ? "Thay OptiScaler cũ và cài" : "Xem và cài"}
            </Pill>
            {branch === "dx12" && (
              <>
                <Switch title="Game chạy DirectX 12" text={seen.apiSeen === "dx12" ? "Đã nhận ra từ file chạy" : "Xem trong cài đặt đồ họa của game"} on={seen.api === "dx12"} change={(on) => tell({ api: on ? "dx12" : "" })} />
                {!seen.fsrFg && !seen.dlssFg && <Switch title="Đã bật Frame Gen trong game" text="Chưa tự thấy Frame Generation trong game" on={seen.fgInput} change={(on) => tell({ fgInput: on })} />}
              </>
            )}
            {branch === "mako" && (seen.ownFg || seen.said.ownFgOff) && <Switch title="Đã tắt Frame Gen của game" text="Không chạy hai bộ cùng lúc" on={!!seen.said.ownFgOff} change={(on) => tell({ ownFgOff: on })} />}
            {branch === "dx12" && taken && (
              <Box>
                <T size={11} color={WARN} lines={3}>{taken.name} đang thuộc {taken.who || "mod khác"}. Chọn tên khác còn trống:</T>
                <Tabs secondary value={proxy} change={setProxy} options={["winmm.dll", "version.dll", "dbghelp.dll", "wininet.dll", "winhttp.dll"].filter((name) => !seen.others.some((one) => one.name.toLowerCase() === name)).map((name): [string, string] => [name, name.replace(".dll", "")])} />
              </Box>
            )}
            <Item left={<Icon><LuFolderOpen /></Icon>} title="Chọn EXE khác" text={place.program.split("/").pop()} open={pick} />
            <Item left={<Icon><LuPackage /></Icon>} title="Quản lý gói" text="OptiScaler, MFG Unlocker, MAKO" open={() => go({ name: "packages" })} />
          </>
        )}
        {tab === "main" && !off && (
          <>
            {profile.fg === "mako" ? (
              <Box>
                <T size={14} bold={700}>MAKO ×2</T>
                <T size={11} color={DIM} lines={2}>Mở game và chơi bình thường. Chỉnh mức trong plugin MAKO.</T>
              </Box>
            ) : (
              <>
                <Box style={{ borderColor: "var(--gh-accent)", background: "var(--gh-soft)" }}>
                  <Line1 gap={6}>
                    <Icon size={15} color="var(--gh-accent)"><LuZap /></Icon>
                    <T size={12.5} bold={700} style={{ flex: 1 }}>Frame Gen</T>
                    <T size={10.5} color={seen.running ? WARN : profile.multiplier > 3 ? WARN : DIM}>{seen.running ? "Đóng game để đổi" : profile.multiplier > 3 ? "Trễ hơn, nên có 60 FPS gốc" : "Bấm là lưu ngay"}</T>
                  </Line1>
                  <Choice value={String(profile.multiplier)} options={TIMES.filter(([one]) => Number(one) <= Math.max(4, profile.most ?? 4, profile.multiplier))} off={seen.running || !!working ? TIMES.map(([one]) => one) : undefined} change={(one) => void choose({ multiplier: Number(one) })} />
                </Box>
                <Box>
                  <Line1 gap={6}>
                    <Icon size={15} color="#8fc7ff"><LuArrowUp /></Icon>
                    <T size={12.5} bold={700} style={{ flex: 1 }}>Upscaling</T>
                    <T size={10.5} color={DIM}>{profile.model ? `Lần chơi trước: ${profile.model}` : "Nâng độ phân giải"}</T>
                  </Line1>
                  <Choice value={profile.sr} options={SRS} off={seen.running || !!working ? SRS.map(([one]) => one) : undefined} change={(one) => void choose({ sr: one })} />
                  <Choice value={String(extra.ratio ?? 0)} options={QUALITY} off={seen.running || !!working ? QUALITY.map(([one]) => one) : undefined} change={(one) => void choose({ ratio: Number(one) || undefined })} />
                </Box>
                <Box>
                  <T size={12.5} bold={700}>Nguồn khung hình</T>
                  <T size={10.5} color={DIM} lines={2}>{SOURCE_SAYS[source]}</T>
                  <Choice value={source} options={SOURCES} off={seen.running || !!working ? SOURCES.map(([one]) => one) : undefined} change={(one) => void choose({ source: one })} />
                </Box>
              </>
            )}
            {note && <T size={11} color={WARN} lines={4}>{note}</T>}
            <PadRow>
              {starts(game) && <Pill main wide icon={<LuPlay fill="currentColor" />} open={() => start(game)}>{isNow(game) ? "Trở lại game" : "Chơi thử"}</Pill>}
              <Pill wide icon={<LuCheck />} off={!!working || profile.status === "pending"} open={check}>{working === "verify" ? "Đang xem" : "Xác minh"}</Pill>
            </PadRow>
            <Pill off={!!working} icon={<LuUndo2 />} open={ask}>Tắt và hoàn tác</Pill>
            {profile.fg !== "mako" && <T size={10.5} color={DIM} style={{ textAlign: "center" }}>Trong game bấm Insert để mở bảng OptiScaler</T>}
          </>
        )}
        {tab === "more" && branch === "mako" && <Empty>MAKO chỉnh trong plugin MAKO, không có mục nào ở đây.</Empty>}
        {tab === "more" && branch !== "mako" && (
          <>
            <Tunes extra={extra} change={setExtra} />
            {off ? (
              <T size={11} color={DIM} lines={2}>Các mục này được ghi khi bạn bấm Xem và cài ở trang Cấu hình.</T>
            ) : (
              <Pill main off={!!working || seen.running} icon={<LuCheck />} open={save}>{seen.running ? "Đóng game để lưu" : working === "tune" ? "Đang lưu" : "Lưu và áp dụng"}</Pill>
            )}
            {tuned(extra) > 0 && <Pill icon={<LuUndo2 />} open={() => setExtra({ source: extra.source })}>{`Trả ${tuned(extra)} mục về tự động`}</Pill>}
          </>
        )}
        {tab === "log" && (
          <>
            {off && <Empty>Chưa cài gì cho game này.</Empty>}
            {!off && (
              <>
                {profile.fg !== "mako" && (
                  <Box>
                    <T size={11.5} lines={5}>Trong game: chọn Borderless, tắt HDR. {SOURCE_SAYS[source].replace("Trong game: ", "Rồi ")}. Bấm Insert để mở bảng OptiScaler. Chơi vài phút, thoát game rồi bấm Xác minh.</T>
                  </Box>
                )}
                <Box>
                  <T size={11} color={DIM}>Launch Options</T>
                  <T size={11} bold color="var(--gh-accent)" lines={4}>{profile.newOptions || "(trống)"}</T>
                </Box>
                <Box>
                  <T size={11} color={DIM}>Bằng chứng trong log</T>
                  {profile.evidence?.length ? profile.evidence.map((one) => <T key={one} size={11} lines={3}>{one}</T>) : <T size={11} lines={3}>{note || "Chưa có. Chơi thử rồi bấm Xác minh."}</T>}
                </Box>
                <Pill icon={<LuCheck />} off={!!working} open={check}>{working === "verify" ? "Đang xem log" : "Xác minh lại"}</Pill>
              </>
            )}
          </>
        )}
      </>
    );
  }
  const head = (
    <Card style={{ ...line, gap: "12px" }}>
      <Art title={game.title} steam={game.steam} shape="small" style={{ width: "74px", height: "40px", borderRadius: "7px", flex: "none", fontSize: "13px" }} />
      <div style={grow}>
        <Text size={14} bold>
          {game.title}
        </Text>
        <Text size={12} color={color} wrap>
          {profile.status === "off" ? status : said(profile)}
        </Text>
      </div>
    </Card>
  );
  if (seen.antiCheat?.length) return <>{head}<Empty>{REASON.ANTI_CHEAT} ({seen.antiCheat.join(", ")})</Empty></>;
  if (profile.status !== "off") {
    return (
      <>
        {head}
        <List>
          {profile.fg !== "mako" && <ListRow title="Nâng độ phân giải" text={{ native: "Của game", fsr4: "FSR 4.1", fsr3: "FSR 3.1", xess: "XeSS" }[profile.sr]} />}
          <ListRow title="Frame Generation" text={`${FG[profile.fg]} ×${profile.multiplier}`} />
          <ListRow title="Launch Options" text={profile.newOptions || "(trống)"} />
        </List>
        {note && <Empty>{note}</Empty>}
        <Bar2>
          {starts(game) && (
            <Button main icon={<LuPlay />} open={() => start(game)}>
              {isNow(game) ? "Trở lại game" : "Thử game"}
            </Button>
          )}
          <Button disabled={!!working || profile.status === "pending"} open={check}>
            {working === "verify" ? "Đang xem log" : "Xác minh"}
          </Button>
        </Bar2>
        <Button
          disabled={!!working}
          icon={<LuUndo2 />}
          open={() => showModal(<ConfirmModal strTitle="Tắt và hoàn tác?" strDescription="Gỡ các file đã thêm, trả lại file cũ và Launch Options cũ. File bạn đã sửa được giữ nguyên." strOKButtonText="Hoàn tác" strCancelButtonText="Hủy" onOK={() => void undo()} />)}
        >
          Tắt và hoàn tác
        </Button>
        {profile.fg !== "mako" && (
          <Text size={12} color={SUB} wrap>
            Trong game: chọn Borderless, tắt HDR khi thử, chọn {source === "dlss" ? "DLSS" : "FSR"} rồi bật Frame Generation. Phím Insert mở bảng OptiScaler.
          </Text>
        )}
      </>
    );
  }
  const mine = seen.others.find((one) => one.name.toLowerCase() === proxy);
  return (
    <>
      {head}
      <Tabs
        value={branch}
        change={setBranch}
        options={[
          ["dx12", "XeMFG (DX12)"],
          ["mako", "MAKO"],
        ]}
      />
      {branch === "dx12" ? (
        <>
          <ToggleField label="Game chạy DirectX 12" description={seen.apiSeen === "dx12" ? "Đã nhận ra từ file chạy" : seen.apiSeen === "dx12?" ? "Game có nhiều chế độ, hãy kiểm tra trong cài đặt game" : "Chưa nhận ra từ file chạy"} checked={seen.api === "dx12"} onChange={(on) => tell({ api: on ? "dx12" : "other" })} />
          <ToggleField label="Đã bật Frame Generation trong game" description={seen.dlssFg ? "Game có DLSS Frame Generation. Chọn DLSS và bật trong game" : seen.fsrFg ? "Game có thư viện FSR FG. Bật trong cài đặt đồ họa của game" : "Chưa thấy thư viện FSR FG trong game"} checked={seen.fgInput} onChange={(on) => tell({ fgInput: on })} />
          <Head>Nâng độ phân giải</Head>
          <Tabs secondary value={sr} change={setSr} options={[["native", "Giữ nguyên"], ["fsr4", "FSR 4.1"], ["xess", "XeSS"]]} />
          <Head>Frame Generation</Head>
          <Tabs secondary value={String(times)} change={(next) => setTimes(Number(next) as 2 | 3)} options={[["3", "×3"], ["2", "×2"]]} />
          <Text size={12} color={SUB} wrap>
            {times === 3 ? "→ XeMFG, cần MFG Unlocker 1.8.2. Thử nghiệm trên Radeon 8060S." : "→ XeFG. Nên thử ×2 trước."}
          </Text>
          {mine && (
            <>
              <Text size={12} color={AMBER} wrap>
                {mine.name} đang thuộc {mine.who || "mod khác"}. Chọn tên khác còn trống:
              </Text>
              <Tabs secondary value={proxy} change={setProxy} options={["winmm.dll", "version.dll", "dbghelp.dll", "wininet.dll", "winhttp.dll"].filter((name) => !seen.others.some((one) => one.name.toLowerCase() === name)).map((name) => [name, name])} />
            </>
          )}
        </>
      ) : (
        <>
          <List>
            <ListRow title="MAKO FG" text={seen.makoReady ? `Renderer ${seen.makoVersion || "đã cài"}` : "Chưa cài MAKO Renderer"} color={seen.makoReady ? GREEN : AMBER} open={() => go({ name: "packages" })} />
            <ListRow title="Chế độ" text="Fixed ×2 · Balanced, chỉnh trong plugin MAKO" />
          </List>
          {(seen.ownFg || seen.said.ownFgOff) && <ToggleField label="Đã tắt Frame Generation của game" description="Không chạy hai bộ tạo khung hình cùng lúc" checked={!!seen.said.ownFgOff} onChange={(on) => tell({ ownFgOff: on })} />}
        </>
      )}
      {!inSteam && <Empty>Thêm game vào Steam trước khi cài.</Empty>}
      <Button main disabled={!inSteam || !!working || seen.running} open={plan}>
        {working === "install" ? "Đang cài" : working ? "Đang tính" : seen.running ? "Đóng game để tiếp tục" : "Xem thay đổi"}
      </Button>
      <Button icon={<LuFolderOpen />} open={pick}>
        Chọn EXE khác
      </Button>
    </>
  );
}

/** What an installation needs, looked at without installing anything. */
export async function checkGraphics(game: Whole): Promise<{ name: string; good: boolean; text: string }[]> {
  const out: { name: string; good: boolean; text: string }[] = [];
  const packs = await getState().catch(() => undefined);
  const lacks = (packs?.packages ?? []).filter((one) => !one.ready && !one.ownPlugin).map((one) => one.name);
  out.push({ name: "Gói đồ họa", good: !!packs?.packages && !lacks.length, text: !packs?.packages ? "Không đọc được" : lacks.length ? `Thiếu ${lacks.join(", ")}` : "Đủ OptiScaler và MFG Unlocker" });
  const place = await programOf(game);
  if (!place.app || !place.program) return [...out, { name: "File chạy của game", good: false, text: "Chưa biết file chạy" }];
  const options = await readOptions(place.app);
  out.push({ name: "Đọc Launch Options", good: options !== undefined, text: options === undefined ? "Steam không trả lời" : options || "Đang trống" });
  const found = await lookAt(place.program, null).catch((error) => ({ error: String(error) }) as Seen);
  jot("graphics look", { title: game.title, ...found });
  if (found.error) return [...out, { name: "Xem file game", good: false, text: why(found.error, found.detail) }];
  if (found.profile.status !== "off") return [...out, { name: "Đồ họa", good: found.profile.status !== "pending", text: `${words(found.profile)}, ${STATUS[found.profile.status][0].toLowerCase()}` }];
  if (options === undefined || lacks.length) return out;
  if (["dx11", "vulkan"].includes(found.apiSeen ?? "")) return [...out, { name: "Đồ họa", good: true, text: `Game chạy ${found.apiSeen === "dx11" ? "DirectX 11" : "Vulkan"}, chỉ dùng được MAKO${/mako-run/.test(options) ? ", đang bật" : ""}` }];
  const plan = await makePlan(place.program, place.app, isShortcut(place.app), options, "fsr4", "xemfg-mod", 3, "dxgi.dll", {}, true).catch((error) => ({ error: String(error), blockers: [] }) as unknown as Plan);
  jot("graphics plan", { game: game.title, blockers: plan.blockers, error: plan.error });
  return [...out, { name: "Cài được XeMFG ×3 + FSR 4.1", good: !plan.error && !plan.blockers.length, text: plan.error ? why(plan.error, plan.detail) : blocked(plan) || "Sẵn sàng, chưa cài gì" }];
}

/** A game was closed while a fault is looked for: did what was put into it run? */
export async function proveAfter(app: number, title: string): Promise<void> {
  const own = state.graphics[String(app >>> 0)] ?? state.graphics[String(app)];
  if (!recording.on || !own?.installId || own.status === "off") return;
  const found = await verify(own.installId, 0).catch((error) => ({ error: String(error) }) as Awaited<ReturnType<typeof verify>>);
  jot("graphics proof", { title, ...found });
  const text = found.error ? why(found.error) : (found.missing ?? []).map((one) => why(one)).join(" ");
  if (text) fault("graphics-not-running", `${title}: ${text}`, found);
  if (recording.test) check("Frame Gen chạy trong game", !text, text || `Đã chạy ×${found.multiplier}${found.model ? `, ${found.model}` : ""}`);
  void loadGraphics();
}

/** Ends what the last run of Game Hub left half done. */
export function startGraphics(): () => void {
  const timer = setTimeout(async () => {
    const answer = await getState().catch(() => undefined);
    for (const one of answer?.left?.undone ?? []) {
      if (one.app) await editOptions(one.app, (now) => (now === one.newOptions && one.newOptions !== one.oldOptions ? one.oldOptions : undefined));
    }
    for (const one of answer?.left?.waiting ?? []) {
      if (one.why !== "OPTIONS" || !one.receiptId) continue;
      const now = await readOptions(one.app);
      if (now === undefined) continue;
      if (now === one.newOptions) await commit(one.installId, one.receiptId, now).catch(() => undefined);
      else await rollback(one.installId, one.receiptId, now).catch(() => undefined);
    }
  }, 22000);
  return () => clearTimeout(timer);
}

