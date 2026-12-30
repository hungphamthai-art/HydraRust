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
const memory: { real: Record<number, number>; shown: Record<number, number> } = ((
  window as any
).__gamehubSteamTime ??= { real: {}, shown: {} });

export const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
const minutes = (app: Overview) => Number(app.minutes_playtime_forever) || 0;

/** Numbers the program and the pages have seen, for a Steam whose lists are
 * elsewhere than expected. */
const seen = new Set<number>();

export function shortcuts(): Overview[] {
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
        if (app?.app_type === SHORTCUT && !found.has(app.appid)) found.set(app.appid, app);
      }
    } catch {
      // that list isn't in this Steam
    }
  }
  return [...found.values()];
}

let sendAgain: () => Promise<void> = async () => undefined;
/** A game's page is open: its own hours are known for sure now. */
export async function steamTimeOf(appid: number): Promise<void> {
  if (seen.has(appid)) return;
  seen.add(appid);
  await sendAgain();
}

/** Steam's own number, also while ours is shown. */
function real(app: Overview): number {
  const now = minutes(app);
  const shown = memory.shown[app.appid];
  if (shown === undefined || Math.abs(now - shown) > 0.11) memory.real[app.appid] = now;
  return memory.real[app.appid] ?? now;
}

function show(app: Overview, wanted: number) {
  const value = wanted.toFixed(1);
  if (Math.abs(minutes(app) - Number(value)) < 0.11) return;
  app.minutes_playtime_forever = value;
  memory.shown[app.appid] = Number(value);
}

function restore() {
  for (const app of shortcuts()) {
    const own = real(app);
    if (memory.shown[app.appid] !== undefined) app.minutes_playtime_forever = own.toFixed(1);
    delete memory.shown[app.appid];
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
        .filter((one) => one.minutes >= 1);
      if (times.length) await sendTimes(times);
    } catch (error) {
      console.warn("[Game Hub] Steam time", error);
    }
    await load();
  };
  sendAgain = send;
  // Steam fills its list a while after it starts
  const first = setTimeout(async () => {
    // the program's own numbers first, then what Steam has on them
    await load();
    await send();
  }, 8000);
  const again = setInterval(apply, 20000);
  const played = addEventListener("played", send);
  const synced = addEventListener("synced", load);
  const settings = addEventListener("play-settings", load);
  return () => {
    clearTimeout(first);
    clearInterval(again);
    removeEventListener("played", played);
    removeEventListener("synced", synced);
    removeEventListener("play-settings", settings);
    restore();
  };
}
