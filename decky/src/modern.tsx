import {pickPerformance} from "./performance";
import { Focusable, Menu, MenuItem, TextField, showContextMenu, showModal } from "@decky/ui";
import { useEffect, useReducer, useRef, useState } from "react";
import type { ReactNode } from "react";
import {
  LuBarChart3, LuBell, LuBox, LuBrush, LuChevronRight, LuCircleDot, LuClock, LuCloud, LuCloudOff, LuCompass, LuDownload, LuFilter, LuFolderOpen, LuGem, LuHeartPulse, LuHistory, LuInfo, LuLanguages, LuLink,
  LuMonitor, LuMonitorUp, LuMoreHorizontal, LuPlay, LuPlus, LuRefreshCw, LuSearch, LuSettings, LuSquare, LuStar, LuStethoscope, LuTrophy,
} from "react-icons/lu";

import { Some, lately } from "./achieve";
import { HoursChart } from "./chart";
import { isOver, change, entriesOf, freshen, games, loadPlay, loadSaves, loadSupport, loadDownloads, readAt, state, waiting } from "./data";
import type { Whole } from "./data";
import type { Trophy } from "./trophies";
import { openAllDiagnosis } from "./diagnose";
import { firstNew } from "./focus";
import { addProgram } from "./game";
import { GameList } from "./gamelist";
import { graphicsOn, words as graphicsWords } from "./graphics";
import { Spotlight } from "./highlight";
import { NewVersion } from "./home";
import { ACCENT, Badge, Empty, Head, Press, Art, SUB, Tabs, Text, useHead, usePageActs } from "./kit";
import { ORDERS, belongs, choose, groupsOf, isPinned, part } from "./library";
import type { Group, Order } from "./library";
import { Behind, Box, DIM, FINE, Icon, Item, Line, PadRow, Pill, Row, T, Tag, WARN } from "./panel";
import { daysAgo, gameMenu, hoursOf, isNow, openSave, platformOf, playingNow, saveWords, start, starts } from "./parts";
import type { Go } from "./parts";
import { FindCard } from "./places";
import { EntryRow, long } from "./play";
import { openRuntimes } from "./runtimes";
import { ScanCard } from "./scan";
import { useRecording } from "./recordpage";
import { NEEDS_USER, ago } from "./shared";
import { cupsOf, reads } from "./support";
import type { Updating } from "./update";
import { trackFor } from "./track";
import { offers } from "./viet";

/** Home, the library and the tools in the look of 1.4.2: the game first, its
 * picture, and what is known of it. The earlier ones are in home.tsx and
 * collection.tsx, for who goes back to them. */

const next = <LuChevronRight size={14} color="#a7b0bf" style={{ flex: "none" }} />;
/** How a game's save is, in two or three words. */
export function saveShort(game: Whole): { text: string; color: string } {
  const now = playingNow(game);
  if (now) {
    if (now.step === "searching") return { text: "Đang nhận diện", color: "#8fc7ff" };
    if (now.step === "written" || now.step === "ready" || now.step === "found") return now.modifiedMs ? { text: `Lưu ${ago(now.modifiedMs)}`, color: FINE } : { text: "Đã nhận diện", color: FINE };
    if (now.step === "fresh") return { text: "Có bản trên Drive", color: WARN };
  }
  const status = game.save?.status;
  if (!status) return game.missing?.suggested.length ? { text: "Cần xem save", color: WARN } : { text: "Chưa có save", color: DIM };
  if (status === "local-missing") return {text: game.save?.versions.length?"Thiếu trên máy · Có lịch sử":"Thiếu trên máy",color:WARN};
  if (status === "synced" && (state.outcome.offline||state.outcome.error)) return {text:"Chưa xác minh",color:WARN};
  if (status === "synced") return { text: "Đã sao lưu", color: FINE };
  if (status === "conflict") return { text: "Save xung đột", color: "#ff8a8a" };
  if (NEEDS_USER.includes(status)) return { text: "Cần xem save", color: WARN };
  if (status === "local-newer") return { text: "Chờ sao lưu", color: "#8fc7ff" };
  if (status === "cloud-newer") return { text: "Có bản mới hơn", color: "#8fc7ff" };
  return { text: saveWords(game).text, color: DIM };
}
export const profileOf = (game: Whole) => {
  const app = game.shortcut || game.steams?.appid;
  return app ? state.graphics[String(app)] : undefined;
};
const cups = (game: Whole) => (game.trophies ? cupsOf(game, trackFor(game), state.filed[String(game.shortcut ?? "")]) : "");
const lastOf = (game: Whole) => Math.max(game.play?.lastMs ?? 0, game.steams?.lastMs ?? 0);

