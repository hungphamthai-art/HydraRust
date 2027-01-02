import { callable } from "./calls";
import { Focusable } from "@decky/ui";

import { useState } from "react";
import { FaCloudDownloadAlt, FaCloudUploadAlt, FaGamepad, FaGoogleDrive, FaSearch } from "react-icons/fa";
import type { CSSProperties, ReactNode } from "react";

export type Status =
  | "synced"
  | "local-newer"
  | "cloud-newer"
  | "conflict"
  | "local-missing"
  | "not-installed"
  | "needs-confirmation"
  | "ignored"
  | "busy"
  | "blocked";

export interface Version {
  id: string;
  device: string;
  createdMs: number;
  files: number;
  size: number;
  newest: boolean;
  /** Kept for good, and the user's words on it. */
  pinned?: boolean;
  note?: string;
}

/** One of several saves of a game: each time it is added to Steam again it
 * gets a new Proton folder. */
export interface Copy {
  prefix: string;
  files: number;
  size: number;
  modifiedMs: number;
  used: boolean;
}

export interface Missing {
  game: string;
  title: string;
  steamId: number | null;
  inRegistry: boolean;
  suggested: string[];
}

export interface Unknown {
  path: string;
  name: string;
  files: number;
  size: number;
  modifiedMs: number;
  maybe: string | null;
}

export interface Finding {
  learning?: boolean;
  step: "preparing" | "waiting" | "playing" | "found" | "nothing" | "stopped";
  game: string;
  title: string;
  running: boolean;
  places: { path: string; files: string[]; likely: boolean; payload?: boolean; sure: boolean; modifiedMs?: number }[];
  error?: string;
}

export interface Junk {
  path: string;
  kind: "prefix" | "shaders" | "kept";
  id: string;
  title: string;
  size: number;
  modifiedMs: number;
  programs: string[];
  recent: boolean;
}

export interface Cleaned {
  freed?: number;
  deleted?: string[];
  saves?: string[];
  failed?: [string, string][];
  error?: string;
}

export interface Game {
  game: string;
  title: string;
  steamId: number | null;
  system: string;
  status: Status;
  confidence: "high" | "medium" | "low" | null;
  places: string[];
  localFiles: number;
  localSize: number;
  localModifiedMs: number;
  versions: Version[];
  copies?: Copy[];
  account?: string | null;
  moved?: boolean;
  /** Other places here with the same save, and those with one of their own. */
  together?: string[];
  parted?: string[];
  message: string | null;
}

export interface Outcome {
  games?: Game[];
  uploaded?: string[];
  restored?: string[];
  offline?: string | null;
  withoutSaves?: Missing[];
  unknown?: Unknown[];
  lastSyncMs?: number;
  error?: string;
}

export interface Live {
  phase: "done" | "checking" | "scanning" | "uploading" | "downloading";
  title: string;
  files: number;
  size: number;
  done: number;
  total: number;
  outcome: Outcome;
}

export interface Info {
  connected?: boolean;
  device?: string;
  auto?: boolean;
  error?: string;
}

export interface Update {
  version?: string;
  url?: string;
  sha256?: string;
  current?: string;
  newer?: boolean;
  error?: string;
}

export interface Synced {
  uploaded?: string[];
  restored?: string[];
  conflicts?: string[];
  found?: string[];
  error?: string;
}

