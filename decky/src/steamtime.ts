import { addEventListener, callable, removeEventListener } from "@decky/api";

/**
 * The hours Steam shows for the games the user added to it by hand.
 *
 * Steam's own count is taken in first, so that what was played before Game
 * Hub isn't lost. Then the sum of all devices is shown in its place. Only what
 * this screen shows changes: nothing is written to Steam or to the account,
 * and Steam's own games are left alone.
 */

export interface Overview {
  appid: number;
  app_type: number;
  display_name: string;
  minutes_playtime_forever: string | number;
  rt_last_time_played: number;
}
interface GamePlay {
  title: string;
  steam: number | null;
  shortcuts: number[];
  totalMs: number;
  lastMs: number;
}

const SHORTCUT = 1073741824;
const getTimeline = callable<[], { summary?: { games: GamePlay[] } }>("timeline");
const sendTimes = callable<
  [times: { shortcut: number; title: string; minutes: number; lastMs: number }[]],
  { changed?: boolean; error?: string }
>("steam_times");
const getSettings = callable<[], { steam?: boolean }>("play_settings");

// outlives this plugin: after an update Steam still shows our number, and it
// must not be taken for Steam's own
type Numbers = Record<string, number>;
const memory: { real: Numbers; shown: Numbers } = ((window as any).__gamehubSteamTime ??= {
  real: {},
  shown: {},
});

export const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
const minutes = (app: Overview) => Number(app.minutes_playtime_forever) || 0;

/** Numbers the program and the pages have seen, for a Steam whose lists are
 * elsewhere than expected. */
const seen = new Set<number>();
const fromFile = new Set<number>();

let listed: { at: number; list: Overview[] } | undefined;
export function shortcuts(): Overview[] {
  if (!listed || Date.now() - listed.at > 3000) listed = { at: Date.now(), list: readShortcuts() };
  return listed.list;
}

function readShortcuts(): Overview[] {
  const { appStore, collectionStore } = window as any;
  const lists = [
    () => appStore?.allApps,
    () => collectionStore?.allAppsCollection?.allApps,
    () => collectionStore?.deckDesktopApps?.allApps,
    () => [...(collectionStore?.deckDesktopApps?.apps?.values?.() ?? [])],
    () => [...(appStore?.m_mapApps?.values?.() ?? [])],
    () => [...seen].map((id) => appStore?.GetAppOverviewByAppID?.(id)),
  ];
  const found = new Map<number, Overview>();
  for (const list of lists) {
    try {
      for (const app of list() ?? []) {
        if (app && (app.app_type === SHORTCUT || fromFile.has(app.appid)) && !found.has(app.appid)) found.set(app.appid, app);
      }
    } catch {
      // that list isn't in this Steam
    }
  }
  return [...found.values()];
}

/** Steam keeps the hours in two places: the list of games, and what a game's
 * page shows. Each may have a number the other lacks. */
interface Box {
  key: string;
  get(): number;
  set(minutes: number): void;
}
/** What a game's page was given, by number. */
const pages = new Map<number, any>();

function boxes(app: Overview): Box[] {
  const out: Box[] = [
    {
      key: `${app.appid}`,
      get: () => minutes(app),
      set: (value) => {
        app.minutes_playtime_forever = value.toFixed(1);
      },
    },
  ];
  const { appDetailsStore } = window as any;
  const stored = [
    () => pages.get(app.appid),
    () => appDetailsStore?.GetAppDetails?.(app.appid),
    () => appDetailsStore?.m_mapAppData?.get?.(app.appid)?.details,
  ];
  const known = new Set<any>();
  for (const find of stored) {
    try {
      const details = find();
      if (!details || typeof details !== "object" || known.has(details)) continue;
      known.add(details);
      out.push({
        key: `${app.appid}d`,
        get: () => Number(details.nPlaytimeForever) || 0,
        set: (value) => {
          details.nPlaytimeForever = Number(value.toFixed(1));
        },
      });
    } catch {
      // not in this Steam
    }
  }
  return out;
}

