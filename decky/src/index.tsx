import {Activity} from "./activity";
import { Lab } from "./lab";
import { HealthPage, startHealth } from "./healthpage";
import { startCups } from "./autocups";
import { Focusable, Spinner } from "@decky/ui";
import type { GamepadEvent } from "@decky/ui";
import { addEventListener, definePlugin, removeEventListener, routerHook } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { FaArrowLeft, FaCloudUploadAlt } from "react-icons/fa";

import { find, freshen, games, notify, onTrophies, setNotices, setPopup, startData, state, storeOf, waiting, worth, useData, useWatch } from "./data";
import { Guard, HeadActs, Text, grow, layout, leave, line, onPad, once, pad, rowsOf, stand, standing, useActs } from "./kit";
import type { Finished, FocusSnapshot } from "./contracts";
import { find as findRow, keyOf, take } from "./focus";
import { BottomBar, TitleHead, useKeep, useRoom, useStill, useTitle } from "./frame";
import { ConflictPage } from "./conflict";
import { begin, beside, goBack, goTo, instead, pageOf, turnTo } from "./trails";
import type { Ways } from "./trails";
import { GraphicsGame, GraphicsPage, Packages, proveAfter, startGraphics } from "./graphics";
import { HomeNow, LibraryNow, ToolsNow } from "./modern";
import { Clean } from "./clean";
import {
  Notices,
  Reads,
  Saves,
  TITLES,
  TimelinePage,
  TrophyTools,
} from "./pages";
import { Library } from "./collection";
import { Discover } from "./discover";
import { Home } from "./home";
import { GamePage } from "./title";
import { Tools } from "./tools";
import { installs, startRuntimes } from "./runtimes";
import { SettingsPage } from "./settings";
import { Stats } from "./stats";
import { isNow } from "./parts";
import type { Page } from "./parts";
import type { Popup, Whole } from "./data";
import { cupOf } from "./cups";
import { patchGamePage } from "./badge";
import { startScans } from "./scan";
import { startWelcome } from "./welcome";
import { startArrivals } from "./arrivals";
import { saidHere, startFarewell } from "./farewell";
import { PopupHost, setPanel, steamToast, stopPopups, toast } from "./popup";
import { checkGames, checkParts, gameStep, openGame, saveStep, stopCheckup } from "./checkup";
import { check, setBusy, fault, follow, note, onPage, recording, startRecorder, startRecording, stopRecording } from "./recorder";
import { RecordPage, looks, useRecording } from "./recordpage";
import { describePlaying, describeTrace, setSpeaker } from "./shared";
import type { Finding, Playing, Synced, Trace } from "./shared";
import { startSteamTime } from "./steamtime";
import { startLive } from "./live";
import { startPc } from "./pc";
import { startRemote } from "./remote";
import { RemotePage } from "./remotepage";
import { startSteamTrophies } from "./steamtrophies";
import { GameTrophiesPage } from "./achieve";
import { Trophies } from "./cabinet";
import { Honours, lookForHonours } from "./honours";
import { TIER_NAMES } from "./marks";
import { startInstalls } from "./install";
import { Folders } from "./folders";
import { Downloads, GameOptions, Sources } from "./store";
import { Behind } from "./theme";
import { seekAfter } from "./track";
import { useUpdate } from "./update";
import { Viet, startViet } from "./viet";

/** Drawn for 1.4.2 in the very sizes they have; the others are a little
 * smaller than they were. */
const DRAWN: Page["name"][] = ["home", "library", "game", "tools", "downloads", "graphics-game", "conflict", "trophies", "record", "health", "remote"];

const HOME: Page = { name: "home" };
/** Where the user was: closing the menu to look at something doesn't lose it. */
let trail: Page[] = [HOME];
let ways: Ways = begin();

/** Where the pad stood on each page that another one was opened from. */
const places = new WeakMap<Page, FocusSnapshot>();
let returning = false;
/** The game that runs while the user wants to see all games' cups. */
let allCups = "";
/** Draws the panel again, while it is open. */
let redraw: (() => void) | undefined;
/** A game was started: the panel opens on it, not on what was looked at. */
function toHome(): void {
  trail = [HOME];
  ways = begin();
  redraw?.();
}