/** The words under a game's name, never empty, so that nothing below moves. */
export function Facts({ game }: { game: Whole }) {
  const last = lastOf(game);
  return (
    <T size={11.5} color="#e4e7ef">
      {[platformOf(game), hoursOf(game), last ? daysAgo(last).toLowerCase() : ""].filter(Boolean).join(" · ")}
    </T>
  );
}
export function Cups({ game }: { game: Whole }) {
  const own = game.trophies;
  const done = part(game);
  return (
    <Row gap={8} style={{ height: "16px" }}>
      <Icon size={15} color="#f0c25a">
        <LuTrophy />
      </Icon>
      <T size={11.5} bold color={own ? undefined : DIM} style={{ flex: "none" }}>
        {own ? (cups(game).startsWith("—") ? "Chưa xác minh tiến độ" : cups(game)) : "Chưa có danh sách cúp"}
      </T>
      {done !== undefined && !cups(game).startsWith("—") && (
        <>
          <Line part={done} high={5} style={{ width: "104px", flex: "none" }} />
          <T size={11.5} bold>
            {Math.floor(done * 100)}%
          </T>
        </>
      )}
    </Row>
  );
}
export function Tags({ game }: { game: Whole }) {
  const save = saveShort(game);
  const profile = profileOf(game);
  return (
    <Row gap={6} style={{ minHeight: "21px", flexWrap: "wrap" }}>
      <Tag icon={save.color === DIM ? <LuCloudOff /> : <LuCloud />} color={save.color}>
        {save.text}
      </Tag>
      {profile && (
        <Tag icon={<LuMonitorUp />} color={ACCENT}>
          {graphicsWords(profile)}
        </Tag>
      )}
      {isPinned(state.settings, game) && (
        <Tag icon={<LuStar />} color={WARN}>
          Yêu thích
        </Tag>
      )}
    </Row>
  );
}

/** Draws again now and then, for a clock that goes on. */
function useTick(ms: number) {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    const timer = setInterval(again, ms);
    return () => clearInterval(timer);
  }, [ms]);
}

/** While a game runs: all there is to know of it, without leaving it. */
function Playing({ game, go }: { game: Whole; go: Go }) {
  useTick(20_000);
  const entry = state.timeline.entries?.find((one) => one.kind === "played" && one.end === "running");
  const since = entry ? Math.max(entry.playedMs, Date.now() - entry.startedMs) : 0;
  const own = game.trophies;
  const reached = own ? lately(own.trophies).slice(0, 1)[0] : undefined;
  const fresh = own && entry ? own.trophies.filter((one) => one.unlock && one.unlock.atMs >= entry.startedMs).length : 0;
  const save = saveShort(game);
  const now = playingNow(game);
  const today = Math.max(game.play?.todayMs ?? 0, since);
  const tile = (icon: ReactNode, color: string, value: string, name: string, open: () => void) => (
    <Press open={open} className="gh-press gh-line1" name={name} style={{ height: "44px", flex: "1 1 0", minWidth: 0, gap: "8px" }}>
      <Icon color={color}>{icon}</Icon>
      <div style={{ minWidth: 0 }}>
        <T size={12} bold>
          {value}
        </T>
        <T size={10.5} color={DIM}>
          {name}
        </T>
      </div>
    </Press>
  );
  const open = (name: "game-trophies" | "graphics-game" | "game" | "game-timeline") => () => go({ name, key: game.key });
  return (
    <>
      <Behind title={game.title} steam={game.steam} high={176} />
      <div style={{ paddingTop: "6px" }}>
        <Row gap={6}>
          <span style={{ width: "8px", height: "8px", borderRadius: "4px", background: FINE, flex: "none" }} />
          <T size={11.5} bold color={FINE}>
            Đang chơi{since >= 60_000 ? ` ${long(since)}` : ""}
          </T>
        </Row>
        <T size={20} bold={700}>
          {game.title}
        </T>
      </div>
      <Cups game={game} />
      <PadRow>
        <Pill main wide icon={<LuPlay fill="currentColor" />} open={() => start(game)}>
          Trở lại game
        </Pill>
        <Pill open={open("game")}>Chi tiết</Pill>
      </PadRow>
      <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: "7px" }}>
        {tile(<LuCloud />, save.color, now?.modifiedMs ? ago(now.modifiedMs) : save.text, now?.modifiedMs ? "Lần lưu cuối" : "Save", () => openSave(game))}
        {tile(<LuTrophy />, "#f0c25a", fresh ? `+${fresh} cúp` : own ? `${cups(game)} cúp` : "Chưa có", fresh ? "Trong lần chơi này" : (trackFor(game)?.short ?? "Thành tựu"), open("game-trophies"))}
        {tile(<LuHistory />, ACCENT, game.play ? `${game.play.sessions} lần` : "Lần đầu", "Lịch sử chơi", open("game-timeline"))}
        {tile(<LuClock />, "#8fc7ff", today >= 60_000 ? long(today) : "Vừa mở", "Hôm nay", open("game-timeline"))}
      </Focusable>
      <Item
        open={open("game-trophies")}
        high={42}
        left={reached?.icon ? <img src={reached.icon} style={{ width: "28px", height: "28px", borderRadius: "6px", flex: "none" }} /> : <Icon color="#f0c25a"><LuTrophy /></Icon>}
        title={reached ? reached.title : "Chưa mở cúp nào"}
        text={reached ? `Cúp gần nhất · ${ago(reached.unlock!.atMs)}` : "Cúp mới sẽ hiện ở đây"}
        right={next}
      />
    </>
  );
}

