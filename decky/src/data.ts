import { callable } from "./calls";
import type { GraphicsProfile } from "./contracts";
import { rankOf } from "./emblem";
import { verifiedList } from "./evidence";
import type { Sign, Tier } from "./marks";
import { addEventListener, removeEventListener } from "@decky/api";
import { useEffect, useReducer } from "react";

import { getSettings, saveSettings, watchers } from "./play";
import type { Entry, GamePlay, Settings, Timeline } from "./play";
import { NEEDS_USER, getLive, info, nowPlaying, sync } from "./shared";
import type { Game, Info, Live, Missing, Outcome, Playing } from "./shared";
import { steamOrder, plain, shortcuts, steamsOwn } from "./steamtime";
import type { GameTrophies } from "./trophies";

/**
 * What all pages show, read once and kept: a page that opens looks at
 * nothing. It is read again when the program says that something changed.
 */

export interface Notice {
  id: number;
  at: number;
  kind: "save" | "trophy" | "warn" | "done";
  title: string;
  text: string;
  read: boolean;
  /** The game's page, when it is about one. */
  game?: string;
}

interface State {
  /** By the number in Steam. */
  graphics: Record<string, GraphicsProfile>;
  about?: Info;
  outcome: Outcome;
  live?: Live;
  timeline: Timeline;
  trophies: GameTrophies[];
  /** Whether a game's achievements are read, by Steam's number. */
  support: Record<number, Support>;
  /** The files achievements were written to, by the game's number in Steam. */
  filed: Record<string, Filed>;
  /** Game Hub's own marks, by game. */
  milestones: Record<string, Milestone[]>;
  playing: Playing | null;
  settings: Settings;
  notices: Notice[];
  /** Steam's number by title, for the pictures of games added by hand. */
  numbers: Record<string, number>;
  /** Games Steam doesn't have, by what the user calls them there. */
  epic: Record<string, { title: string; sandbox: string; wantsList: boolean }>;
  /** What was downloaded or is on its way. */
  downloads: Downloaded[];
  /** What the user's library in Hydra has, on any device. */
  owned: Owned[];
  /** A sync the user started. */
  working: boolean;
  /** Everything was read once. */
  ready: boolean;
}

/** What the app that downloads games is called in Steam. */
/** Not games: the app, and the place any program from the file page runs in. */
export const RUNNER_NAME = "Game Hub: chạy file";
/** Starts Moonlight. What is played on the PC is counted there. */
export const REMOTE_NAME = "Game Hub: Remote PC";
export const NOT_GAMES = ["Game Hub", RUNNER_NAME, REMOTE_NAME, "Moonlight"];

export interface Downloaded {
  offer?:{gone?:boolean}|null;
  task?:string;bytes?:number|null;size?:number|null;speed?:number|null; leftMs?:number|null; error?:string|null;
  shop: string;
  objectId: string;
  title: string;
  step: string;
  part: number | null;
  folder: string | null;
}

/** Nothing is done to it any more: it came down, or is in Steam already. */
export const isOver = (one: { step: string }) => one.step === "done" || one.step === "ready";

/** A game as a store has it. */
export interface Found {
  shop: string;
  objectId: string;
  title: string;
  /** The user's own sources that have it. */
  sources?: string[] | null;
  /** Of Steam's players, in percent, and how many said so. */
  liked?: number;
  reviews?: number;
  released?: string;
  off?: number;
  /** Steam's words on it, by their numbers. */
  tags?: number[];
}
export interface Owned extends Found {
  /** Steam has it: its own, or a shortcut to this very file. */
  inSteam: boolean;
  program: string | null;
}

const getTimeline = callable<[], Timeline>("timeline");
export interface Milestone {
  name: string;
  title: string;
  description: string;
  have: number;
  need: number;
  /** `null`: not yet; 0: before Game Hub counted. */
  atMs: number | null;
}
export type Step = "works" | "ready" | "live" | "on-windows" | "off" | "none" | "without";
export interface Support {
  title: string;
  steam: number;
  step: Step;
}
const getSupport = callable<[], { games?: Support[] }>("achievement_support");
/** Reads files of every game: when a page needs it, not each time. */
export async function loadSupport(): Promise<void> {
  const answer = await getSupport().catch(() => undefined);
  for (const one of answer?.games ?? []) state.support[one.steam] = one;
  changed();
  await loadFiled();
}

/** What lies on the disk for a game's achievements: never that one was
 * reached, only whether there is something to read. */
