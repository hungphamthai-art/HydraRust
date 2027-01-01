import { callable } from "./calls";
import { stamp } from "./evidence";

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

const accounts = callable<[],{accounts?:{id:number;current:boolean;mine:boolean}[]}>("steam_accounts");
const fingerprints = new Map<string,string>();
async function owner() {
  const response = await accounts().catch(()=>undefined);
  const current = response?.accounts?.filter(one=>one.current) ?? [];
  return current.length===1 && current[0].mine ? current[0].id : undefined;
}
function reached(list:One[]):[string,number][] {
  return [...new Map(list.filter(t=>t.bAchieved===true && typeof t.strID==="string" && t.strID.trim())
    .map(t=>[t.strID,Number.isFinite(t.rtUnlocked) && t.rtUnlocked>0 ? t.rtUnlocked*1000 : 0] as const)).entries()];
}
export async function refreshSteam(appid:number) {
  const id = await owner();
  if (!id) return "Hãy kiểm tra tài khoản trong Cài đặt";
  const game = steamsOwn().find(g=>g.appid===appid);
  const list = game && await ask(appid);
  if(!game || !list) return "Steam chưa trả dữ liệu";
  if(await owner()!==id) return "Tài khoản đã đổi, bỏ qua kết quả";
  const answer=await send([{steam:appid,title:game.title,reached:reached(list)}]);
  return answer.error ? "Chưa lưu được kết quả Steam" : "";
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
type Told = (title: string, done: number, total: number) => void;
export function steamTrophies(only?: number, again = false, told?: Told): Promise<void> {
  const last = going ?? Promise.resolve();
  const now = last.then(() => take(only, again, told)).catch(() => undefined);
  going = now;
  return now;
}

async function take(only?: number, again = false, told?: Told): Promise<void> {
  const account = await owner();
  if (!account) return;
  const games = steamsOwn().filter((game) => (only ? game.appid === only : game.minutes > 0));
  let batch: FromSteam[] = [];
  let news = false;
  const flush = async () => {
    if (!batch.length) return;
    if (await owner() !== account) { batch=[]; return; }
    const answer = await send(batch).catch(() => ({ error: "?", count: 0 }));
    if (!answer.error) {
      for (const game of batch) fingerprints.set(account+":"+game.steam, stamp(game.reached));
      news = true;
    }
    batch = [];
  };
  for (const [at, game] of games.entries()) {
    told?.(game.title, at, games.length);
    const list = await ask(game.appid);
    if (!list || (!only && !again && fingerprints.get(account+":"+game.appid) === stamp(reached(list)))) continue;
    batch.push({
      title: game.title,
      steam: game.appid,
      reached: reached(list),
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
      again = setTimeout(() => steamTrophies(), 1300);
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