/** Below it, in place of what Home has for all games: this one's own
 * achievements, and the times it was played. */
function PlayingMore({ game, go }: { game: Whole; go: Go }) {
  const own = game.trophies;
  const list = (own?.trophies ?? []).filter((one) => !one.own && !one.hub);
  const reached = lately(list).slice(0, 3);
  const far = (one: Trophy) => ((one.need ?? 0) > 1 ? (one.have ?? 0) / one.need! : 0);
  const left = list.filter((one) => !one.unlock && !one.hidden).sort((a, b) => far(b) - far(a) || (b.percent ?? 0) - (a.percent ?? 0)).slice(0, 6);
  const about = { title: game.title, steam: game.steam ?? own?.steam ?? null };
  const times = entriesOf(game.title).filter((one) => one.kind === "played" && one.end !== "running").slice(0, 3);
  return (
    <>
      <Head right={own ? (cups(game).startsWith("—") ? "Chưa xác minh tiến độ" : cups(game)) : undefined}>Thành tựu của game này</Head>
      {reached.length > 0 && <><Text size={12} color={SUB}>Vừa đạt</Text><Some layout="list" list={reached} game={about} /></>}
      {left.length > 0 && <><Text size={12} color={SUB}>Dễ đạt tiếp theo</Text><Some layout="list" list={left} game={about} /></>}
      {!list.length && <Text size={12} color={SUB} wrap>Chưa có danh sách thành tựu cho game này.</Text>}
      <Pill open={() => go({ name: "game-trophies", key: game.key })}>{list.length ? `Xem đủ ${list.length} thành tựu` : "Mở trang thành tựu"}</Pill>
      {times.length > 0 && (
        <>
          <Head>Những lần chơi trước</Head>
          <div>{times.map((entry) => <EntryRow key={entry.id} entry={entry} done={loadPlay} />)}</div>
        </>
      )}
    </>
  );
}