export const info = callable<[], Info>("info");
export const setAuto = callable<[on: boolean], void|{error?:string}>("set_auto");
export const getLive = callable<[], { running?: boolean; live?: Live; error?: string }>("live");
export const status = callable<[], Outcome>("status");
export const sync = callable<[], Outcome>("sync");
export const choose = callable<[game: string, system: string, version: string], { error?: string }>("choose");
export const confirm = callable<[games: string[]], { error?: string }>("confirm");
export const ignore = callable<[game: string], { error?: string }>("ignore");
type Done = { error?: string };
export const setFolders = callable<[game: string, paths: string[]], Done>("folders");
/** What became of a save on this device. */
export interface Trace {
  atMs: number;
  game: string;
  title: string;
  what: "new-place" | "unsure" | "new-id" | "mapped" | "restored" | "backed-up" | "conflict" | "taken-back";
  from: string;
  to: string;
  backup?: string;
}
export const getTraces = callable<[], { traces?: Trace[]; error?: string }>("traces");
export const takeBack = callable<[game: string, backup: string], Done>("take_back");
const lastOf = (path: string) => path.split(/[\\/]/).filter(Boolean).slice(-3).join("/");
export function describeTrace({ what, from, to }: Trace): string {
  if (what === "new-place") return `Game lưu ở chỗ mới: ${lastOf(to)}`;
  if (what === "unsure") return `Có file giống save ở ${lastOf(to)} nhưng chưa chắc, app chưa đụng vào`;
  if (what === "new-id") return `Đổi ID: ${from} sang ${to}`;
  if (what === "mapped") return `Đã chép save từ ${from} vào ${lastOf(to)}`;
  if (what === "restored") return `Đã lấy save từ ${from}`;
  if (what === "conflict") return `Khác với save của ${from}`;
  if (what === "taken-back") return "Đã lấy lại save trước đó";
  return "Đã sao lưu";
}

export const useCopy = callable<[game: string, prefix: string], Done>("use_copy");
export const findSave = callable<[game: string], Done>("find");
export const getFinding = callable<[], Finding>("finding");
export const stopFinding = callable<[], void|{resumed?:boolean;error?:string}>("stop_finding");
export const listJunk = callable<[inUse: string[]], { junk?: Junk[]; error?: string }>("list_junk");
export const deleteJunk = callable<[paths: string[], inUse: string[]], Cleaned>("delete_junk");
export interface Playing {
  /** Which time it ran. */
  session?: string;
  step: "fresh" | "ready" | "searching" | "found" | "needs-you" | "written" | "missing" | "closed";
  title: string;
  steam: number | null;
  shortcut: number | null;
  modifiedMs: number;
  files: number;
  synced: boolean;
  place: string;
}
export const nowPlaying = callable<[], Playing | null>("now_playing");
/** What to tell about the game that runs. */
export function describePlaying(now: Playing): string {
  switch (now.step) {
    case "ready":
      return now.synced
        ? `Lần quét trước khớp với Drive, lần lưu gần nhất ${ago(now.modifiedMs)}.`
        : `Đã nhận diện save, lần lưu gần nhất ${ago(now.modifiedMs)}.`;
    case "fresh":
      return "Bản cài đặt mới chưa có save. Đóng game để khôi phục save từ Drive, sau đó mở lại.";
    case "searching":
      return "Đang nhận diện vị trí save.";
    case "found":
      return `Đã nhận diện vị trí save${now.modifiedMs ? `, lần lưu gần nhất ${ago(now.modifiedMs)}` : ""}.`;
    case "needs-you":
      return "Save của game này cần được xác nhận trong Game Hub.";
    case "written":
      return "Đã ghi nhận save mới.";
    case "missing":
      return "Chưa nhận diện được save. Chọn thư mục save trong mục Cloud Save.";
    default:
      return "";
  }
}
export const checkUpdate = callable<[], Update>("check_update");
export const downloadUpdate = callable<[], { path?: string; error?: string; feed?:Update }>("download_update");
export const connect = callable<[], { open?: string; error?: string }>("connect");

export const WORDS: Record<Status, string> = {
  synced: "Đã đồng bộ",
  "local-newer": "Chờ sao lưu",
  "cloud-newer": "Drive có bản mới",
  conflict: "Xung đột",
  "local-missing": "Thiếu save trên máy",
  "not-installed": "Có trên Drive",
  "needs-confirmation": "Chờ xác nhận",
  ignored: "Không đồng bộ",
  busy: "Đang chơi",
  blocked: "Chưa đồng bộ được",
};
// what needs the user comes first
export const ORDER: Status[] = [
  "conflict",
  "needs-confirmation",
  "blocked",
  "local-missing",
  "busy",
  "cloud-newer",
  "local-newer",
  "synced",
  "not-installed",
  "ignored",
];