/** What each place says of a game's hours, in minutes. */
export function hoursOf(): { shortcut: number; title: string; list: number; page: number; shown: number }[] {
  return shortcuts().map((app) => ({
    shortcut: app.appid,
    title: app.display_name,
    list: memory.real[`${app.appid}`] ?? minutes(app),
    page: Math.max(memory.real[`${app.appid}d`] ?? 0, memory.real[`${app.appid}p`] ?? 0),
    shown: minutes(app),
  }));
}
/** Asks Steam once more, and waits for the answer. */
export async function hoursAgain(): Promise<void> {
  pages.clear();
  await askDetails();
  await sendAgain();
}

/** The hours of Steam's own games on this device: Steam counts them on every
 * device itself, they are only shown. */
type Own = { appid: number; title: string; minutes: number; lastMs: number };
let ownLast: { at: number; list: Own[] } | undefined;
export function steamsOwn(): Own[] {
  // thousands of entries: not for every picture of a page
  if (!ownLast || Date.now() - ownLast.at > 60000) ownLast = { at: Date.now(), list: readOwn() };
  return ownLast.list;
}

function readOwn(): Own[] {
  try {
    const { appStore, collectionStore } = window as any;
    const list: any[] = appStore?.allApps ?? collectionStore?.allAppsCollection?.allApps ?? [];
    return list
      .filter((app) => app?.app_type === 1 && app.installed)
      .map((app) => ({
        appid: app.appid,
        title: app.display_name,
        minutes: minutes(app),
        lastMs: (app.rt_last_time_played || 0) * 1000,
      }));
  } catch {
    return [];
  }
}

let sendAgain: () => Promise<void> = async () => undefined;
let showNow: () => void = () => undefined;
const asked = new Set<number>();
/** A game's page is open: its own hours are known for sure now. */
export async function steamTimeOf(appid: number): Promise<void> {
  seen.add(appid);
  if (asked.has(appid)) return;
  asked.add(appid);
  await sendAgain();
}

/** Called while Steam draws a game's page, with what it draws. */
export function pageOf(overview: any, details: any): void {
  if (overview?.app_type !== SHORTCUT || !details) return;
  pages.set(overview.appid, details);
  showNow();
}

const WORDS = /^(play ?time|thời gian chơi|giờ chơi|đã chơi)$/i;
/** The hours a game's page really shows, whoever wrote them there: the last
 * word when Steam's own lists don't have them. */
export function readPage(root: Document, appid: number): void {
  try {
    for (const one of Array.from(root.querySelectorAll("div, span"))) {
      if (one.childElementCount || !WORDS.test((one.textContent ?? "").trim())) continue;
      const text = (one.parentElement?.textContent ?? "").replace(one.textContent ?? "", " ");
      const found = text.match(/([\d.,]+)\s*(hours?|hrs?|h\b|giờ|minutes?|mins?|phút)/i);
      if (!found) continue;
      const number = Number(found[1].replace(",", "."));
      const total = /^(h|giờ)/i.test(found[2]) ? number * 60 : number;
      const app = shortcuts().find((other) => other.appid === appid);
      if (!app || !total) return;
      const ours = Math.max(0, ...boxes(app).map((box) => memory.shown[box.key] ?? 0));
      // it is written in tenths of an hour
      if (total > Math.max(real(app), ours) + 6) {
        memory.real[`${appid}p`] = total;
        sendAgain();
      }
      return;
    }
  } catch (error) {
    console.warn("[Game Hub] page time", error);
  }
}

/** Steam's own number, also while ours is shown. */
function real(app: Overview): number {
  let most = memory.real[`${app.appid}p`] ?? 0;
  for (const box of boxes(app)) {
    const now = box.get();
    const shown = memory.shown[box.key];
    if (shown === undefined || Math.abs(now - shown) > 0.11) memory.real[box.key] = now;
    most = Math.max(most, memory.real[box.key] ?? 0);
  }
  return most;
}