/** Which of the last games Home shows large: the one the pad is on. */
let picked = "";
function Last({ go }: { go: Go }) {
  const row = useRef<HTMLDivElement>(null);
  const [, again] = useReducer((count: number) => count + 1, 0);
  const all = games().filter((game) => game.installed || game.play);
  // as many as Steam's first page shows, in its order
  const list = [...all.filter(starts), ...all.filter((game) => !starts(game))].slice(0, 20);
  const game = list.find((one) => one.key === picked) ?? list[0];
  const downloads = (state.downloads ?? []).filter((one) => one && !isOver(one));
  const coming = downloads.find((one) => one.step === "loading" || one.step === "unpacking") ?? downloads[0];
  const needs = waiting();
  const saved = (state.outcome.games ?? []).filter((one) => one.status === "synced").length;
  if (!game) {
    return (
      <>
        <T size={15} bold={700} style={{ marginTop: "8px" }}>
          Chưa có game nào
        </T>
        <Pill main icon={<LuCompass />} open={() => go({ name: "discover" })}>
          Tìm game đầu tiên
        </Pill>
        <Pill icon={<LuPlus />} open={() => void addProgram(() => void loadDownloads())}>
          Thêm game từ file EXE
        </Pill>
      </>
    );
  }
  const small = (icon: ReactNode, color: string, title: string, text: string, open: () => void) => (
    <Press open={open} className="gh-press gh-line1" style={{ flex: "1 1 0", minWidth: 0, height: "40px", minHeight: 0, gap: "8px" }}>
      <Icon color={color}>{icon}</Icon>
      <div style={{ minWidth: 0 }}>
        <T size={11.5} bold>
          {title}
        </T>
        <T size={10.5} color={DIM}>
          {text}
        </T>
      </div>
    </Press>
  );
  return (
    <>
      <Behind title={game.title} steam={game.steam} high={178} />
      <div className="gh-feature">
        <T size={19} lines={2} bold={700} style={{lineHeight:"22px",letterSpacing:"-.45px",width:"69%"}}>{game.title}</T>
        <Facts game={game} />
        <Tags game={game} />
      </div>
      <PadRow>
        {starts(game) && (
          <Pill main icon={<LuPlay fill="currentColor" />} open={() => start(game)}>
            {lastOf(game) || game.play?.totalMs ? "Chơi tiếp" : "Chơi"}
          </Pill>
        )}
        <Pill main={!starts(game)} open={() => go({ name: "game", key: game.key })}>
          Chi tiết
        </Pill>
        <Pill open={() => gameMenu(game, go)} style={{ flex: "none", width: "38px", padding: 0 }}>
          <Icon size={17}><LuMoreHorizontal /></Icon>
        </Pill>
      </PadRow>
      <Row gap={6}>
        <Icon size={14} color={DIM}>
          <LuClock />
        </Icon>
        <T size={12.5} bold style={{ flex: 1 }}>
          Gần đây
        </T>
      </Row>
      <Focusable ref={row} flow-children="horizontal" style={{ position: "relative", display: "flex", gap: "6.5px", overflowX: "auto", scrollbarWidth: "none", scrollPadding: "0 52px", padding: "4px 12px", margin: "-4px -12px", flex: "none" }}>
        {list.map((one) => (
          <Press
            key={one.key}
            open={() => go({ name: "game", key: one.key })}
            more={[() => gameMenu(one, go), "Tùy chọn"]}
            reached={() => {
              // in the middle, so that the one after it is always seen
              const at = row.current?.querySelector<HTMLElement>(`[data-k="${CSS.escape(one.key)}"]`)?.parentElement;
              if (at && row.current) row.current.scrollTo({ left: at.offsetLeft - (row.current.clientWidth - at.offsetWidth) / 2 });
              if (picked === one.key) return;
              picked = one.key;
              again();
            }}
            preferred={one === game}
            name={one.title}
            className="gh-press gh-cover"
            style={{ width: "66px", height: "88px", flex: "none", ...(one === game ? { boxShadow: "0 0 0 2px var(--gh-accent)" } : {}) }}
          >
            <span data-k={one.key} style={{ display: "none" }} />
            <Art title={one.title} steam={one.steam} shape="tall" style={{ width: "100%", height: "100%", fontSize: "13px" }} />
          </Press>
        ))}
        <Press open={() => { Object.assign(view, { tab: "here", asked: "", search: false, group: "all", order: "usual", at: "" }); go({ name: "library" }); }} name="Tất cả game" className="gh-press gh-cover" style={{ width: "66px", height: "88px", flex: "none", display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: "6px", background: "var(--gh-soft)" }}>
          <Icon size={20} color="var(--gh-accent)"><LuChevronRight /></Icon>
          <T size={11} bold style={{ textAlign: "center", flex: "none", width: "100%" }}>Tất cả</T>
        </Press>
      </Focusable>
      <PadRow gap={7} style={{ padding: 0, margin: 0 }}>
        {coming
          ? small(<LuDownload />, ACCENT, `${coming.title}`, coming.step === "unpacking" ? "Đang giải nén" : `${coming.step === "loading" ? "Đang tải" : "Chờ tải"} ${Math.floor((coming.part ?? 0) * 100)}%`, () => go({ name: "downloads" }))
          : small(<LuDownload />, DIM, "Tải xuống", "Không có gì đang tải", () => go({ name: "downloads" }))}
        {needs
          ? small(<LuCloud />, WARN, `${needs} save cần xem`, "Bấm để chọn", () => go({ name: "saves" }))
          : small(<LuCloud />, FINE, "Save", !state.about?.connected ? "Chưa nối Drive" : state.outcome.lastSyncMs ? `${saved} game, ${ago(state.outcome.lastSyncMs)}` : "Chưa đồng bộ", () => go({ name: "saves" }))}
      </PadRow>
    </>
  );
}