export const size = (bytes: number) =>
  bytes >= 1000 * 1024 ** 3
    ? `${(bytes / 1024 ** 4).toFixed(2)} TB`
    : bytes >= 1024 ** 3
    ? `${(bytes / 1024 ** 3).toFixed(1)} GB`
    : bytes < 1024 * 1024
      ? `${Math.ceil(bytes / 1024)} KB`
      : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
export const time = (ms: number) => (ms ? new Date(ms).toLocaleString("vi-VN") : "chưa có");
export function ago(ms: number): string {
  if (!ms) return "chưa lần nào";
  const minutes = Math.max(0, Math.floor((Date.now() - ms) / 60000));
  if (minutes < 1) return "vừa xong";
  if (minutes < 60) return `${minutes} phút trước`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)} giờ trước`;
  return `${Math.floor(minutes / 1440)} ngày trước`;
}

export function explain(error: string): string {
  if (error.includes("rclone: drive-auth")) return "Phiên Google đã hết hạn hoặc bị thu hồi. Đăng nhập lại bằng đúng tài khoản và ứng dụng Google cũ.";
  if (error.includes("rclone: drive-quota")) return "Google Drive đã hết dung lượng. Giải phóng chỗ rồi thử lại.";
  if (error.includes("rclone: drive-rate")) return "Google đang giới hạn số yêu cầu. Đợi vài phút rồi thử lại.";
  if (error.includes("rclone: drive-permission")) return "Google từ chối truy cập. Kiểm tra quyền và Drive API của ứng dụng đang dùng.";
  if (error.includes("rclone: drive-network")) return "Không kết nối được với Google. Kiểm tra mạng và thử lại.";
  if (error.includes("drive-readback")) return "Dữ liệu tải về không khớp. Chưa xác nhận được Drive.";
  if (error.includes("missing-sync")) return "Không khởi chạy được gamehub-sync. Cài lại ZIP đầy đủ và kiểm tra quyền chạy.";
  if (error.includes("missing-rclone")) return "Thiếu rclone hoặc không có quyền chạy. Cài lại ZIP đầy đủ.";

  if (error.startsWith("not-connected")) return "Chưa đăng nhập Google Drive.";
  if (error.includes("client_secret")) return "Chưa thấy file client_secret….json trong thư mục Downloads.";
  if (error.includes("can't be a save folder")) return "Thư mục này quá rộng, không dùng làm chỗ lưu save được.";
  if (error === "still-unpacking") return "Đang giải nén. Chờ xong rồi mới hủy được.";
  if (error === "still-working") return "Game này chưa xử lý xong.";
  if (error === "steam-slow") return "Steam chưa nhận game. Chờ một chút rồi bấm lại.";
  if (error === "the program is gone") return "File chạy không còn ở đó. Bấm Dò lại.";
  if (error === "choose-id") return "Máy này dùng ID khác với bản save. Bấm Đổi ID để chọn ID của bạn.";
  if (error === "choose-folder" || error.startsWith("no place here")) return "App chưa biết game lưu ở đâu trên máy này. Bấm Chọn thư mục khác.";
  if (error === "other-kind") return "Game đang lưu ở chỗ khác trên máy này và chỗ đó đã đồng bộ. Đây là bản cũ của chỗ kia, vẫn giữ trên Drive. Không cần làm gì.";
  if (error === "bad-id") return "ID chỉ gồm chữ, số, gạch ngang và gạch dưới.";
  if (error === "nothing-chosen") return "Chưa chọn file nào để ghi.";
  if (error === "two-in-one") return "Hai file sẽ bị ghi chung một chỗ. Chọn ID hoặc thư mục khác.";
  if (error === "no such version") return "Bản này không còn. Đồng bộ lại rồi xem.";
  if (error === "same-save") return "Bản này đã có sẵn trên Drive.";
  if (error === "empty-backup") return "Trong backup chỉ có file cài đặt của game này, không có save.";
  if (error.startsWith("no-backup: this game")) return "Backup này không có game đó.";
  if (error.startsWith("no-backup")) return "File này không có backup của Ludusavi.";
  if (error.startsWith("zip:")) return "Không mở được file .zip này.";
  if (error.includes("is not there")) return "Không còn thấy chỗ này.";
  if (error.includes("in use")) return "Đang được dùng.";
  if (error.includes("personal files")) return "Có quá nhiều file cá nhân bên trong, bạn xem lại trước.";
  if (error.includes("list of games can't be read")) return "Không đọc được danh sách game của Steam nên chưa dám dọn.";
  if (error.startsWith("disk-full:")) return "Máy không đủ chỗ trống để cài.";
  if (error.includes("the game is running")) return "Game đang chạy. Đóng game rồi thử lại.";
  if (error.startsWith("damaged download")) return "File tải về bị hỏng. Thử lại lần nữa.";
  if (error.includes("no longer in Drive")) return "Bản này không còn trên Drive.";
  if (error.includes("it was stopped")) return "Đã dừng. Bấm Cài lại thì tải tiếp từ chỗ cũ.";
  if (error.includes("leads out of the game")) return "Thư mục game có liên kết ra ngoài nên app không dám ghi.";
  if (error === "broken-save") return "Save trên máy này có vẻ bị hỏng vì tắt giữa lúc đang ghi. Chọn bản tốt gần nhất ở dưới.";
  if (error === "steam-cloud") return "Steam Cloud giữ save trên máy này, app chỉ chép lên Drive.";
  if (error.startsWith("id-inside")) return "Save này ghi ID bên trong và khác bản app biết, nên app không dám sửa. File gốc còn nguyên.";
  if (error === "first-start") return "Drive có save cũ, còn máy này vừa tạo save mới. Muốn chơi tiếp save cũ thì chọn bản trên Drive.";
  if (error === "new-install") return "Bản cài mới có save riêng, khác save cũ. Chọn bản bạn muốn chơi tiếp.";
  if (error.includes("isn't one game's own")) return "Thư mục này có thể chứa thứ khác nên app không dám xóa.";
  if (error.startsWith("app-open:")) return "App Game Hub đang mở. Đóng app đó rồi thử lại.";
  if (error === "disk-full") return "Ổ này không đủ chỗ trống. Chọn ổ khác trong Nguồn tải.";
  if (error.startsWith("not-ours")) return "Thư mục này không phải do Game Hub tải, hoặc game đang chạy từ đó, nên app không xóa.";
  if (error.startsWith("file-kept")) return "Thư mục này của hệ thống, của Steam hoặc chứa nhiều thứ khác, app không động vào.";
  if (error === "file-there") return "Chỗ đó đã có thư mục cùng tên.";
  if (error === "file-into-itself") return "Không để vào chính nó được.";
  if (error === "stopped") return "Đã dừng. File gốc vẫn còn nguyên.";
  if (error.startsWith("pack-failed")) return "Nén bị lỗi. Xem ổ còn đủ chỗ không.";
  if (error === "already-sweeping") return "Đang quét hoặc dọn, chờ xong đã.";
  if (error === "has-save") return "Có save bên trong nên app giữ lại.";
  if (error === "changed") return "Vừa có thay đổi bên trong nên app giữ lại. Quét lại rồi thử.";
  if (error === "flatpak") return "Flatpak không cho gỡ. Có thể cần quyền của máy.";
  if (error === "file-gone") return "Không còn thấy thư mục này.";
  if (error === "file-name") return "Tên thư mục không dùng được.";
  if (error.startsWith("file-copy")) return `Chưa chuyển được, bản gốc vẫn còn nguyên: ${error.slice(11)}`;
  if (error === "already-moving") return "Đang xử lý file khác, chờ xong đã.";
  if (error === "already-loading") return "Lượt tải đang chạy. Đã mở tiến trình.";
  if (error === "already-paused") return "Đang tạm dừng. Chọn Tải tiếp trong Hàng đợi.";
  if (error === "already-queued") return "Đang đợi lượt. Chọn Tải trước để ưu tiên.";
  if (error === "awaiting-source") return "Đang chờ dịch vụ chuẩn bị file.";
  if (error === "missing-task") return "Chưa thấy lượt tải. Mở Tải xuống để kiểm tra hoặc chọn lại nguồn.";
  if (error === "stale-task") return "Lượt tải đã thay đổi. Đã bỏ qua thao tác cũ.";
  if (error === "retry-source") return "Không còn nguồn tải hợp lệ. Chọn lại trong Bản tải.";
  if (error === "source-known") return "Nguồn này đã có rồi.";
  if (error.startsWith("source:")) return "Không đọc được nguồn này. Xem lại địa chỉ.";
  if (error.startsWith("offline")) return "Không vào được mạng hoặc máy chủ. Thử lại sau.";
  if (error.startsWith("unpack-format")) return "Không giải nén được loại file này.";
  if (error === "unpack-missing") return "Không thấy file vừa tải.";
  if (error.startsWith("unpack-failed")) return "Giải nén bị lỗi, có thể file hỏng.";
  if (error === "not-unpacked") return "File tải về chưa được giải nén.";
  if (error.startsWith("the store stopped")) return "Phần tải game vừa bị dừng. Thử lại.";
  if (error.startsWith("download_error")) return "Link này không tải được. Thử cách tải khác hoặc bản khác.";
  if (error.includes("two saves")) return "Có hai chỗ save giống nhau, hãy chọn một.";
  if (error.startsWith("rclone:")) return "Không vào được Google Drive.";
  if (error.startsWith("busy:")) return "Đang đồng bộ, thử lại sau.";
  return error;
}

// ---- how it looks

export const GREEN = "#4fd18b";
export const BLUE = "#4aa8ff";
export const AMBER = "#ffb84d";
export const RED = "#ff6472";
export const GREY = "#8b95a5";

export const COLORS: Record<Status, string> = {
  synced: GREEN,
  "local-newer": BLUE,
  "cloud-newer": BLUE,
  conflict: RED,
  "local-missing": AMBER,
  "not-installed": GREY,
  "needs-confirmation": AMBER,
  ignored: GREY,
  busy: BLUE,
  blocked: AMBER,
};
export const NEEDS_USER: Status[] = ["conflict", "needs-confirmation", "blocked", "local-missing"];

export const CSS = `
@keyframes gamehub-spin { to { transform: rotate(360deg); } }
@keyframes gamehub-slide { from { transform: translateX(-100%); } to { transform: translateX(350%); } }
.gamehub-spin { animation: gamehub-spin 1.2s linear infinite; }
.gamehub-slide { animation: gamehub-slide 1.4s ease-in-out infinite; }
`;

export const row: CSSProperties = { display: "flex", alignItems: "center", gap: "10px" };
export const oneLine: CSSProperties = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" };
export const minor: CSSProperties = { fontSize: "11px", lineHeight: "15px", color: "#aab4c3" };

/** `part` is 0 to 1, or undefined while the length isn't known. */
export function Bar({ part, color }: { part?: number; color: string }) {
  return (
    <div style={{ height: "6px", borderRadius: "3px", background: "#ffffff1f", overflow: "hidden" }}>
      {part === undefined ? (
        <div
          className="gamehub-slide"
          style={{ height: "100%", width: "30%", borderRadius: "3px", background: color }}
        />
      ) : (
        <div
          style={{
            height: "100%",
            width: `${Math.max(3, part * 100)}%`,
            borderRadius: "3px",
            background: color,
            transition: "width .4s",
          }}
        />
      )}
    </div>
  );
}

/** What goes on, in one look. */
export function Hero(props: {
  color: string;
  icon: ReactNode;
  spin?: boolean;
  title: string;
  text: string;
  detail?: string;
  children?: ReactNode;
}) {
  return (
    <div
      style={{
        padding: "12px",
        borderRadius: "12px",
        background: `linear-gradient(135deg, ${props.color}40, #1a212d 65%)`,
        border: `1px solid ${props.color}55`,
        display: "flex",
        flexDirection: "column",
        gap: "10px",
      }}
    >
      <div style={row}>
        <div
          style={{
            width: "36px",
            height: "36px",
            flex: "none",
            borderRadius: "50%",
            background: props.color,
            color: "#0e141b",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: "17px",
          }}
        >
          <div className={props.spin ? "gamehub-spin" : undefined} style={{ display: "flex" }}>
            {props.icon}
          </div>
        </div>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: "15px", lineHeight: "19px", fontWeight: 700, color: "#fff" }}>{props.title}</div>
          <div style={{ ...minor, ...oneLine }}>{props.text}</div>
        </div>
      </div>
      {props.children}
      {props.detail && <div style={minor}>{props.detail}</div>}
    </div>
  );
}

