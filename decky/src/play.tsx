import {
  ConfirmModal,
  Focusable,
  showModal,
} from "@decky/ui";
import { addEventListener, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import type { ReactNode } from "react";
import {
  FaCloudDownloadAlt,
  FaCloudUploadAlt,
  FaExclamation,
  FaGamepad,
  FaHandPointer,
  FaLinux,
  FaTrophy,
  FaWindows,
} from "react-icons/fa";

import { callable } from "./calls";
import {
  AMBER,
  BLUE,
  GREEN,
  RED,
  explain,
  minor,
  oneLine,
  row,
  say,
  size,
} from "./shared";

export interface Part {
  name: string;
  playedMs: number;
}

export interface GamePlay {
  title: string;
  steam: number | null;
  shortcuts: number[];
  totalMs: number;
  todayMs: number;
  weekMs: number;
  monthMs: number;
  sessions: number;
  firstMs: number;
  lastMs: number;
  running: boolean;
  devices: Part[];
}

export interface Summary {
  totalMs: number;
  todayMs: number;
  weekMs: number;
  monthMs: number;
  sessions: number;
  averageMs: number;
  yearMs?: number;
  /** An older helper doesn't count these. */
  months?: Part[];
  calendar?: Part[];
  streak?: number;
  longest?: number;
  best?: Part | null;
  systems?: Part[];
  days: Part[];
  devices: Part[];
  games: GamePlay[];
}

export interface Entry {
  id: string;
  kind: "played" | "uploaded" | "restored" | "conflict" | "chosen";
  title: string;
  steam?: number;
  startedMs: number;
  endedMs: number;
  playedMs: number;
  end: "running" | "closed" | "interrupted";
  size?: number;
  note?: string;
  device: string;
  system: string;
}

export interface Timeline {
  summary?: Summary;
  entries?: Entry[];
  error?: string;
}

/** What is counted, and how a game's page in Steam shows it. */
/** How Game Hub looks: see theme.tsx. */
export interface Look {
  color?:
    | "hub" | "steam" | "violet" | "red" | "green" | "pilot" | "steel" | "ember" | "neon" | "noir" | "console"
    | "oled" | "ocean" | "aurora" | "ice" | "emerald" | "amber" | "crimson" | "titan" | "sunset" | "art";
  /** The accent of the user's own, as a place on the color wheel. */
  hue?: number;
  /** 90 to 120, of the usual size. */
  text?: number;
  /** How round the corners are; without it as the look has them. */
  round?: number;
  /** The letters: Game Hub's own, or those of Steam and its theme. */
  font?: "steam";
  /** Less room between things. */
  dense?: boolean;
  /** How dark the page is over its picture, in percent. */
  dark?: number;
  /** Nothing moves and nothing is blurred, for the battery. */
  plain?: boolean;
  /** How pages are laid out: lists, tiles, or large pictures. */
  layout?: "list" | "tiles" | "poster";
  /** The user's own picture behind everything: a file on this device. */
  wall?: string;
  /** The game's picture behind the page. */
  picture?: boolean;
  blur?: number;
  clear?: number;
  motion?: boolean;
}

export interface Settings {
  /** The pages as they were before 1.4.1. */
  classic?: boolean;
  /** Frame generation, while it is tried out. */
  graphics?: boolean;
  /** The look of 1.4.2 was put on, once. */
  look142?: boolean;
  /** Hidden achievements show what they are. */
  spoilers?: boolean;
  look?: Look;
  /** What it was before Game Hub's own look came, to go back to. */
  lookBefore?: Look;
  play: boolean;
  saves: boolean;
  show?: boolean;
  right?: boolean;
  /** The hours on a game's page stand at the left; else at the right. */
  left?: boolean;
  compact?: boolean;
  today?: boolean;
  last?: boolean;
  save?: boolean;
  /** The sum of all devices where Steam shows its own hours. */
  steam?: boolean;
  /** Which messages come over a game. */
  tellSave?: boolean;
  tellTrophy?: boolean;
  quiet?: boolean;
  /** Only achievements few players have come over a game. */
  onlyRare?: boolean;
  tellOpen?: boolean;
  sound?: "chime" | "bell" | "game" | "deep" | "off";
  /** 0 to 100. */
  volume?: number;
  /** How long a popup stays, in seconds. */
  popupSeconds?: number;
  /** Listens in the games that tell their achievements to nobody. */
  live?: boolean;
  /** Steam's own games are in the library too. */
  steams?: boolean;
  hidden?: string[];
  /** The user's favourites, by their keys. */
  pinned?: string[];
  /** The first page: its parts in the user's order, and those left out. */
  home?: string[];
  homeOff?: string[];
  /** Which games stand in the row of the first page. */
  shelf?: "recent" | "pinned" | "new" | "almost" | "installed";
  /** The library may be laid out unlike the other pages. */
  libraryLayout?: "list" | "tiles" | "poster";
  /** Deleted here: back in the list once they are installed again. */
  deleted?: string[];
  /** After the screen was turned off: to sleep when nothing is left to load. */
  sleepAfter?: boolean;
  muted?: string[];
  /** Steam's numbers of the games recording isn't turned on for. */
  cupsOff?: number[];
  /** The user's words on a game, by its key. */
  notes?: Record<string, string>;
  /** Games to look at later. */
  wished?: { shop: string; objectId: string; title: string }[];
  /** Own collections: a name, and the keys of its games. */
  sets?: Record<string, string[]>;
  /** Folders the user goes to often. */
  folders?: string[];
  /** The last things looked for in the store. */
  searched?: string[];
}

const getTimeline = callable<[], Timeline>("timeline");
export const deleteEntries = callable<[ids: string[]], { error?: string }>("delete_entries");
export const getSettings = callable<[], Settings>("play_settings");
export const saveSettings = callable<[wanted: Settings], { error?: string }>("set_play_settings");

export function long(ms: number): string {
  const minutes = Math.round(ms / 60000);
  if (minutes < 60) return `${minutes} phút`;
  const rest = minutes % 60;
  return `${Math.floor(minutes / 60)} giờ${rest ? ` ${rest} phút` : ""}`;
}

/** The same in a small place: hours alone, with a half where there are few. */
export const brief = (ms: number): string =>
  ms < 3600000
    ? `${Math.round(ms / 60000)} phút`
    : `${(ms / 3600000).toLocaleString("vi-VN", { maximumFractionDigits: ms < 36000000 ? 1 : 0 })} giờ`;

export const clock = (ms: number) => new Date(ms).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" });
const midnight = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);