export function HomeNow({ go, updates }: { go: Go; updates: Updating }) {
  const days = state.timeline.summary?.calendar ?? [];
  const now = games().find(isNow);
  const unread = state.notices.filter((one) => !one.read).length;
  useHead([
    { icon: <LuSearch />, name: "Tìm trong thư viện", open: () => { view.search = true; go({ name: "library" }); } },
    { icon: <LuBell />, name: "Thông báo", badge: unread, open: () => go({ name: "notices" }) },
  ]);
  return (
    <>
      {now ? <Playing game={now} go={go} /> : state.playing ? (
        <Box style={{ gap: "8px" }}>
          <T size={11.5} bold color={FINE}>Đang chơi</T>
          <T size={18} bold={700}>{state.playing.title || "Chưa rõ tên"}</T>
          <T size={12} color={DIM} lines={3}>Đang nhận diện game. Nếu chờ lâu, bấm Chọn game rồi mở đúng game bạn đang chơi.</T>
          <Pill main open={() => go({ name: "library" })}>Chọn game</Pill>
        </Box>
      ) : <Last go={go} />}
      {/* below what is seen at first: it may be there or not */}
      <div className="gh-z">
        <NewVersion {...updates} />
        <FindCard done={loadSaves} />
        {!now && state.playing ? null : now ? (
          <PlayingMore key={now.key} game={now} go={go} />
        ) : (
          <>
            {days.length > 0 && <HoursChart only="week" calendar={days} months={[]} />}
            <Spotlight />
          </>
        )}
      </div>
    </>
  );
}

// ---- the library

const AT_ONCE = 24;
type Shown = "all" | "here" | "liked";
/** Kept while other pages show: coming back finds it as it was left. */
const view = { asked: "", search: false, tab: "here" as Shown, group: "all" as Group, order: "usual" as Order, shown: AT_ONCE, at: "" };
const clock = (ms?: number) => (ms ? new Date(ms).toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" }) : "chưa đọc");

/** The same words where there are only 44 dots for them. */
const NARROW: Record<string, string> = { "Đã sao lưu": "Đã lưu", "Cần xem save": "Cần xem", "Chưa có save": "Chưa", "Save xung đột": "Bị lệch", "Chờ sao lưu": "Chờ lưu", "Có bản mới hơn": "Bản mới", "Có bản trên Drive": "Bản mới", "Đang nhận diện": "Đang tìm", "Đã nhận diện": "Đã thấy" };

/** What stands beside the covers: the game the pad is on, its signs only. Its
 * name is in the line above them. */
function Side({ game, go }: { game?: Whole; go: Go }) {
  if (!game) return null;
  const save = saveShort(game);
  const download = game.download && !game.shortcut ? game.download : undefined;
  const fact = (icon: ReactNode, text: string, color?: string) => (
    <div style={{ height: "33px", display: "flex", flexDirection: "column", alignItems: "center", gap: "2px", flex: "none" }}>
      <Icon size={15} color={color ?? DIM}>{icon}</Icon>
      <T size={10} bold color={color} style={{ width: "100%", textAlign: "center" }}>{text}</T>
    </div>
  );
  return (
    <Box style={{ position: "sticky", top: "56px", width: "54px", flex: "none", minWidth: 0, height: "206px", alignSelf: "flex-start", padding: "7px 2px", gap: "6px", alignItems: "stretch" }}>
      {download
        ? fact(<LuDownload />, isOver(download) ? "Chờ cài" : `${Math.floor((download.part ?? 0) * 100)}%`, ACCENT)
        : fact(<LuClock />, isNow(game) ? "Đang mở" : hoursOf(game) === "Chưa chơi" ? "Mới" : hoursOf(game), isNow(game) ? FINE : undefined)}
      {fact(<LuTrophy />, game.trophies ? cups(game) : "Chưa", game.trophies ? "#f0c25a" : undefined)}
      {fact(<LuCloud />, NARROW[save.text] ?? (save.text.startsWith("Lưu ") ? "Vừa lưu" : save.text), save.color === DIM ? undefined : save.color)}
      <div style={{ flex: 1 }} />
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "6px", padding: "0 4px" }}>
        {starts(game) && (
          <Press open={() => start(game)} name="Chơi" className="gh-press gh-pill gh-main" style={{ height: "31px", minHeight: 0, padding: 0, display: "flex", alignItems: "center", justifyContent: "center" }}>
            <Icon size={16}><LuPlay fill="currentColor" /></Icon>
          </Press>
        )}
        <Press open={() => go({ name: "game", key: game.key })} name="Chi tiết" className="gh-press gh-pill" style={{ height: "27px", minHeight: 0, padding: 0, display: "flex", alignItems: "center", justifyContent: "center" }}>
          <Icon size={16}><LuInfo /></Icon>
        </Press>
      </Focusable>
    </Box>
  );
}