function show(app: Overview, wanted: number) {
  const value = Number(wanted.toFixed(1));
  for (const box of boxes(app)) {
    if (Math.abs(box.get() - value) >= 0.11) box.set(value);
    memory.shown[box.key] = value;
  }
}

function restore() {
  for (const app of shortcuts()) {
    real(app);
    for (const box of boxes(app)) {
      if (memory.shown[box.key] !== undefined) box.set(memory.real[box.key] ?? 0);
      delete memory.shown[box.key];
    }
  }
}

/** Steam gives the numbers of a game's page when asked, one by one. */
async function askDetails(): Promise<void> {
  const register = (window as any).SteamClient?.Apps?.RegisterForAppDetails;
  if (!register) return;
  for (const app of shortcuts()) {
    if (pages.has(app.appid)) continue;
    await new Promise<void>((done) => {
      let handle: any;
      const end = () => {
        clearTimeout(late);
        // the first answer may come before the handle
        setTimeout(() => handle?.unregister?.(), 0);
        done();
      };
      const late = setTimeout(end, 1500);
      try {
        handle = (window as any).SteamClient.Apps.RegisterForAppDetails(app.appid, (details: any) => {
          const own = Number(details?.nPlaytimeForever) || 0;
          const shown = memory.shown[`${app.appid}d`];
          if (own && (shown === undefined || Math.abs(own - shown) > 0.11)) {
            memory.real[`${app.appid}p`] = Math.max(memory.real[`${app.appid}p`] ?? 0, own);
          }
          end();
        });
      } catch {
        end();
      }
    });
  }
}

export function startSteamTime(): () => void {
  let games: GamePlay[] = [];
  let on = true;
  const apply = () => {
    try {
      if (!on) return restore();
      for (const app of shortcuts()) {
        const own = real(app);
        const game = games.find(
          (one) => one.shortcuts.includes(app.appid) || plain(one.title) === plain(app.display_name),
        );
        // never less than what Steam itself counted
        if (game && game.totalMs / 60000 > own) show(app, game.totalMs / 60000);
        const last = Math.floor((game?.lastMs ?? 0) / 1000);
        if (last > (app.rt_last_time_played || 0)) app.rt_last_time_played = last;
      }
    } catch (error) {
      console.warn("[Game Hub] Steam time", error);
    }
  };
  const known = async () => {
    // Steam's lists differ from version to version, its file doesn't
    const numbers = await callable<[], number[]>("shortcut_numbers")().catch(() => []);
    numbers.forEach((id) => {
      seen.add(id);
      fromFile.add(id);
    });
    listed = undefined;
  };
  const load = async () => {
    on = (await getSettings().catch(() => undefined))?.steam ?? true;
    games = (await getTimeline().catch(() => undefined))?.summary?.games ?? games;
    games.forEach((game) => game.shortcuts.forEach((id) => seen.add(id)));
    apply();
  };
  const send = async () => {
    try {
      const times = shortcuts()
        .map((app) => ({
          shortcut: app.appid,
          title: app.display_name,
          minutes: real(app),
          lastMs: (app.rt_last_time_played || 0) * 1000,
        }))
        .filter((one) => one.shortcut);
      if (times.length) await sendTimes(times);
    } catch (error) {
      console.warn("[Game Hub] Steam time", error);
    }
    await load();
  };
  sendAgain = send;
  showNow = apply;
  // Steam fills its list a while after it starts
  const first = setTimeout(async () => {
    // the program's own numbers first, then what Steam has on them
    await known();
    await load();
    await askDetails();
    await send();
  }, 8000);
  const again = setInterval(apply, 20000);
  const played = addEventListener("played", send);
  const synced = addEventListener("synced", load);
  const hours = addEventListener("hours", load);
  const settings = addEventListener("play-settings", load);
  return () => {
    clearTimeout(first);
    clearInterval(again);
    removeEventListener("played", played);
    removeEventListener("synced", synced);
    removeEventListener("hours", hours);
    removeEventListener("play-settings", settings);
    showNow = () => undefined;
    sendAgain = async () => undefined;
    restore();
  };
}