function Content() {
  const [, setCount] = useState(0);
  const updates = useUpdate();
  const outer = useRef<HTMLDivElement>(null);
  const top = useRef<HTMLDivElement>(null);
  const mid = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const unread = useRef(new Set<number>());
  useData();
  useWatch();
  const filming = useRecording();
  const own = useActs();
  useEffect(() => {
    // said here while the panel is open: Steam's own popups lie behind it
    setPanel(outer.current);
    // the panel was opened over a game, or the device was woken
    const page = outer.current?.ownerDocument;
    const seen = () => void (!page?.hidden && freshen());
    page?.addEventListener("visibilitychange", seen);
    return () => {
      setPanel(null);
      page?.removeEventListener("visibilitychange", seen);
    };
  }, []);
  const classic = state.settings.classic === true;
  layout.new = !classic;
  const room = useRoom(outer);
  useStill(outer, !classic && room > 0);
  useKeep(mid, !classic && room > 0);
  const draw = () => setCount((count) => count + 1);
  useEffect(() => {
    redraw = draw;
    return () => void (redraw = undefined);
  }, []);
  const page = classic ? trail[trail.length - 1] : pageOf(ways);
  const remember = () => {
    const rows = rowsOf(content);
    const on = standing(content);
    if (on >= 0) places.set(page, take(JSON.stringify(page), rows, on, mid.current?.scrollTop ?? 0));
  };
  const go = (next: Page) => {
    if (next.name === "notices") {
      unread.current = new Set(state.notices.filter((one) => !one.read).map((one) => one.id));
      if (unread.current.size) setNotices(state.notices.map((one) => ({ ...one, read: true })));
    }
    remember();
    if (classic) trail = [...trail, next];
    else ways = goTo(ways, next);
    draw();
  };
  const swap = (next: Page) => {
    if (classic) trail = [...trail.slice(0, -1), next];
    else ways = instead(ways, next);
    draw();
  };
  const turn = (next: Ways) => {
    remember();
    returning = next.now !== ways.now;
    ways = next;
    draw();
  };
  const back = () => {
    returning = true;
    if (classic) trail = trail.length > 1 ? trail.slice(0, -1) : [HOME];
    else ways = goBack(ways) ?? ways;
    draw();
  };
  leave.back = page.name === "home" ? undefined : back;
  // B goes up a folder first, where there is one
  const step = () => void (pad.back?.() || back());
  const inside = classic ? page.name !== "home" : goBack(ways) !== undefined;
  const at = (classic ? trail.length + "" : ways.now + ways.trails[ways.now].length) + JSON.stringify(page);
  useEffect(() => {
    // LB and RB: the page's own tabs, else the five places
    if (classic) return undefined;
    const beyond = (by: 1 | -1) => turn(beside(ways, by));
    pad.places = beyond;
    return () => {
      if (pad.places === beyond) pad.places = undefined;
    };
  });
  useEffect(() => {
    // back on the page before: where the pad stood when it left
    const was = returning ? places.get(page) : undefined;
    returning = false;
    if (!was) {
      if (classic) top.current?.scrollIntoView({ block: "end" });
      if (mid.current) mid.current.scrollTop = 0;
      // a new page starts with its first button; the first page keeps Steam's
      if (page.name === "home") return undefined;
      let soon = 0;
      let tries = 0;
      const begin = () => {
        const rows = rowsOf(content);
        // some pages have to be read first
        if (!rows.length && tries++ < 900) {
          soon = requestAnimationFrame(begin);
          return;
        }
        // on what the page is for, when it says so; else on its first button
        stand(content, Math.max(0, rows.findIndex((row) => row.classList.contains("gh-start"))), true);
      };
      soon = requestAnimationFrame(begin);
      return () => cancelAnimationFrame(soon);
    }
    // what it shows may come a moment later: looked for again for a while
    let frame = 0;
    let turns = 0;
    const again = () => {
      const rows = rowsOf(content);
      const to = findRow(rows.map(keyOf), was);
      const same = to >= 0 && keyOf(rows[to]) === was.itemKey;
      if (!same && turns++ < 20) {
        frame = requestAnimationFrame(again);
        return;
      }
      if (mid.current && !classic) mid.current.scrollTop = was.scrollTop;
      frame = requestAnimationFrame(() => stand(content, Math.max(0, to), !classic && room > 0));
    };
    frame = requestAnimationFrame(again);
    return () => cancelAnimationFrame(frame);
  }, [at]);

  useEffect(() => onPage("key" in page ? `${page.name}: ${find(page.key)?.title ?? page.key}` : page.name), [at]);
  useEffect(() => {
    if (classic || !room) return undefined;
    return follow(() => {
      const frame = outer.current?.querySelector<HTMLElement>(".gh-frame");
      return frame && mid.current ? { frame, mid: mid.current } : undefined;
    });
  }, [classic, room > 0]);
  /** Goes through every page by itself, stands on each of its buttons, and
   * writes down where all of it is. Nothing is pressed. */
  const tour = async (game?: Whole) => {
    const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
    const here = ways;
    const there = () => !!outer.current?.isConnected && recording.on;
    startRecording();
    const some = game ?? games().find(isNow) ?? games().find((one) => !!(one.shortcut || one.steams) && one.installed);
    const stops: Page[] = [
      ...(["home", "library", "discover", "saves", "trophies", "tools", "downloads", "files", "clean", "viet", "stats", "timeline", "marks", "sources", "settings", "graphics", "health", "packages", "remote"] as const).map((name) => ({ name })),
      ...(some ? [{ name: "game" as const, key: some.key }, { name: "game-trophies" as const, key: some.key }, { name: "graphics-game" as const, key: some.key }] : []),
    ];
    const extra = recording.extra = {} as Record<string, unknown>;
    let opened = 0;
    for (const [n, one] of stops.entries()) {
      if (!there()) return;
      setBusy(`Đang test ${n + 1}/${stops.length}`);
      ways = goTo({ ...begin(), now: "tools" }, one);
      draw();
      await wait(1100);
      const count = Math.min(24, rowsOf(content).length);
      if (count) opened++;
      else fault("empty-page", "Trang không có nút nào", { page: one.name });
      for (const step of [...Array(count).keys(), ...[...Array(count).keys()].reverse()]) {
        if (!there()) return;
        rowsOf(content)[step]?.focus({ preventScroll: true });
        await wait(45);
      }
      await wait(750);
      if (there() && mid.current && count && mid.current.scrollTop > 1) fault("not-at-top", "Về nút đầu mà trang chưa lên sát đầu", { scrollTop: mid.current.scrollTop });
    }
    check("Mở từng trang", opened === stops.length, `${opened}/${stops.length} trang`);
    // RB six times goes once around, and LB back
    const seen: string[] = [];
    for (const by of [1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1] as const) {
      if (!there()) return;
      pad.places?.(by);
      seen.push(ways.now);
      await wait(420);
    }
    check("RB và LB", new Set(seen.slice(0, 6)).size === 6 && seen[5] === seen[11], seen.slice(0, 6).join(", "));
    const wrong = recording.faults.filter((one) => ["moved", "foot-gone"].includes(one.code)).reduce((sum, one) => sum + one.times, 0);
    check("Khung đứng yên", !wrong, wrong ? `Bị lệch ${wrong} lần` : "Không xê dịch");
    const hidden = recording.faults.filter((one) => ["focus-cut", "focus-covered", "not-at-top", "title-cut"].includes(one.code)).reduce((sum, one) => sum + one.times, 0);
    check("Nút và chữ không bị che", !hidden, hidden ? `Bị che ${hidden} lần` : "Hiện đủ");
    const signs = recording.faults.filter((one) => ["icon-gone", "picture-gone"].includes(one.code)).length;
    check("Ảnh và icon", !signs, signs ? `${signs} chỗ không hiện` : "Hiện đủ");
    setBusy("Đang test đồ họa, save, Drive");
    await checkParts(some);
    if (!there()) return;
    extra.games = await checkGames((text) => setBusy(text), () => !there());
    if (!there()) return;
    // one popup over the menu, and one the way it comes over a game
    toast({ kind: "done", title: "Game Hub", text: "Thử thông báo trong bảng" });
    steamToast({ kind: "done", title: "Game Hub", text: "Thử thông báo trong game" });
    await wait(2500);
    const popups = recording.faults.filter((one) => one.code.startsWith("popup")).length;
    check("Thông báo", !popups, popups ? "Bị lỗi, xem danh sách" : "Hiện đúng");
    setBusy();
    ways = here;
    draw();
    if (game) openGame(game);
    else await stopRecording(looks());
  };
  useEffect(() => {
    // what the pad stood on went away, as when a page has read its game: Steam
    // takes the next thing it finds, which is the bar at the foot. The page
    // gets it back.
    const own = outer.current;
    const doc = own?.ownerDocument;
    if (classic || !own || !doc) return undefined;
    let last: Element | null = null;
    const seen = (event: Event) => {
      const at = event.target as Element | null;
      if (!at || !own.contains(at)) return;
      if (content.current?.contains(at)) last = at;
      else if (last && !last.isConnected && at.closest(".gh-foot")) {
        last = null;
        requestAnimationFrame(() => stand(content, Math.max(0, rowsOf(content).findIndex((row) => row.classList.contains("gh-start"))), true));
      } else last = null;
    };
    doc.addEventListener("focusin", seen, true);
    return () => doc.removeEventListener("focusin", seen, true);
  }, [at]);

  useEffect(() => {
    // what it shows is read again in the background when it is old
    if (["home", "library", "game", "saves"].includes(page.name)) void freshen();
  }, [at]);

  const game = "key" in page ? find(page.key) : undefined;
  // while a game runs the cups are that game's, until all are asked for
  const now = classic ? undefined : games().find(isNow);
  if (allCups && now?.key !== allCups) allCups = "";
  const here = page.name === "trophies" && !allCups ? now : undefined;
  const body = () => {
    if (!state.ready) return <><Spinner style={{ height: "3em" }} /><Text wrap>Đang tải thư viện</Text></>;
    if ("key" in page) {
      if (!game) return <Text wrap>Game này không còn trong thư viện.</Text>;
      if (page.name === "game") return <GamePage game={game} go={go} back={back} />;
      if (page.name === "game-download") return <GameOptions key={game.key} game={storeOf(game)} started={() => swap({ name: "downloads" })} />;
      if (page.name === "game-trophies") return <GameTrophiesPage key={game.key} game={game} />;
      if (page.name === "conflict") return <ConflictPage key={game.key} game={game} back={back} />;
      if (page.name === "graphics-game") return <GraphicsGame key={game.key} game={game} go={go} />;
      return <TimelinePage of={game.title} />;
    }
    switch (page.name) {
      case "library":
        return classic ? <Library go={go} /> : <LibraryNow go={go} />;
      case "saves":
        return <Saves go={go} />;
      case "viet":
        return <Viet />;
      case "files":
        return <Folders />;
      case "discover":
        return <Discover go={go} />;
      case "downloads":
        return <Downloads files={() => go({ name: "files" })} look={() => go({ name: "discover" })} />;
      case "sources":
        return <Sources />;
      case "tools":
        return classic ? <Tools go={go} /> : <ToolsNow go={go} />;
      case "timeline":
        return <TimelinePage />;
      case "trophies":
        return here ? <GameTrophiesPage key={here.key} game={here} all={() => { allCups = here.key; draw(); }} /> : <Trophies go={go} />;
      case "marks":
        return <Honours />;
      case "trophy-tools":
        return <TrophyTools go={go} />;
      case "reads":
        return <Reads go={go} />;
      case "lab": return <Lab go={go} />;
      case "stats":
        return <Stats go={go} />;
      case "clean":
        return <Clean />;
      case "graphics":
        return <GraphicsPage go={go} />;
      case "packages":
        return <Packages />;
      case "remote":
        return <RemotePage />;
      case "health":
        return <HealthPage go={go} />;
      case "record":
        return <RecordPage tour={(game) => void tour(game)} />;
      case "notices":
        return <Notices go={go} unread={unread.current} />;
      case "settings":
        return <SettingsPage updates={updates} />;
      default:
        return classic ? <Home go={go} updates={updates} /> : <HomeNow go={go} updates={updates} />;
    }
  };
  const acts = {
    onButtonDown: (event: GamepadEvent) => onPad(event, content),
    ...(own.x ? { onSecondaryButton: once(own.x[0]), onSecondaryActionDescription: own.x[1] } : {}),
    ...(own.y ? { onOptionsButton: once(own.y[0]), onOptionsActionDescription: own.y[1] } : {}),
    ...(inside ? { onCancelButton: once(step) } : {}),
  };
  const title = page.name === "home" ? "Game Hub" : page.name === "game" ? "Chi tiết" : page.name === "graphics-game" ? (game?.title ?? TITLES[page.name]) : TITLES[page.name as keyof typeof TITLES];
  const above = useTitle({ title, off: classic, pad: (event) => onPad(event, content), ...(inside ? { back: step } : {}) });
  const head = inside && (
    <>
      {/* for a finger; the pad has B, and Steam says so below */}
      <div onClick={step} style={{ display: "flex", alignItems: "center", flex: "none", width: "22px", height: "28px", color: "#c3c9d6", cursor: "pointer" }}>
        <FaArrowLeft size={14} />
      </div>
      <div style={grow}>
        <Text size={17} bold>
          {page.name === "game" ? "Chi tiết game" : page.name === "game-trophies" ? "Thành tựu" : TITLES[page.name as keyof typeof TITLES]}
        </Text>
      </div>
      <HeadActs />
    </>
  );
  if (classic) {
    return (
      <div ref={outer} style={{ position: "relative" }}>
        <Behind game={game} />
        <PopupHost />
        <Activity tab={page.name} go={go} update={updates.part}/>
        <div ref={top} />
        <Focusable key={at} ref={content} className="gh" {...acts}>
          {head && <div style={{ ...line, gap: "8px", minHeight: "36px" }}>{head}</div>}
          <Guard key={at} page={page.name} back>{body()}</Guard>
        </Focusable>
      </div>
    );
  }
  return (
    <div ref={outer} style={{ position: "relative" }}>
      <Behind game={game} />
      <PopupHost />
      <Focusable className={room ? "gh-frame" : "gh-frame gh-loose"} style={room ? { height: `${room}px` } : undefined} {...acts}>
        {/* only where Decky's own line doesn't show what the page is called */}
        {!above && <div className="gh-top-line">{head || <div style={{ ...line, width: "100%" }}><div style={{ ...grow, fontSize: "15px", fontWeight: 700 }}>{title}</div><HeadActs /></div>}</div>}
        <Activity tab={page.name} go={go} update={updates.part}/>
        <div ref={mid} className="gh-mid" style={{ overflowY: room ? "auto" : "visible" }}>
          <Focusable key={at + (here?.key ?? "")} ref={content} className={DRAWN.includes(page.name) && !here ? "gh gh-n" : "gh"}>
            <Guard key={at} page={page.name} back>{body()}</Guard>
          </Focusable>
        </div>
        <BottomBar now={ways.now} needs={waiting()} recording={filming.on} go={(place) => turn(turnTo(ways, place))} />
      </Focusable>
    </div>
  );
}

