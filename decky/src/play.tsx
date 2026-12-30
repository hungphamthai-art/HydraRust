import {
  ButtonItem,
  ConfirmModal,
  DialogButton,
  Focusable,
  ModalRoot,
  PanelSection,
  PanelSectionRow,
  Spinner,
  ToggleField,
  afterPatch,
  appDetailsClasses,
  createReactTreePatcher,
  findInReactTree,
  showModal,
  staticClasses,
  useParams,
} from "@decky/ui";
import { addEventListener, callable, removeEventListener, routerHook } from "@decky/api";
import { Component, useCallback, useEffect, useState } from "react";
import type { ReactNode } from "react";
import {
  FaCloudDownloadAlt,
  FaCloudUploadAlt,
  FaExclamation,
  FaGamepad,
  FaHistory,
  FaHandPointer,
  FaLinux,
  FaWindows,
} from "react-icons/fa";

import { steamTimeOf } from "./steamtime";
import {
  AMBER,
  BLUE,
  Cover,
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

interface Part {
  name: string;
  playedMs: number;
}

interface GamePlay {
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

interface Summary {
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

interface Entry {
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

interface Timeline {
  summary?: Summary;
  entries?: Entry[];
  error?: string;
}

/** What is counted, and how a game's page in Steam shows it. */
interface Settings {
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
}

const getTimeline = callable<[], Timeline>("timeline");
const deleteEntries = callable<[ids: string[]], { error?: string }>("delete_entries");
const getSettings = callable<[], Settings>("play_settings");
const saveSettings = callable<[wanted: Settings], { error?: string }>("set_play_settings");

export function long(ms: number): string {
  const minutes = Math.round(ms / 60000);
  if (minutes < 60) return `${minutes} phút`;
  const rest = minutes % 60;
  return `${Math.floor(minutes / 60)} giờ${rest ? ` ${rest} phút` : ""}`;
}

const clock = (ms: number) => new Date(ms).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" });
const midnight = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);

function day(ms: number): string {
  const back = Math.round((midnight(Date.now()) - midnight(ms)) / 86400000);
  if (back === 0) return "Hôm nay";
  if (back === 1) return "Hôm qua";
  return new Date(ms).toLocaleDateString("vi-VN", { weekday: "long", day: "numeric", month: "numeric", year: "numeric" });
}

function useTimeline() {
  const [timeline, setTimeline] = useState<Timeline>();
  const load = useCallback(async () => {
    setTimeline(await getTimeline().catch((error) => ({ error: String(error) })));
  }, []);
  useEffect(() => {
    load();
    const listeners = (["played", "synced"] as const).map((name) => [name, addEventListener(name, load)] as const);
    return () => listeners.forEach(([name, listener]) => removeEventListener(name, listener));
  }, [load]);
  return { timeline, load };
}

/** The last two weeks, a bar a day. */
function Days({ days }: { days: Part[] }) {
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

function Figure({ label, ms }: { label: string; ms: number }) {
  return (
    <div style={{ flex: 1, padding: "8px 4px", borderRadius: "10px", background: "#ffffff0d", textAlign: "center" }}>
      <div style={{ fontSize: "13px", lineHeight: "18px", fontWeight: 700, color: "#fff" }}>{long(ms)}</div>
      <div style={{ ...minor, fontSize: "10px" }}>{label}</div>
    </div>
  );
}

/** The plugin page's part. */
export function PlaySection() {
  const { timeline, load } = useTimeline();
  const summary = timeline?.summary;
  const recent = summary?.games.slice(0, 3) ?? [];
  return (
    <PanelSection title="Giờ chơi">
      {!timeline && <Spinner style={{ height: "1.5em" }} />}
      {timeline?.error && <div style={minor}>{explain(timeline.error)}</div>}
      {summary && !summary.games.length && (
        <div style={minor}>Chưa có gì. App tự ghi khi bạn chơi game ngoài Steam; game Steam thì Steam đã ghi sẵn.</div>
      )}
      {summary && summary.games.length > 0 && (
        <>
          <PanelSectionRow>
            <div style={{ display: "flex", gap: "6px" }}>
              <Figure label="Hôm nay" ms={summary.todayMs} />
              <Figure label="Tuần này" ms={summary.weekMs} />
              <Figure label="Tất cả" ms={summary.totalMs} />
            </div>
          </PanelSectionRow>
          <PanelSectionRow>
            <Days days={summary.days} />
          </PanelSectionRow>
          {recent.map((game) => (
            <div key={game.title} style={{ ...row, padding: "5px 0" }}>
              <Cover game={{ steamId: game.steam }} />
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ ...oneLine, fontSize: "13px", lineHeight: "17px", fontWeight: 600, color: "#fff" }}>
                  {game.title}
                </div>
                <div style={{ ...minor, ...oneLine, color: game.running ? GREEN : minor.color }}>
                  {long(game.totalMs)}, {game.running ? "đang chơi" : day(game.lastMs).toLowerCase()}
                </div>
              </div>
            </div>
          ))}
        </>
      )}
      <PanelSectionRow>
        <ButtonItem layout="below" onClick={() => showModal(<TimelineModal done={load} />)}>
          <span style={{ ...row, justifyContent: "center", gap: "8px" }}>
            <FaHistory /> Dòng thời gian
          </span>
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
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

function EntryRow({ entry, done }: { entry: Entry; done: () => void }) {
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
        <div style={{ ...minor, ...oneLine }}>
          {entry.system === "windows" ? <FaWindows /> : <FaLinux />} {entry.device}. {describe(entry)}
        </div>
        {entry.note && <div style={{ ...minor, color: AMBER }}>{entry.note}</div>}
      </div>
    </Focusable>
  );
}

const FILTERS: [string, string, (entry: Entry) => boolean][] = [
  ["all", "Tất cả", () => true],
  ["played", "Phiên chơi", (entry) => entry.kind === "played"],
  ["saves", "Save", (entry) => entry.kind !== "played"],
  ["windows", "Windows", (entry) => entry.system === "windows"],
  ["linux", "Bazzite", (entry) => entry.system === "linux"],
];

function TimelineModal({ done, closeModal }: { done: () => void; closeModal?: () => void }) {
  const { timeline, load } = useTimeline();
  const [filter, setFilter] = useState("all");
  const [shown, setShown] = useState(40);
  const wanted = FILTERS.find(([name]) => name === filter)?.[2] ?? (() => true);
  const entries = (timeline?.entries ?? []).filter(wanted);
  const groups: { name: string; entries: Entry[] }[] = [];
  for (const entry of entries.slice(0, shown)) {
    const name = day(entry.startedMs);
    if (groups[groups.length - 1]?.name !== name) groups.push({ name, entries: [] });
    groups[groups.length - 1].entries.push(entry);
  }
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>Dòng thời gian</div>
      <Focusable style={{ display: "flex", gap: "6px", margin: "10px 0" }}>
        {FILTERS.map(([name, label]) => (
          <DialogButton
            key={name}
            style={{ minWidth: 0, padding: "8px 4px", fontSize: "13px", background: name === filter ? BLUE : undefined }}
            onClick={() => setFilter(name)}
          >
            {label}
          </DialogButton>
        ))}
      </Focusable>
      {!timeline && <Spinner style={{ height: "2em" }} />}
      {timeline?.error && <div style={{ color: AMBER }}>{explain(timeline.error)}</div>}
      {timeline && !entries.length && <div style={{ margin: "16px 0" }}>Chưa có gì ở đây.</div>}
      {groups.map((group) => (
        <div key={group.name}>
          <div style={{ fontWeight: 700, margin: "14px 0 4px" }}>{group.name}</div>
          <Focusable>
            {group.entries.map((entry) => (
              <EntryRow
                key={entry.id}
                entry={entry}
                done={() => {
                  load();
                  done();
                }}
              />
            ))}
          </Focusable>
        </div>
      ))}
      <Focusable style={{ display: "flex", gap: "8px", marginTop: "16px" }}>
        {entries.length > shown && <DialogButton onClick={() => setShown(shown + 60)}>Xem thêm</DialogButton>}
        <DialogButton onClick={closeModal}>Đóng</DialogButton>
      </Focusable>
    </ModalRoot>
  );
}

// ---- on a game's page in Steam

const shows = (settings: Settings | undefined, name: "show" | "today" | "last" | "save") =>
  settings?.[name] ?? true;

/** Changes reach the badge without a restart. */
const watchers = new Set<(settings: Settings) => void>();

export function PlaySettings() {
  const [settings, setSettings] = useState<Settings>();
  useEffect(() => {
    getSettings().then(setSettings, () => undefined);
  }, []);
  if (!settings) return null;
  const change = async (next: Settings) => {
    setSettings(next);
    const answer = await saveSettings(next).catch((error) => ({ error: String(error) }));
    if (answer?.error) say("Giờ chơi", explain(answer.error));
    watchers.forEach((tell) => tell(next));
  };
  const toggle = (name: keyof Settings, label: string, description?: string, first = true) => (
    <PanelSectionRow>
      <ToggleField
        label={label}
        description={description}
        checked={settings[name] ?? first}
        onChange={(on) => change({ ...settings, [name]: on })}
      />
    </PanelSectionRow>
  );
  return (
    <PanelSection title="Cài đặt giờ chơi">
      {toggle("play", "Ghi giờ chơi", "Game ngoài Steam, trên máy này")}
      {toggle("saves", "Ghi hoạt động save")}
      {toggle("steam", "Tổng giờ ở chỗ giờ chơi của Steam", "Cộng mọi máy, chỉ cho game thêm bằng tay")}
      {toggle("show", "Thẻ giờ chơi trên trang game", "Trong thư viện Steam")}
      {shows(settings, "show") && (
        <>
          {toggle("compact", "Kiểu gọn", "Chỉ một dòng tổng giờ", false)}
          {!settings.compact && toggle("today", "Hôm nay và tuần này")}
          {!settings.compact && toggle("last", "Lần chơi gần nhất")}
          {!settings.compact && toggle("save", "Trạng thái save")}
          {toggle("right", "Đặt bên phải", undefined, false)}
        </>
      )}
    </PanelSection>
  );
}

const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

function Badge() {
  const { appid } = useParams<{ appid: string }>();
  const [settings, setSettings] = useState<Settings>();
  const { timeline, load } = useTimeline();
  const [save, setSave] = useState("");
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
  if (!settings || !shows(settings, "show") || !game) return null;
  const devices = game.devices.map((one) => one.name).join(", ");
  return (
    <div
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
          (node: any) =>
            findInReactTree(node, (one: any) => one?.props?.children?.props?.overview)?.props?.children,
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
