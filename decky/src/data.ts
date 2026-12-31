import { addEventListener, callable, removeEventListener } from "@decky/api";
import { useEffect, useReducer } from "react";

import { getSettings, saveSettings, watchers } from "./play";
import type { Entry, GamePlay, Settings, Timeline } from "./play";
import { NEEDS_USER, getLive, info, nowPlaying, sync } from "./shared";
import type { Game, Info, Live, Missing, Outcome, Playing } from "./shared";
import { plain, shortcuts, steamsOwn } from "./steamtime";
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
  about?: Info;
  outcome: Outcome;
  live?: Live;
  timeline: Timeline;
  trophies: GameTrophies[];
  /** Whether a game's achievements are read, by Steam's number. */
  support: Record<number, Support>;
  /** Game Hub's own marks, by game. */
  milestones: Record<string, Milestone[]>;
  playing: Playing | null;
  settings: Settings;
  notices: Notice[];
  /** Steam's number by title, for the pictures of games added by hand. */
  numbers: Record<string, number>;
  /** A sync the user started. */
  working: boolean;
  /** Everything was read once. */
  ready: boolean;
}

/** What the app that downloads games is called in Steam. */
/** Not games: the app, and the place any program from the file page runs in. */
export const RUNNER_NAME = "Game Hub: chạy file";
export const NOT_GAMES = ["Game Hub", RUNNER_NAME];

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
}

const getTrophies = callable<
  [],
  { games?: GameTrophies[]; milestones?: Record<string, Milestone[]> }
>("trophies");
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
  milestones: {},
  playing: null,
  settings: { play: true, saves: true },
  notices: [],
  numbers: {},
  working: false,
  ready: false,
};
const pages = new Set<() => void>();
const changed = () => pages.forEach((tell) => tell());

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

export async function loadSaves(): Promise<void> {
  const [about, now] = await Promise.all([info().catch(() => undefined), getLive().catch(() => undefined)]);
  if (about) state.about = about;
  const busy = !!now?.running && !!now.live && now.live.phase !== "done";
  state.live = busy ? now?.live : undefined;
  const found = now?.live?.outcome;
  if (found?.games?.length || found?.lastSyncMs) state.outcome = found;
  changed();
  if (state.ready) loadNumbers();
}

export async function loadPlay(): Promise<void> {
  state.timeline = (await getTimeline().catch(() => undefined)) ?? state.timeline;
  changed();
}

export async function loadTrophies(): Promise<void> {
  const answer = await getTrophies().catch(() => undefined);
  state.trophies = answer?.games ?? state.trophies;
  for (const [title, list] of Object.entries(answer?.milestones ?? {})) state.milestones[plain(title)] = list;
  changed();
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
    loadAll().then(loadSaves).then(() => !gone && again());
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
      getSettings().catch(() => state.settings),
      getNotices().catch(() => []),
      loadSaves(),
      loadPlay(),
      loadTrophies(),
    ]);
    state.playing = playing;
    state.settings = settings;
    // what came in meanwhile stays
    state.notices = [...state.notices, ...notices.filter((one) => !state.notices.some((other) => other.id === one.id))];
    state.ready = true;
    changed();
    loadNumbers();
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

/** Over whatever is on the screen: few words, and the game's picture. */
export interface Popup {
  kind: Notice["kind"];
  title: string;
  text: string;
  more?: string;
  game?: string;
  steam?: number | null;
  icon?: string;
  /** Few players have it. */
  rare?: boolean;
}
let show: (popup: Popup) => void = () => undefined;
/** The popups are drawn in popup.tsx. */
export function setPopup(own: typeof show): void {
  show = own;
}

/** Kept in the list of messages, and shown over whatever is on the screen
 * unless the user wants it quiet. `popup`: other words there, or `false`: only
 * the list has it. */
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
}

/** In milliseconds, whoever counted. */
export const playedMs = (game: Whole) => game.steams?.minutes ? game.steams.minutes * 60000 : (game.play?.totalMs ?? 0);

export function games(): Whole[] {
  const all = new Map<string, Whole>();
  const of = (title: string, steam?: number | null): Whole => {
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
    game.installed ||= save.localFiles > 0 && save.status !== "not-installed";
  }
  for (const missing of state.outcome.withoutSaves ?? []) {
    const game = of(missing.title, missing.steamId);
    game.missing = missing;
    game.installed = true;
  }
  for (const play of state.timeline.summary?.games ?? []) of(play.title, play.steam).play = play;
  for (const trophies of state.trophies) of(trophies.title, trophies.steam).trophies = trophies;
  // the user's or the store's word: two games are never put together by it
  for (const game of all.values()) game.steam = state.numbers[game.title] || game.steam;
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
  return [...all.values()]
    .filter((game) => !hidden.includes(game.key) && (game.shortcut || game.installed || !deleted.includes(game.key)))
    .sort((a, b) => last(b) - last(a) || a.title.localeCompare(b.title));
}

export const waiting = (): number =>
  (state.outcome.games ?? []).filter((game) => NEEDS_USER.includes(game.status)).length +
  (state.outcome.withoutSaves ?? []).filter((game) => !game.inRegistry && game.suggested.length > 0).length;

/** 20 for an hour played, 10 to 50 for an achievement by how rare it is. */
export function level(): { level: number; have: number; need: number } {
  const hours = (state.timeline.summary?.totalMs ?? 0) / 3600000;
  const worth = (percent?: number) => (percent === undefined ? 15 : percent < 5 ? 50 : percent < 15 ? 30 : percent < 40 ? 20 : 10);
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
    ["hours", addEventListener("hours", loadPlay)],
    ["connected", addEventListener("connected", loadSaves)],
    ["played", addEventListener("played", loadPlay)],
    ["reached", addEventListener("reached", loadTrophies)],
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
      }),
    ],
  ] as const;
  loadAll();
  setTimeout(loadSupport, 6000);
  return () => listeners.forEach(([name, listener]) => removeEventListener(name, listener as any));
}

export type { Entry, Game, GamePlay, GameTrophies, Outcome, Playing, Settings };