export interface Filed {
  program: boolean;
  records: { engine: string; state: string; modified: number; kind?: string; bytes?: number; players?: { id: string; name: string; modified: number; chosen: boolean }[] }[];
  keepers: { name: string; read: boolean }[];
}
const getFiled = callable<[games: { shortcut: number; steam: number }[]], Record<string, Filed>>("trophy_files");
export async function loadFiled(): Promise<void> {
  const list = games().filter((game) => game.shortcut && !game.steams).map((game) => ({ shortcut: game.shortcut!, steam: game.steam ?? game.trophies?.steam ?? 0 }));
  if (!list.length) return;
  const answer = await getFiled(list).catch(() => undefined);
  if (answer && typeof answer === "object") {
    state.filed = answer;
    changed();
  }
}

const getTrophies = callable<
  [],
  { games?: GameTrophies[]; milestones?: Record<string, Milestone[]>; epic?: State["epic"] }
>("trophies");
const learned = new Set<() => void>();
/** `run` after each time the achievements were read again. */
export function onTrophies(run: () => void): () => void {
  learned.add(run);
  return () => void learned.delete(run);
}
const getNumbers = callable<[titles: string[]], Record<string, number>>("steam_numbers");
const getNotices = callable<[], Notice[]>("notices");
const refreshHours = callable<[], void>("refresh_hours");
const setNumber = callable<[title: string, number: number], void>("set_steam_number");
const saveNotices = callable<[list: Notice[]], void>("save_notices");

export const state: State = {
  outcome: {},
  timeline: {},
  trophies: [],
  support: {},
  filed: {},
  milestones: {},
  playing: null,
  settings: { play: true, saves: true },
  notices: [],
  numbers: {},
  epic: {},
  downloads: [],
  owned: [],
  graphics: {},
  working: false,
  ready: false,
};
const pages = new Set<() => void>();
const changed = () => pages.forEach((tell) => tell());
/** What was read is only taken when it says something else than before: a page
 * that shows the same is not drawn again, and nothing in it moves. */
const said = new Map<string, string>();
function news(name: string, value: unknown): boolean {
  const text = JSON.stringify(value) ?? "";
  if (said.get(name) === text) return false;
  said.set(name, text);
  return true;
}
/** When each part was read the last time. */
export const readAt: Partial<Record<Part, number>> = {};
type Part = "saves" | "play" | "trophies" | "downloads" | "owned" | "graphics";

export function useData(): State {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    pages.add(again);
    return () => {
      pages.delete(again);
    };
  }, []);
  return state;
}

let saveRequest=0;
export async function loadSaves(): Promise<void> {
  const request=++saveRequest;
  const [about, now] = await Promise.all([info().catch(() => undefined), getLive().catch(() => undefined)]);
  if(request!==saveRequest)return;
  if(now?.live)readAt.saves = Date.now();
  const other = news("saves", [about, now?.running, now?.live]);
  if (about) state.about = about;
  const busy = !!now?.running && !!now.live && now.live.phase !== "done";
  state.live = busy ? now?.live : undefined;
  const found = now?.live?.outcome;
  if (!busy && found && (Array.isArray(found.games)||found.lastSyncMs!==undefined)) state.outcome=found;
  else if(!busy && !found) state.outcome={...state.outcome,error:"Chưa đọc được dữ liệu. Đang hiển thị lần kiểm tra trước."};
  if (other) changed();
  if (state.ready) loadNumbers();
}

export async function loadPlay(): Promise<void> {
  const found = await getTimeline().catch(() => undefined);
  readAt.play = Date.now();
  if (!found || !news("play", found)) return;
  state.timeline = found;
  changed();
}

export async function loadTrophies(): Promise<void> {
  const answer = await getTrophies().catch(() => undefined);
  readAt.trophies = Date.now();
  const same = !!answer && !news("trophies", answer);
  state.trophies = answer?.games?.map(verifiedList) ?? state.trophies;
  for (const [title, list] of Object.entries(answer?.milestones ?? {})) state.milestones[plain(title)] = list;
  state.epic = answer?.epic ?? state.epic;
  if (!same) changed();
  if (answer?.games && !same) learned.forEach((tell) => tell());
  for (const one of Object.values(state.epic)) {
    if (!one.wantsList || wanted.has(one.sandbox)) continue;
    wanted.add(one.sandbox);
    const said = await getEpicList(one.sandbox).catch((error) => ({ error: String(error) }));
    // asked again when the page is opened the next time
    if (said?.error) wanted.delete(one.sandbox);
    else await loadTrophies();
  }
}
const getEpicList = callable<[sandbox: string], { error?: string }>("epic_list");
const wanted = new Set<string>();