export function day(ms: number): string {
  const back = Math.round((midnight(Date.now()) - midnight(ms)) / 86400000);
  if (back === 0) return "Hôm nay";
  if (back === 1) return "Hôm qua";
  return new Date(ms).toLocaleDateString("vi-VN", { weekday: "long", day: "numeric", month: "numeric", year: "numeric" });
}

export function useTimeline() {
  const [timeline, setTimeline] = useState<Timeline>();
  const load = useCallback(async () => {
    setTimeline(await getTimeline().catch((error) => ({ error: String(error) })));
  }, []);
  useEffect(() => {
    load();
    const listeners = (["played", "synced", "hours"] as const).map((name) => [name, addEventListener(name, load)] as const);
    return () => listeners.forEach(([name, listener]) => removeEventListener(name, listener));
  }, [load]);
  return { timeline, load };
}

const LOOKS: Record<string, { icon: ReactNode; color: string; text: string }> = {
  played: { icon: <FaGamepad />, color: GREEN, text: "" },
  uploaded: { icon: <FaCloudUploadAlt />, color: BLUE, text: "Đã đưa save lên Drive" },
  restored: { icon: <FaCloudDownloadAlt />, color: BLUE, text: "Đã lấy save mới về" },
  conflict: { icon: <FaExclamation />, color: RED, text: "Hai máy có save khác nhau" },
  chosen: { icon: <FaHandPointer />, color: AMBER, text: "Bạn đã chọn bản save" },
  unlocked: { icon: <FaTrophy />, color: "#f0c25a", text: "Mở cúp" },
  earlier: { icon: <FaGamepad />, color: GREEN, text: "Đã chơi từ trước" },
};
/** A newer version on another device may write what isn't known here. */
const lookOf = (entry: Entry) => LOOKS[entry.kind] ?? { icon: <FaExclamation />, color: "#a9b0bc", text: "Mục của phiên bản mới hơn" };