export default definePlugin(() => {
  // the panel is closed most of the time: these are said from here
  const incidentDone=addEventListener<[{phase:string;path?:string;signals?:number}]>("incident_done",r=>{
    notify(r.phase==="sent"?"done":"warn",r.phase==="sent"?"Đã gửi báo cáo một phiên":"Chưa xác nhận báo cáo trên Drive",r.path||"Đã dừng ghi. Chọn ghi lại nếu cần.");
  });
  let told = "";
  const foundTold = new Set<string>();
  const only = (titles: string[]) => (titles.length === 1 ? titles[0] : undefined);
  const steamOf = (title?: string) => (title ? games().find((game) => game.title === title)?.steam : undefined);
  setSpeaker((title, text) => toast({ kind: "done", title, text }));
  setPopup((popup) => toast({ ...popup, steam: popup.steam ?? steamOf(popup.game) }));
  /** A sync's news: one game by its name and cover, several by their number. */
  const moved = (titles: string[], long: string, short: string, sort: Popup["sort"]) => {
    const game = only(titles);
    notify("save", long, titles.join(", "), game, {
      sort,
      title: game ?? `${titles.length} game`,
      text: short,
      more: game ? "Google Drive" : titles.join(", "),
    });
  };
  const synced = addEventListener<[Synced]>("synced", ({ uploaded = [], restored = [], conflicts = [], found = [] }) => {
    if (restored.length) moved(restored, "Đã khôi phục save mới nhất", "Đã khôi phục tiến trình", "restore");
    // the game that was just closed has its own message: only the list has it
    const sent = uploaded.filter((title) => !saidHere(title));
    for (const title of uploaded.filter(saidHere)) notify("save", "Save đã được đồng bộ", title, title, false);
    if (sent.length) moved(sent, "Save đã được đồng bộ", "Đã sao lưu tiến trình", "upload");
    const now = conflicts.join(", ");
    if (now && now !== told) {
      notify("warn", "Xung đột phiên bản save", now, only(conflicts), !conflicts.every(saidHere) && {
        sort: "conflict",
        title: only(conflicts) ?? `${conflicts.length} game`,
        text: "Save có hai phiên bản",
        more: "Chọn bản muốn giữ",
      });
    }
    told = now;
    const fresh = found.filter((title) => !foundTold.has(title));
    if (fresh.length) {
      notify(
        "warn",
        "Tìm thấy vị trí save mới",
        `${fresh.join(", ")}. Xác nhận trong mục Cloud Save.`,
        only(fresh),
        false,
      );
    }
    fresh.forEach((title) => foundTold.add(title));
  });
  const finding = addEventListener<[Finding]>("finding", ({ step, title, learning, running }) => {
    if (learning && state.about) state.about.auto = false;
    const text = {
      waiting: "Khởi chạy game và lưu một lần",
      found: learning ? (running ? "Đã thấy file ghi. Thoát game để kiểm tra." : "Đã thấy file. Vào Save để kiểm tra trước khi chép.") : "Đã nhận diện save, có thể đóng game",
      nothing: learning ? "Chưa phát hiện save. Chưa chép bản nguồn." : "Chưa nhận diện được save, chọn trong Cloud Save",
    }[step as "waiting" | "found" | "nothing"];
    if (text) notify(step === "nothing" ? "warn" : "done", title, text, title, { sort: step === "found" ? "ready" : step === "waiting" ? "watch" : "warn" });
  });
  let step = "";
  let running = "";
  let startedMs = 0;
  const playing = addEventListener<[Playing]>("game", (game) => {
    if (game.shortcut && installs(game.shortcut)) return;
    note("game", { title: game.title, step: game.step, synced: game.synced, place: game.place });
    if (game.step === "missing") fault("save-missing", `${game.title}: không tìm thấy save`, { step: game.step });
    if (game.step === "closed") {
      if (step === "searching") fault("save-missing", `${game.title}: đã đóng game mà vẫn chưa tìm được save`);
      const app = game.shortcut ?? games().find((one) => one.title === game.title)?.steams?.appid;
      if (app && !recording.test) setTimeout(() => void proveAfter(app, game.title), 4000);
    }
    void gameStep(game.title, game.step === "closed", async () => {
      if (recording.test) await proveAfter(recording.test.app, game.title);
    });
    step = game.step;
    if (game.title !== running) {
      running = game.title;
      startedMs = Date.now();
      if (game.step !== "closed") toHome();
    }
    if (game.step === "closed") {
      const since = startedMs;
      if (running) setTimeout(() => void seekAfter(game.title, since), 8000);
      running = "";
    }
    const text = describePlaying(game);
    if (!text) return;
    const kind = game.step === "needs-you" || game.step === "missing" ? "warn" : "save";
    const steam = game.steam ?? steamOf(game.title);
    // how it stood at the start is said by welcome.ts; what changes while it
    // is played is said when it happens
    const news: Partial<Record<Playing["step"], Partial<Popup>>> = {
      "needs-you": {sort:"conflict",text:"Cần chọn bản save",more:"Mở mục Save"},
      found: { sort: "ready", text: "Đã nhận diện save" },
      missing: { sort: "warn", text: "Chưa nhận diện được save", more: "Vào mục Save để chọn" },
    };
    const said = news[game.step];
    const early = Date.now() - startedMs < 12000;
    notify(kind, game.title, text, game.title, !!said && (!early || kind==="warn") && (kind === "warn" || state.settings.tellOpen === true) && { ...said, steam });
  });
  const traced = addEventListener<[Trace]>("trace", (one) => {
    notify(
      one.what === "unsure" ? "warn" : "save",
      one.title,
      describeTrace(one),
      one.title,
      one.what === "unsure" && { text: "Phát hiện save chưa xác định" },
    );
  });
  type Reached = {
    game: string;
    steam: number;
    earlier: boolean;
    trophies: { name: string; title: string; icon: string; percent?: number; rarity?: string }[];
  };
  const recent = new Map<string,number>();
  const reached = addEventListener<[Reached]>("reached", ({ game, steam, earlier, trophies }) => {
    const now = Date.now();
    for (const [key,time] of recent) if (now-time>15000) recent.delete(key);
    trophies = trophies.filter(one=>{
      const key = JSON.stringify([steam,game,one.name]);
      if (!one.name || recent.has(key)) return false;
      recent.set(key,now);
      return true;
    });
    if (!trophies.length) return;
    if (earlier) {
      // what was reached long ago: one message for all of it
      notify("trophy",game,`Đã nhận ${trophies.length} thành tựu cũ.`,game,false);
    } else if (trophies.length > 2) {
      const names = trophies.map((one) => one.title).join(", ");
      notify("trophy", `Mở khóa ${trophies.length} thành tựu`, names, game, { text: game, more: names, steam });
    } else {
      for (const one of trophies) {
        const cup = cupOf(one as any);
        const rare = cup === "gold" || cup === "platinum";
        notify("trophy", `Mở khóa: ${one.title}`, game, game, {
          rare,
          cup,
          mark: one.name.startsWith("hub-") ? one.name : undefined,
          title: one.title,
          text: one.name.startsWith("hub-") ? "Dấu ấn mới" : `+${worth(one.percent)} XP`,
          more: game,
          icon: one.icon,
          steam,
        });
      }
    }
  });
  // after a scan, and after each new achievement; not while a page is open
  // only: they are told of over the game too
  const honours = () =>
    lookForHonours((ladder, rung) =>
      notify("trophy", `Dấu ấn: ${ladder.title}`, TIER_NAMES[rung.tier], undefined, {
        title: ladder.title,
        text: `Dấu ấn ${TIER_NAMES[rung.tier].toLowerCase()}`,
        more: ladder.text,
        medal: { sign: ladder.sign, tier: rung.tier },
        rare: true,
      }),
    );
  const stopHonours = onTrophies(honours);
  const stopData = startData();
  const stopViet = startViet();
  const stopInstalls = startInstalls();
  const stopSteamTime = startSteamTime();
  const stopSteamTrophies = startSteamTrophies();
  const stopLive = startLive();
  const stopRemote = startRemote();
  const stopPc = startPc();
  const stopScans = startScans();
  const stopCups = startCups();
  const stopHealth = startHealth();
  const stopRuntimes = startRuntimes();
  const stopWelcome = startWelcome();
  const stopFarewell = startFarewell();
  const stopGraphics = startGraphics();
  const stopArrivals = startArrivals();
  const stopRecorder = startRecorder();
  const ended = addEventListener<[Finished]>("finished", (done) => {
    note("save", { ...done });
    saveStep(done.title, done.status);
    if (["failed", "no-save", "conflict", "offline"].includes(done.status)) fault("save", `${done.title}: ${{ failed: "sao lưu save bị lỗi", "no-save": "không thấy save để sao lưu", conflict: "save có hai phiên bản", offline: "mất mạng khi sao lưu" }[done.status as "failed"]}`, { message: done.message });
  });
  const unpatch = patchGamePage();
  // draws what is said while Steam's menu is open, also with another plugin in it
  const HOST = "GameHubPopups";
  routerHook.addGlobalComponent?.(HOST, PopupHost);
  return {
    name: "Game Hub",
    // the page has its own head
    titleView: <TitleHead />,
    content: <Content />,
    icon: <FaCloudUploadAlt />,
    onDismount: () => {
      removeEventListener("incident_done",incidentDone);
      removeEventListener("synced", synced);
      removeEventListener("finding", finding);
      removeEventListener("game", playing);
      removeEventListener("reached", reached);
      removeEventListener("trace", traced);
      stopHonours();
      stopData();
      stopViet();
      stopInstalls();
      stopSteamTime();
      stopSteamTrophies();
      stopLive();
      stopRemote();
      stopPc();
      stopScans();
      stopCups();
      stopHealth();
      stopRuntimes();
      stopWelcome();
      stopFarewell();
      stopGraphics();
      stopArrivals();
      stopRecorder();
      stopCheckup();
      removeEventListener("finished", ended);
      stopPopups();
      routerHook.removeGlobalComponent?.(HOST);
      unpatch();
    },
  };
});