const askStore = callable<[what: string, details: object], Downloaded[] | { error?: string }>("store");
/** What was downloaded is in the library too, before Steam has it. */
let downloadRequest=0;
export async function loadDownloads(): Promise<void> {
  const ticket=++downloadRequest;
  const answer = await askStore("downloads", {}).catch(() => undefined);
  if (ticket!==downloadRequest || !Array.isArray(answer)) return;
  readAt.downloads = Date.now();
  if (!news("downloads", answer)) return;
  state.downloads = answer;
  changed();
}

let ownedMs = 0;
/** The library in Hydra: with a game's place and its sources. */
export async function loadOwned(always = false): Promise<void> {
  if (!always && Date.now() - ownedMs < 60000) return;
  ownedMs = Date.now();
  const answer = (await askStore("library", {}).catch(() => undefined)) as unknown;
  if (!Array.isArray(answer)) return void (ownedMs = 0);
  readAt.owned = Date.now();
  if (!news("owned", answer)) return;
  state.owned = answer;
  changed();
}

const getProfiles = callable<[], Record<string, GraphicsProfile>>("graphics_profiles");
/** Which games have frame generation put in, by their number in Steam. */
export async function loadGraphics(): Promise<void> {
  const answer = await getProfiles().catch(() => undefined);
  readAt.graphics = Date.now();
  if (!answer || "error" in answer || !news("graphics", answer)) return;
  state.graphics = answer;
  changed();
}

const READ: Record<Part, () => Promise<void>> = {
  saves: loadSaves,
  play: loadPlay,
  trophies: loadTrophies,
  downloads: loadDownloads,
  owned: () => loadOwned(true),
  graphics: loadGraphics,
};
const OLD_MS = 30_000;
let freshening: Promise<void> | undefined;
/** When the library and a game's page are read again: when the panel or the
 * page is opened and what it shows is older than half a minute, and at once
 * when something happened (a game was closed, a save sent, a download done, an
 * achievement reached). In the background, in place, never from the top. */
export function freshen(older = OLD_MS): Promise<void> {
  if (!state.ready) return loadAll();
  const parts = (Object.keys(READ) as Part[]).filter((part) => Date.now() - (readAt[part] ?? 0) > older);
  if (!parts.length) return Promise.resolve();
  freshening ??= Promise.all(parts.map((part) => READ[part]().catch(() => undefined))).then(() => {
    freshening = undefined;
    // Steam's own list may have another game since
    changed();
  });
  return freshening;
}

export async function syncNow(): Promise<string | undefined> {
  if (state.working) return undefined;
  state.working = true;
  changed();
  const answer = await sync().catch((error) => ({ error: String(error) }) as Outcome);
  state.working = false;
  if (answer.games) state.outcome = answer;
  await loadSaves();
  return answer.error ?? answer.offline ?? undefined;
}

let refreshed = 0;
/** While a page is open: often when something moves, else hardly. */
export function useWatch(): void {
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    let gone = false;
    const again = () => {
      timer = setTimeout(async () => {
        await loadSaves();
        if (!gone) again();
      }, state.live || state.working ? 2000 : 20000);
    };
    loadAll().then(() => freshen(10_000)).then(() => !gone && again());
    if (Date.now() - refreshed > 120000) {
      refreshed = Date.now();
      refreshHours().catch(() => undefined);
    }
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, []);
}

let asking = false;
async function loadNumbers(): Promise<void> {
  const titles = games()
    .filter((game) => !game.steam && state.numbers[game.title] === undefined)
    .map((game) => game.title);
  if (asking || !titles.length) return;
  asking = true;
  const answer = await getNumbers(titles).catch(() => undefined);
  asking = false;
  if (!answer) return;
  state.numbers = { ...state.numbers, ...answer };
  changed();
}

/** The user says which game of Steam's it is. */
export async function chooseNumber(title: string, number: number): Promise<void> {
  await setNumber(title, number).catch(() => undefined);
  state.numbers = { ...state.numbers, [title]: number };
  changed();
}