export function LiveHero({ live }: { live: Live }) {
  if (live.phase === "checking" || live.phase === "scanning") {
    const checking = live.phase === "checking";
    return (
      <Hero
        color={BLUE}
        icon={checking ? <FaGoogleDrive /> : <FaSearch />}
        title={checking ? "Đang xem trên Drive" : "Đang tìm save"}
        text={checking ? "Xem máy khác đã gửi gì" : "Tìm trong mọi game trên máy này"}
      >
        <Bar color={BLUE} />
      </Hero>
    );
  }
  const up = live.phase === "uploading";
  return (
    <Hero
      color={BLUE}
      icon={up ? <FaCloudUploadAlt /> : <FaCloudDownloadAlt />}
      title={`${up ? "Đang tải lên" : "Đang lấy về"} ${live.done + 1}/${live.total}`}
      text={live.title}
      detail={`${live.files} file, ${size(live.size)}. Lần đầu có thể lâu, bạn cứ để máy bật.`}
    >
      <Bar part={live.done / Math.max(1, live.total)} color={BLUE} />
    </Hero>
  );
}

export function Stat({ value, label, color }: { value: number; label: string; color: string }) {
  return (
    <div style={{ flex: 1, padding: "8px 4px", borderRadius: "10px", background: "#ffffff0d", textAlign: "center" }}>
      <div style={{ fontSize: "19px", lineHeight: "23px", fontWeight: 700, color }}>{value}</div>
      <div style={{ ...minor, fontSize: "10px" }}>{label}</div>
    </div>
  );
}

