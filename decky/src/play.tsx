import {
  ConfirmModal,
  Focusable,
  afterPatch,
  appDetailsClasses,
  createReactTreePatcher,
  findInReactTree,
  showModal,
  useParams,
} from "@decky/ui";
import { addEventListener, callable, removeEventListener, routerHook } from "@decky/api";
import { Component, useCallback, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import {
  FaCloudDownloadAlt,
  FaCloudUploadAlt,
  FaExclamation,
  FaGamepad,
  FaHandPointer,
  FaLinux,
  FaWindows,
} from "react-icons/fa";

import { pageOf, readPage, steamTimeOf } from "./steamtime";
import {
  AMBER,
  BLUE,
  GREEN,
  GREY,
  RED,
  WORDS,
  explain,
  getLive,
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
  color?: "steam" | "violet" | "red" | "green";
  /** The game's picture behind the page. */
  picture?: boolean;
  blur?: number;
  clear?: number;
  motion?: boolean;
}

export interface Settings {
  look?: Look;
  play: boolean;
  saves: boolean;
  show?: boolean;
  right?: boolean;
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
  /** Steam's own games are in the library too. */
  steams?: boolean;
  hidden?: string[];
  /** Deleted here: back in the list once they are installed again. */
  deleted?: string[];
  muted?: string[];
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

const clock = (ms: number) => new Date(ms).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" });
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

/** The last two weeks, a bar a day. */
export function Days({ days }: { days: Part[] }) {
  const most = Math.max(...days.map((one) => one.playedMs), 1);
  return (
    <div>
      <div style={{ display: "flex", alignItems: "flex-end", gap: "3px", height: "54px" }}>
        {days.map((one, at) => (
          <div
            key={one.name}
            style={{
              flex: 1,
              height: `${one.playedMs ? Math.max(6, (one.playedMs / most) * 100) : 3}%`,
              borderRadius: "3px 3px 0 0",
              background: !one.playedMs ? "#ffffff24" : at === days.length - 1 ? GREEN : BLUE,
            }}
          />
        ))}
      </div>
      <div style={{ ...minor, fontSize: "10px", display: "flex", justifyContent: "space-between", marginTop: "4px" }}>
        <span>2 tuần trước</span>
        <span>Nhiều nhất {long(most === 1 ? 0 : most)}</span>
        <span>Hôm nay</span>
      </div>
    </div>
  );
}

const LOOKS: Record<Entry["kind"], { icon: ReactNode; color: string; text: string }> = {
  played: { icon: <FaGamepad />, color: GREEN, text: "" },
  uploaded: { icon: <FaCloudUploadAlt />, color: BLUE, text: "Đã đưa save lên Drive" },
  restored: { icon: <FaCloudDownloadAlt />, color: BLUE, text: "Đã lấy save mới về" },
  conflict: { icon: <FaExclamation />, color: RED, text: "Hai máy có save khác nhau" },
  chosen: { icon: <FaHandPointer />, color: AMBER, text: "Bạn đã chọn bản save" },
};

function describe(entry: Entry): string {
  if (entry.kind !== "played") {
    return `${LOOKS[entry.kind].text}${entry.size ? `, ${size(entry.size)}` : ""}`;
  }
  if (entry.end === "running") return `Đang chơi, được ${long(entry.playedMs)}`;
  const stopped = entry.end === "interrupted" ? ", máy hoặc app tắt giữa chừng" : "";
  return `Chơi ${long(entry.playedMs)}, đến ${clock(entry.endedMs)}${stopped}`;
}

export function EntryRow({ entry, done }: { entry: Entry; done: () => void }) {
  const [focused, setFocused] = useState(false);
  const { icon, color } = LOOKS[entry.kind];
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
  return (
    <Focusable
      onActivate={entry.end === "running" ? undefined : ask}
      onClick={entry.end === "running" ? undefined : ask}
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

// ---- on a game's page in Steam

const shows = (settings: Settings | undefined, name: "show" | "today" | "last" | "save") =>
  settings?.[name] ?? true;

/** Changes reach the badge without a restart. */
export const watchers = new Set<(settings: Settings) => void>();

const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

function Badge() {
  const { appid } = useParams<{ appid: string }>();
  const [settings, setSettings] = useState<Settings>();
  const { timeline, load } = useTimeline();
  const [save, setSave] = useState("");
  const place = useRef<HTMLSpanElement & HTMLDivElement>(null);
  const id = toNumber(appid);
  const title = (window as any).appStore?.GetAppOverviewByAppID?.(id)?.display_name ?? "";
  useEffect(() => {
    getSettings().then(setSettings, () => undefined);
    watchers.add(setSettings);
    return () => {
      watchers.delete(setSettings);
    };
  }, []);
  useEffect(() => {
    if (id) steamTimeOf(id).then(load, () => undefined);
  }, [id, load]);
  useEffect(() => {
    // the last sync's answer: nothing is looked up for a badge
    getLive().then(
      ({ live }) => {
        const game = live?.outcome.games?.find(
          (one) => one.steamId === id || (title && plain(one.title) === plain(title)),
        );
        setSave(game ? WORDS[game.status] : "");
      },
      () => undefined,
    );
  }, [id, title, timeline]);
  const game = timeline?.summary?.games.find(
    (one) => one.shortcuts.includes(id) || one.steam === id || (title && plain(one.title) === plain(title)),
  );
  useEffect(() => {
    // Steam fills its page a while after it opens
    const timer = setTimeout(() => id && place.current && readPage(place.current.ownerDocument, id), 2500);
    return () => clearTimeout(timer);
  }, [id]);
  if (!settings || !shows(settings, "show") || !game) return <span ref={place} />;
  const devices = game.devices.map((one) => one.name).join(", ");
  return (
    <div
      ref={place}
      style={{
        position: "absolute",
        top: "48px",
        [settings.right ? "right" : "left"]: "20px",
        zIndex: 5,
        maxWidth: "320px",
        padding: settings.compact ? "6px 12px" : "10px 14px",
        borderRadius: "12px",
        background: "#0e141be0",
        borderLeft: `3px solid ${game.running ? GREEN : BLUE}`,
        color: "#fff",
        pointerEvents: "none",
      }}
    >
      <div style={{ fontWeight: 700, fontSize: "15px", lineHeight: "20px" }}>{long(game.totalMs)}</div>
      {!settings.compact && (
        <div style={{ ...minor, fontSize: "12px", lineHeight: "17px" }}>
          {shows(settings, "today") && (
            <div>
              Hôm nay {long(game.todayMs)}, tuần này {long(game.weekMs)}
            </div>
          )}
          {shows(settings, "last") && (
            <div>{game.running ? "Đang chơi" : `Chơi gần nhất: ${day(game.lastMs).toLowerCase()}`}</div>
          )}
          {devices && <div style={oneLine}>{devices}</div>}
          {shows(settings, "save") && save && <div>Save: {save.toLowerCase()}</div>}
          <div style={{ fontSize: "10px", color: GREY }}>Giờ chơi Game Hub, mọi máy</div>
        </div>
      )}
    </div>
  );
}

const toNumber = (text: string) => parseInt(text, 10) || 0;

/** Whatever goes wrong in the badge, Steam's page stays. */
class Safe extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

const GAME_PAGE = "/library/app/:appid";

/** Adds the badge to a game's page; undone by what it returns. Steam's page
 * has no official place for it: when an update changes the page, the badge is
 * gone and nothing else. */
export function patchGamePage(): () => void {
  const patch = (tree: any) => {
    try {
      const route = findInReactTree(tree, (node: any) => node?.renderFunc);
      if (!route) return tree;
      const handler = createReactTreePatcher(
        [
          (node: any) => {
            const found = findInReactTree(node, (one: any) => one?.props?.children?.props?.overview)?.props
              ?.children;
            pageOf(found?.props?.overview, found?.props?.details);
            return found;
          },
        ],
        (_: unknown, page: any) => {
          try {
            const container = findInReactTree(
              page,
              (one: any) =>
                Array.isArray(one?.props?.children) &&
                one?.props?.className?.includes(appDetailsClasses.InnerContainer),
            );
            const children = container?.props?.children;
            if (Array.isArray(children) && !children.some((one: any) => one?.key === "gamehub-play")) {
              children.splice(
                1,
                0,
                <Safe key="gamehub-play">
                  <Badge />
                </Safe>,
              );
            }
          } catch (error) {
            console.warn("[Game Hub] badge", error);
          }
          return page;
        },
      );
      afterPatch(route, "renderFunc", handler);
    } catch (error) {
      console.warn("[Game Hub] game page", error);
    }
    return tree;
  };
  routerHook.addPatch(GAME_PAGE, patch);
  return () => routerHook.removePatch(GAME_PAGE, patch);
}