export function LibraryNow({ go }: { go: Go }) {
  const [, again] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLDivElement>(null);
  const set = (now: Partial<typeof view>) => {
    Object.assign(view, { shown: AT_ONCE }, now);
    again((count) => count + 1);
  };
  const type = () => {
    const input = field.current?.querySelector("input");
    input?.focus();
    input?.click();
  };
  useEffect(() => {
    loadSupport();
    if (view.search && !view.asked) requestAnimationFrame(type);
  }, []);
  const look = (game: Whole) => (!!game.save && (NEEDS_USER.includes(game.save.status)||!!game.save.parted?.length)) || (!!game.missing && !game.save);
  const all = games();
  const knows = { look, unread: (game: Whole) => reads(game, state.support) === "no", nowMs: Date.now() };
  const inTab = (game: Whole, tab: Shown) => tab === "all" || (tab === "here" ? game.installed : isPinned(state.settings, game));
  const wanted = choose(all, view.asked, view.group, view.order, state.settings, knows).filter((game) => !!view.asked || inTab(game, view.tab));
  const count = (tab: Shown) => all.filter((game) => inTab(game, tab)).length;
  const groups = groupsOf(state.settings).filter(([name]) => !["here", "gone"].includes(name) && (name === "all" || name === view.group || all.some((game) => belongs(name, game, state.settings, knows))));
  const hidden = state.settings.hidden ?? [];
  const add = () => void addProgram(() => void loadDownloads());
  const filter = () =>
    showContextMenu(
      <Menu label="Lọc và sắp xếp">
        <MenuItem onSelected={() => void freshen(0)}>Làm mới ngay (đọc lúc {clock(readAt.saves)})</MenuItem>
        {all.some(look)&&<MenuItem onSelected={()=>set({tab:"all",group:"look",asked:"",at:""})}>Xem {all.filter(look).length} game cần kiểm tra save</MenuItem>}
        <MenuItem onSelected={add}>Thêm game từ file EXE</MenuItem>
        {ORDERS.map(([name, label]) => (
          <MenuItem key={name} onSelected={() => set({ order: name })}>
            {name === view.order ? "✓ " : ""}Xếp: {label}
          </MenuItem>
        ))}
        {groups.map(([name, label]) => (
          <MenuItem key={name} onSelected={() => set({ group: name })}>
            {name === view.group ? "✓ " : ""}Lọc: {label}
          </MenuItem>
        ))}
        {hidden.length > 0 && <MenuItem onSelected={() => change({ ...state.settings, hidden: [] })}>Hiện lại {hidden.length} game đã ẩn</MenuItem>}
      </Menu>,
    );
  const search = () => {
    if (view.search && view.asked) return type();
    set({ search: !view.search });
    if (view.search) requestAnimationFrame(type);
  };
  usePageActs({ x: [filter, "Bộ lọc"], y: [search, "Tìm kiếm"] });
  useHead([
    { icon: <LuSearch />, name: "Tìm", open: search },
    { icon: <LuFilter />, name: "Lọc và sắp xếp", open: filter },
  ]);
  const list = wanted.slice(0, view.shown);
  const side = wanted.find((one) => one.key === view.at) ?? wanted[0];
  const further = () => {
    const before = list.map((one) => one.key);
    set({ shown: view.shown + AT_ONCE });
    // the pad goes on with the next game, not with what stands below
    requestAnimationFrame(() => {
      const first = firstNew(before, wanted.slice(0, view.shown).map((one) => one.key));
      const at = first === undefined ? -1 : wanted.findIndex((one) => one.key === first);
      const press = box.current?.querySelectorAll<HTMLElement>(".gh-cover")[at];
      press?.focus({ preventScroll: true });
      press?.scrollIntoView({ block: "nearest" });
    });
  };
  const told = [view.group !== "all" && groups.find(([name]) => name === view.group)?.[1], view.order !== "usual" && ORDERS.find(([name]) => name === view.order)?.[1]].filter(Boolean).join(" · ");
  return (
    <>
      <div className="gh-stick">
        {view.search ? (
          <div className="gh-search" ref={field}>
            <TextField {...({ placeholder: "Tìm trong thư viện…" } as object)} value={view.asked} bShowClearAction onChange={(event) => set({ asked: event.target.value })} />
          </div>
        ) : (
          <Tabs
            value={view.tab}
            change={(tab) => set({ tab, at: "" })}
            options={[
              ["here", `Đã cài ${count("here")}`],
              ["all", `Tất cả ${count("all")}`],
              ["liked", `Yêu thích ${count("liked")}`],
            ]}
          />
        )}
        {side && (
          <Row gap={6} style={{ height: "18px", marginTop: "3px" }}>
            <T size={12.5} bold={700} style={{ flex: 1 }}>{side.title}</T>
            {told && <T size={10.5} color={ACCENT} style={{ flex: "none", maxWidth: "110px" }}>{told}</T>}
          </Row>
        )}
      </div>
      {!wanted.length && (
        <Empty>{view.asked ? `Không tìm thấy “${view.asked}” trong thư viện.` : view.tab === "liked" ? "Chưa có game yêu thích. Mở một game và bấm ngôi sao." : all.length ? "Không có game nào trong nhóm này." : "Thư viện trống. Thêm game từ file EXE, hoặc tìm trong Khám phá."}</Empty>
      )}
      {wanted.length > 0 && (
        <Focusable flow-children="horizontal" style={{ display: "flex", gap: "7px", minHeight: "206px" }}>
          <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: "9px" }}>
            <Focusable ref={box} flow-children="grid" style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "6px" }}>
              {list.map((game, at) => (
                <Press
                  key={game.key}
                  open={() => go({ name: "game", key: game.key })}
                  more={[() => gameMenu(game, go), "Tùy chọn"]}
                  reached={() => {
                    if (view.at === game.key) return;
                    view.at = game.key;
                    again((n) => n + 1);
                  }}
                  name={game.title}
                  className={`gh-press gh-cover${at === 0 ? " gh-start" : ""}`}
                  style={{ aspectRatio: "2 / 3" }}
                >
                  <span data-k={game.key} style={{ display: "none" }} />
                  <Art title={game.title} steam={game.steam} shape="tall" style={{ width: "100%", height: "100%", fontSize: "13px", opacity: game.installed ? 1 : 0.55 }} />
                  {(look(game) || isNow(game)) && <span style={{ position: "absolute", top: "4px", right: "4px", width: "9px", height: "9px", borderRadius: "5px", background: isNow(game) ? FINE : WARN, boxShadow: "0 0 0 2px #0a0b12" }} />}
                </Press>
              ))}
            </Focusable>
            {wanted.length > view.shown && <Pill open={further}>Xem thêm {Math.min(AT_ONCE, wanted.length - view.shown)}</Pill>}
          </div>
          <Side game={side} go={go} />
        </Focusable>
      )}
      {!wanted.length && (
        <Pill main icon={<LuPlus />} open={add}>
          Thêm game từ file EXE
        </Pill>
      )}
    </>
  );
}