function describe(entry: Entry): string {
  if (entry.kind !== "played") {
    return `${lookOf(entry).text}${entry.size ? `, ${size(entry.size)}` : ""}`;
  }
  if (entry.end === "running") return `Đang chơi, được ${long(entry.playedMs)}`;
  const stopped = entry.end === "interrupted" ? ", máy hoặc app tắt giữa chừng" : "";
  return `Chơi ${long(entry.playedMs)}, đến ${clock(entry.endedMs)}${stopped}`;
}

/** What was noted of one time: see session.tsx. */
let openPlayed: (entry: Entry, remove: () => void) => void = (_, remove) => remove();
export function setPlayedPage(own: typeof openPlayed): void {
  openPlayed = own;
}

export function EntryRow({ entry, done }: { entry: Entry; done: () => void }) {
  const [focused, setFocused] = useState(false);
  const { icon, color } = lookOf(entry);
  const ask = () =>
    showModal(
      <ConfirmModal
        strTitle={`Xóa mục này của ${entry.title}?`}
        strDescription={`${day(entry.startedMs)} ${clock(entry.startedMs)}, ${entry.device}. ${describe(entry)}. Mục này mất khỏi lịch sử trên mọi máy, save thì không đổi.`}
        strOKButtonText="Xóa"
        strCancelButtonText="Hủy"
        onOK={async () => {
          const answer = await deleteEntries([entry.id]).catch((error) => ({ error: String(error) }));
          if (answer?.error) say("Dòng thời gian", explain(answer.error));
          done();
        }}
      />,
    );
  const open = entry.kind === "played" ? () => openPlayed(entry, ask) : ask;
  return (
    <Focusable
      onActivate={entry.end === "running" ? undefined : open}
      onClick={entry.end === "running" ? undefined : open}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{ ...row, padding: "6px 8px", borderRadius: "10px", background: focused ? "#ffffff2e" : "transparent" }}
    >
      <div style={{ ...minor, width: "38px", flex: "none", textAlign: "right" }}>{clock(entry.startedMs)}</div>
      <div
        style={{
          width: "26px",
          height: "26px",
          flex: "none",
          borderRadius: "50%",
          background: `${color}2e`,
          color,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          fontSize: "13px",
        }}
      >
        {icon}
      </div>
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ ...oneLine, fontSize: "14px", lineHeight: "18px", fontWeight: 600, color: "#fff" }}>
          {entry.title}
        </div>
        <div style={minor}>
          {describe(entry)}, {entry.system === "windows" ? <FaWindows /> : <FaLinux />} {entry.device}
        </div>
        {entry.note && <div style={{ ...minor, color: AMBER }}>{entry.note}</div>}
      </div>
    </Focusable>
  );
}

export const FILTERS: [string, string, (entry: Entry) => boolean][] = [
  ["all", "Tất cả", () => true],
  ["played", "Phiên chơi", (entry) => entry.kind === "played"],
  ["saves", "Save", (entry) => entry.kind !== "played"],
  ["windows", "Windows", (entry) => entry.system === "windows"],
  ["linux", "Bazzite", (entry) => entry.system === "linux"],
];

/** Changes reach the badge without a restart. */
export const watchers = new Set<(settings: Settings) => void>();
