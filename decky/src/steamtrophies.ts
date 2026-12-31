import { callable } from "@decky/api";

import { loadTrophies } from "./data";
import { steamsOwn } from "./steamtime";

/** Achievements of games bought on Steam: Steam unlocks and shows them, Game
 * Hub asks it for them so that they are with the others. */

interface One {
  strID: string;
  bAchieved: boolean;
  rtUnlocked: number;
}
interface FromSteam {
  title: string;
  steam: number;
  reached: [name: string, atMs: number][];
}
const send = callable<[games: FromSteam[]], { count?: number; error?: string }>("steam_trophies");

const KEY = "gamehub-steam-trophies-2";
/** What was sent, as `number of achievements` by game. */
function sent(): Record<number, number> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}");
  } catch {
    return {};
  }
}

/** All that Steam knows were reached in a game; nothing: it didn't answer. */
async function ask(appid: number): Promise<One[] | undefined> {
  const { SteamClient, appDetailsStore } = window as any;
  try {
    const answer = await SteamClient.Apps.GetMyAchievementsForApp(String(appid));
    const list = answer?.data?.rgAchievements ?? answer?.rgAchievements;
    if (Array.isArray(list)) return list.filter((one: One) => one?.bAchieved);
  } catch {
    // not in this Steam: what its own page shows
  }
  try {
    await appDetailsStore?.RequestAchievements?.(appid);
    const own = appDetailsStore?.GetAchievements?.(appid);
    if (!own) return undefined;
    const lists: One[] = [...(own.vecHighlight ?? []), ...(own.vecAchievedHidden ?? []), ...(own.vecUnachieved ?? [])];
    return [...new Map(lists.filter((one) => one?.bAchieved).map((one) => [one.strID, one])).values()];
  } catch {
    return undefined;
  }
}

let going: Promise<void> | undefined;
/** Asks for one game, or for all that were played. */
export function steamTrophies(only?: number, again = false): Promise<void> {
  const last = going ?? Promise.resolve();
  const now = last.then(() => take(only, again)).catch(() => undefined);
  going = now;
  return now;
}

async function take(only?: number, again = false): Promise<void> {
  const known = sent();
  const games = steamsOwn().filter((game) => (only ? game.appid === only : game.minutes > 0));
  let batch: FromSteam[] = [];
  let news = false;
  const flush = async () => {
    if (!batch.length) return;
    const answer = await send(batch).catch(() => ({ error: "?", count: 0 }));
    if (!answer.error) {
      for (const game of batch) known[game.steam] = game.reached.length;
      try {
        localStorage.setItem(KEY, JSON.stringify(known));
      } catch {
        // asked again the next time
      }
      news = true;
    }
    batch = [];
  };
  for (const game of games) {
    const list = await ask(game.appid);
    if (!list || (!only && !again && known[game.appid] === list.length)) continue;
    batch.push({
      title: game.title,
      steam: game.appid,
      reached: list.map((one) => [one.strID, (one.rtUnlocked || 0) * 1000]),
    });
    if (batch.length >= 6) await flush();
  }
  await flush();
  if (news) await loadTrophies();
}

/** At the start, and whenever Steam says one was unlocked. */
export function startSteamTrophies(): () => void {
  const first = setTimeout(() => steamTrophies(), 15000);
  let again: ReturnType<typeof setTimeout> | undefined;
  let watch: { unregister?: () => void } | undefined;
  try {
    watch = (window as any).SteamClient.Apps.RegisterForAchievementChanges(() => {
      // several come at once
      clearTimeout(again);
      again = setTimeout(() => steamTrophies(), 5000);
    });
  } catch {
    // not in this Steam: the next start finds them
  }
  return () => {
    clearTimeout(first);
    clearTimeout(again);
    watch?.unregister?.();
  };
}