// ---- the tools

/** All that takes care of the device, in thin lines: eight are seen at once. */
export function ToolsNow({ go }: { go: Go }) {
  const recording = useRecording();
  const unread = state.notices.filter((one) => !one.read).length;
  useHead([
    { icon: <LuBell />, name: "Thông báo", badge: unread, open: () => go({ name: "notices" }) },
    { icon: <LuSettings />, name: "Cài đặt", open: () => go({ name: "settings" }) },
  ]);
  const busy = (state.downloads ?? []).filter((one) => one && !isOver(one)).length;
  const put = Object.keys(state.graphics).length;
  const tool = (icon: ReactNode, name: string, open: () => void, right?: ReactNode, color?: string) => (
    <Press key={name} open={open} className="gh-press gh-line1 gh-tool" style={{ minHeight: 0, height: "36px", gap: "11px", flex: "none" }}>
      <Icon color={color}>{icon}</Icon>
      <T size={12.5} bold style={{ flex: 1 }}>
        {name}
      </T>
      {right ?? <Icon size={14} color={DIM}><LuChevronRight /></Icon>}
    </Press>
  );
  const small = (text: string) => (
    <T size={11} color={DIM} style={{ flex: "none" }}>
      {text}
    </T>
  );
  const runtimes = () => showModal(<GameList title="Cài cho game nào?" list={games().filter((game) => game.shortcut || game.steams)} choose={openRuntimes} />);
  return (
    <>
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "2px" }}>
        <div className="gh-group">Trò chơi</div>
        {tool(<LuBarChart3 />, "Game Analyze", () => go({ name: "lab" }), undefined, FINE)}
        {tool(recording.on ? <LuSquare fill="currentColor" /> : <LuCircleDot />, recording.on ? "Đang ghi lỗi, bấm để dừng" : "Ghi lỗi và gửi", () => go({ name: "record" }), undefined, "#ff6b6b")}
        {tool(<LuBarChart3 />, "Hiệu năng theo game", pickPerformance, undefined, ACCENT)}
        {graphicsOn() && tool(<LuMonitorUp />, "Đồ họa và Frame Gen", () => go({ name: "graphics" }), put ? small(`${put} game`) : undefined, ACCENT)}
        {tool(<LuMonitor />, "Remote PC", () => go({ name: "remote" }), undefined, ACCENT)}
        <div className="gh-group">Tải và lưu trữ</div>
        {tool(<LuDownload />, "Tải xuống", () => go({ name: "downloads" }), busy ? <Badge color={ACCENT}>{busy}</Badge> : undefined)}
        {tool(<LuFolderOpen />, "Quản lý file", () => go({ name: "files" }))}
        {tool(<LuBrush />, "Dọn dung lượng", () => go({ name: "clean" }))}
        {tool(<LuLink />, "Nguồn tải", () => go({ name: "sources" }))}
        <div className="gh-group">Bảo trì</div>
        {tool(<LuHeartPulse />, "Kiểm tra app", () => go({ name: "health" }), undefined, FINE)}
        {tool(<LuStethoscope />, "Chẩn đoán tất cả game", openAllDiagnosis)}
        {tool(<LuBox />, "Visual C++ và DirectX", runtimes)}
        {tool(<LuLanguages />, "Việt hóa", () => go({ name: "viet" }), offers().length ? <Badge color={ACCENT}>{offers().length}</Badge> : undefined)}
        <div className="gh-group">Hoạt động và thành tựu</div>
        {tool(<LuBarChart3 />, "Thống kê", () => go({ name: "stats" }))}
        {tool(<LuHistory />, "Lịch sử", () => go({ name: "timeline" }))}
        {tool(<LuGem />, "Dấu ấn", () => go({ name: "marks" }))}
        {tool(<LuTrophy />, "Hỗ trợ thành tựu", () => go({ name: "reads" }))}
        {tool(<LuRefreshCw />, "Sao lưu thành tựu", () => go({ name: "trophy-tools" }))}
        <div className="gh-group">Hệ thống</div>
        {tool(<LuSettings />, "Cài đặt", () => go({ name: "settings" }))}
      </Focusable>
      <div className="gh-z">
        <ScanCard />
      </div>
    </>
  );
}