/** The store's picture of a game, or a gamepad. */
export function Cover({ game }: { game: Pick<Game, "steamId"> }) {
  const [failed, setFailed] = useState(false);
  const box: CSSProperties = {
    width: "72px",
    height: "34px",
    flex: "none",
    borderRadius: "5px",
    background: "#ffffff14",
    objectFit: "cover",
  };
  if (!game.steamId || failed) {
    return (
      <div style={{ ...box, display: "flex", alignItems: "center", justifyContent: "center", color: GREY }}>
        <FaGamepad />
      </div>
    );
  }
  return (
    <img
      src={`https://cdn.cloudflare.steamstatic.com/steam/apps/${game.steamId}/header.jpg`}
      loading="lazy"
      style={box}
      onError={() => setFailed(true)}
    />
  );
}

export function GameRow({ game, moving, open }: { game: Game; moving: boolean; open: () => void }) {
  const [focused, setFocused] = useState(false);
  const color = moving ? BLUE : COLORS[game.status];
  const when = game.localFiles ? game.localModifiedMs : (game.versions[0]?.createdMs ?? 0);
  return (
    <Focusable
      onActivate={open}
      onClick={open}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{
        ...row,
        padding: "7px",
        marginBottom: "6px",
        borderRadius: "10px",
        borderLeft: `3px solid ${color}`,
        background: focused ? "#ffffff2e" : "#ffffff0d",
        cursor: "pointer",
      }}
    >
      <Cover game={game} />
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ ...oneLine, fontSize: "13px", lineHeight: "17px", fontWeight: 600, color: "#fff" }}>
          {game.title}
        </div>
        <div style={{ ...minor, ...oneLine, color }}>{moving ? "Đang chuyển…" : WORDS[game.status]}</div>
        <div style={{ ...minor, ...oneLine, fontSize: "10px" }}>
          {ago(when)}
          {game.system === "linux" ? ", bản Linux" : ""}
        </div>
      </div>
    </Focusable>
  );
}

let speak: (title: string, body: string) => void = () => undefined;
/** Who shows it: set once, since the popup itself is made of what is here. */
export const setSpeaker = (own: typeof speak): void => void (speak = own);
export const say = (title: string, body: string) => speak(title, body);