let loading: Promise<void> | undefined;
/** The first page asks for it; later ones find it done. */
export function loadAll(): Promise<void> {
  loading ??= (async () => {
    const [playing, settings, notices] = await Promise.all([
      nowPlaying().catch(() => null),
      getSettings().catch(() => undefined),
      getNotices().catch(() => []),
      loadSaves(),
      loadPlay(),
      loadTrophies(),
    ]);
    state.playing = playing;
    if (settings) state.settings = settings;
    // only over settings that were really read
    if (settings && !settings.lookBefore) {
      // the new look, once; the old one is a press away in the settings
      const { wall: _, ...look } = settings.look ?? {};
      void change({ ...settings, look: { ...look, color: "hub", hue: undefined, round: undefined }, lookBefore: settings.look ?? { color: "steam" }, libraryLayout: "list", home: undefined, homeOff: undefined });
    }
    if (settings && !settings.look142) {
      // what was drawn and agreed on for 1.4.2, once; the look of before is a
      // press away in the settings
      const { wall: _wall, ...look } = state.settings.look ?? {};
      const mine = look.color === "hub" && look.hue === undefined;
      void change({ ...state.settings, look: { ...look, color: "hub", hue: undefined, round: undefined }, ...(mine ? {} : { lookBefore: settings.look ?? { color: "steam" } }), look142: true });
    }
    // before 1.4.1 the card stood at the left unless told: once told, that
    // was a choice, and it is read this one time
    if (settings && settings.right !== undefined) {
      const { right, ...rest } = state.settings;
      void change({ ...rest, left: rest.left ?? right === false });
    }
    // what came in meanwhile stays
    state.notices = [...state.notices, ...notices.filter((one) => !state.notices.some((other) => other.id === one.id))];
    state.ready = true;
    changed();
    loadNumbers();
    loadDownloads();
    loadOwned();
    loadGraphics();
    rose();
  })();
  return loading;
}

export async function change(settings: Settings): Promise<void> {
  state.settings = settings;
  changed();
  await saveSettings(settings).catch(() => undefined);
  watchers.forEach((tell) => tell(settings));
}

export function setNotices(notices: Notice[]): void {
  state.notices = notices.slice(0, 100);
  changed();
  saveNotices(state.notices).catch(() => undefined);
}

/** What a popup is about: each has its own sign and color. */
export type Sort =
  | Notice["kind"]
  | "sync" | "ready" | "upload" | "restore" | "watch" | "conflict" | "download" | "install" | "added" | "level" | "tool" | "report";

/** Over whatever is on the screen: few words, and the game's picture. */
export interface Popup {
  kind: Notice["kind"];
  sort?: Sort;
  /** Of the user, when it went up. */
  level?: number;
  title: string;
  text: string;
  more?: string;
  game?: string;
  steam?: number | null;
  icon?: string;
  /** Few players have it. */
  rare?: boolean;
  /** What it is cast in, or which of Game Hub's marks it is. */
  cup?: "platinum" | "gold" | "silver" | "bronze";
  mark?: string;
  /** One of the challenges over the whole collection. */
  medal?: { sign: Sign; tier: Tier };
}
let show: (popup: Popup) => void = () => undefined;
/** The popups are drawn in popup.tsx. */
export function setPopup(own: typeof show): void {
  show = own;
}

/** Kept in the list of messages, and shown over whatever is on the screen
 * unless the user wants it quiet. `popup`: other words there, or `false`: only
 * the list has it. */
/** Said over the game and not kept in the list: it is over in a moment. */
export function tellNow(popup: Popup): void {
  const { quiet, tellSave, muted } = state.settings;
  if (popup.kind === "save" && (tellSave === false || quiet)) return;
  if (popup.game && popup.kind !== "warn" && muted?.includes(plain(popup.game))) return;
  show(popup);
}

export function notify(
  kind: Notice["kind"],
  title: string,
  text: string,
  game?: string,
  popup: Partial<Popup> | false = {},
): void {
  const last = state.notices[0];
  if (last && last.title === title && last.text === text && Date.now() - last.at < 60000) return;
  setNotices([{ id: Date.now() + Math.random(), at: Date.now(), kind, title, text, read: false, game }, ...state.notices]);
  const { quiet, tellSave, tellTrophy, onlyRare, muted } = state.settings;
  const off =
    (kind === "save" && tellSave === false) ||
    (kind === "trophy" && (tellTrophy === false || (!!onlyRare && popup !== false && popup.rare === false))) ||
    (kind !== "warn" && ((quiet && !!state.playing) || (!!game && muted?.includes(plain(game)))));
  if (!off && popup !== false) show({ kind, title, text, game, ...popup });
}

/** Everything known of one game, from every source, under one name. */
export interface Whole {
  key: string;
  title: string;
  steam: number | null;
  shortcut?: number;
  installed: boolean;
  save?: Game;
  missing?: Missing;
  play?: GamePlay;
  trophies?: GameTrophies;
  /** One of Steam's own: Steam counts its hours, on every device. */
  steams?: { appid: number; minutes: number; lastMs: number };
  /** Not in Steam yet. */
  download?: Downloaded;
  /** In the user's library in Hydra. */
  owned?: Owned;
  /** Only looked at in the store: in no library. */
  found?: Found;
}

/** In milliseconds, whoever counted. */
export const playedMs = (game: Whole) => game.steams?.minutes ? game.steams.minutes * 60000 : (game.play?.totalMs ?? 0);

/** Steam's own word for one of its games. */
function realTitle(own: GameTrophies): string {
  const known = own.steam && (window as any).appStore?.GetAppOverviewByAppID?.(own.steam)?.display_name;
  if (known) own.title = known;
  return own.title;
}

export function games(): Whole[] {
  const all = new Map<string, Whole>();
  const of = (called: string, number?: number | null): Whole => {
    const epic = state.epic[called];
    const title = epic?.title ?? called;
    const steam = epic ? null : number;
    const key = plain(title);
    let game = all.get(key);
    if (!game && steam) game = [...all.values()].find((one) => one.steam === steam);
    if (!game) {
      game = { key, title, steam: steam ?? null, installed: false };
      all.set(key, game);
    }
    game.steam ??= steam ?? null;
    return game;
  };
  for (const app of shortcuts()) {
    // Game Hub's own app is no game
    if (NOT_GAMES.includes(app.display_name)) continue;
    const game = of(app.display_name);
    game.shortcut = app.appid;
    game.installed = true;
  }
  const now = state.playing;
  if (now) {
    // the one that runs is always there, whatever else is known of it
    const same = [...all.values()].find((one) => !!now.shortcut && one.shortcut === now.shortcut);
    const game = same ?? of(now.title, now.steam);
    game.shortcut ??= now.shortcut ?? undefined;
    game.installed = true;
  }
  for (const save of state.outcome.games ?? []) {
    const game = of(save.title, save.steamId);
    if (!game.save || save.localModifiedMs > game.save.localModifiedMs) game.save = save;
    // what Steam keeps of a game's save stays when the game is deleted
    const kept = (save.places ?? []).length > 0 && save.places.every((one) => /\/Steam\/userdata\//i.test(one));
    game.installed ||= save.localFiles > 0 && save.status !== "not-installed" && !kept;
  }
  for (const missing of state.outcome.withoutSaves ?? []) {
    const game = of(missing.title, missing.steamId);
    game.missing = missing;
    // Lossless Scaling and the like: a program of Steam's, no game
    const own = missing.steamId ? (window as any).appStore?.GetAppOverviewByAppID?.(missing.steamId) : undefined;
    if (!own || own.app_type === 1 || own.app_type === undefined) game.installed = true;
  }
  for (const play of state.timeline.summary?.games ?? []) of(play.title, play.steam).play = play;
  for (const trophies of state.trophies) of(realTitle(trophies), trophies.steam).trophies = trophies;
  for (const one of state.downloads) {
    const game = of(one.title, one.shop === "steam" ? Number(one.objectId) : null);
    if (!game.shortcut) game.download = one;
  }
  for (const one of state.owned) {
    const game = of(one.title, one.shop === "steam" ? Number(one.objectId) : null);
    game.owned = one;
    if (one.program) game.installed = true;
  }
  // the user's or the store's word: two games are never put together by it
  const epics = new Set(Object.values(state.epic).map((one) => plain(one.title)));
  for (const game of all.values()) if (!epics.has(game.key)) game.steam = state.numbers[game.title] || game.steam;
  if (state.settings.steams ?? true) {
    for (const own of steamsOwn()) {
      const game = of(own.title, own.appid);
      // added by hand as well: that one is counted here
      if (game.shortcut) continue;
      game.installed = true;
      game.steams = own;
    }
  }
  const hidden = state.settings.hidden ?? [];
  const deleted = state.settings.deleted ?? [];
  const last = (game: Whole) =>
    Math.max(game.play?.lastMs ?? 0, game.save?.localModifiedMs ?? 0, game.steams?.lastMs ?? 0);
  // as on Steam's own first page; what isn't in Steam comes after
  const order = steamOrder();
  const rank = (game: Whole) => Math.min(order.get((game.shortcut ?? 0) >>> 0) ?? Infinity, order.get(game.steams?.appid ?? 0) ?? Infinity);
  return [...all.values()]
    .filter((game) => !hidden.includes(game.key) && (game.shortcut || game.installed || game.download || !deleted.includes(game.key)))
    .sort((a, b) => (rank(a) === rank(b) ? 0 : rank(a) - rank(b)) || last(b) - last(a) || a.title.localeCompare(b.title));
}

export const waiting = (): number =>
  (state.outcome.games ?? []).filter((game) => NEEDS_USER.includes(game.status)).length +
  (state.outcome.withoutSaves ?? []).filter((game) => !game.inRegistry && game.suggested.length > 0).length;

/** Games the user looks at in the store and has nowhere: their page needs
 * them as if they were in the library. */
const strangers = new Map<string, Whole>();
export function meet(found: Found): string {
  const key = plain(found.title);
  const steam = found.shop === "steam" ? Number(found.objectId) : null;
  const known = games().find((game) => game.key === key || (!!steam && game.steam === steam));
  if (known) {
    // what the store just said of it is newer
    strangers.set(known.key, { ...known, found });
    return known.key;
  }
  strangers.set(key, { key, title: found.title, steam, installed: false, found });
  return key;
}
export const find = (key: string): Whole | undefined => {
  const met = strangers.get(key);
  const own = games().find((game) => game.key === key);
  return own ? { ...own, found: met?.found } : met;
};
/** Where a game is in the store. */
export const storeOf = (game: Whole): Found =>
  game.found ?? game.owned ?? game.download ?? { shop: game.steam ? "steam" : "own", objectId: game.steam ? String(game.steam) : "", title: game.title };

const LEVEL = "gh-level";
/** Says so once, when the user is a level higher than the last time. */
export function rose(): void {
  if (!state.ready) return;
  const now = level().level;
  let before = 0;
  try {
    before = Number(localStorage.getItem(LEVEL) ?? 0);
    localStorage.setItem(LEVEL, String(now));
  } catch {
    return;
  }
  if (before && now > before) notify("trophy", `Level ${now}`, "Đã đạt cấp độ mới.", undefined, { sort: "level", level: now, title: `${rankOf(now).name} · Level ${now}`, text: "Đã đạt cấp độ mới" });
}

/** 20 for an hour played, 10 to 50 for an achievement by how rare it is. */
/** What one achievement is worth, by how few have it. */
export const worth = (percent?: number) => (percent === undefined ? 15 : percent < 5 ? 50 : percent < 15 ? 30 : percent < 40 ? 20 : 10);
export function level(): { level: number; have: number; need: number } {
  const hours = (state.timeline.summary?.totalMs ?? 0) / 3600000;
  const reached = state.trophies.flatMap((game) => game.trophies.filter((one) => one.unlock));
  let have = Math.round(hours * 20) + reached.reduce((sum, one) => sum + worth(one.percent), 0);
  let at = 1;
  while (have >= 100 + at * 50) {
    have -= 100 + at * 50;
    at += 1;
  }
  return { level: at, have, need: 100 + at * 50 };
}

export const entriesOf = (title: string): Entry[] =>
  (state.timeline.entries ?? []).filter((entry) => plain(entry.title) === plain(title));

/** Listens as long as the plugin runs. */
export function startData(): () => void {
  const listeners = [
    ["synced", addEventListener("synced", () => Promise.all([loadSaves(), loadPlay()]))],
    [
      "store",
      addEventListener<[{ event: string }]>("store", ({ event }) => void (/unpacked|downloaded|changed/.test(event) && loadOwned(true))),
    ],
    ["hours", addEventListener("hours", loadPlay)],
    ["connected", addEventListener("connected", loadSaves)],
    ["played", addEventListener("played", () => loadPlay().then(rose))],
    ["reached", addEventListener("reached", () => loadTrophies().then(rose))],
    [
      "support",
      addEventListener<[Support]>("support", (one) => {
        state.support[one.steam] = one;
        changed();
      }),
    ],
    [
      "game",
      addEventListener<[Playing]>("game", (game) => {
        state.playing = game.step === "closed" ? null : game;
        changed();
        // what it found just now is written down
        loadSaves();
        // how long it was, and what was reached, is written a moment later
        if (game.step === "closed") setTimeout(() => void freshen(3000), 4000);
      }),
    ],
  ] as const;
  loadAll();
  setTimeout(loadSupport, 6000);
  return () => listeners.forEach(([name, listener]) => removeEventListener(name, listener as any));
}

export type { Entry, Game, GamePlay, GameTrophies, Outcome, Playing, Settings };
