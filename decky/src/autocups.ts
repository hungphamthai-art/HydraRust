import {addEventListener,removeEventListener} from "@decky/api";
import {steamTrophies} from "./steamtrophies";
import { loadSupport, loadTrophies, notify, state } from "./data";
import { ask } from "./install";
import { note } from "./recorder";
import { learnTrophies } from "./trophies";

/** Achievements are turned on by themselves, for every game that can write
 * them and only lacks the list: also for one that was just installed. A file
 * that is there is never written over, and nothing is done while a game runs. */

const EVERY = 10 * 60_000;
const AGAIN = 6 * 3600_000;
/** When a game was tried last: one without a list isn't asked for all day. */
const tried = new Map<number, number>();
let working = false;

/** `now`: the user asked for it. */
export async function turnAllOn(now = false): Promise<void> {
  if (working || state.playing) return;
  const due = Object.values(state.support).filter((one) => one.step === "off" && !state.settings.cupsOff?.includes(one.steam) && (now || Date.now() - (tried.get(one.steam) ?? 0) > AGAIN));
  if (!due.length) return;
  working = true;
  try {
    for (const one of due) {
      if(state.playing)return;
      tried.set(one.steam, Date.now());
      const known = state.trophies.some((game) => game.steam === one.steam && game.complete && game.total > 0);
      if (!known) await learnTrophies(one.title, one.steam).catch(() => undefined);
    }
    if (state.playing) return;
    const answer = await ask("record", { skip: state.settings.cupsOff ?? [] });
    await loadTrophies();
    await loadSupport();
    const on = (answer?.games ?? []).filter((one: { step: string }) => one.step === "on").map((one: { title: string }) => one.title);
    note("cups on", { due: due.map((one) => one.title), answer: (answer?.games ?? []).map((one: { title: string; step: string; why?: string }) => [one.title, one.step, one.why]) });
    if (on.length) notify("done", "Đã tự bật ghi cúp", on.length > 3 ? `${on.slice(0, 3).join(", ")} và ${on.length - 3} game khác` : on.join(", "),undefined,false);
  } catch (error) {
    note("cups on", { error: String(error) });
  } finally {
    working = false;
  }
}

export function startCups(): () => void {
  const look = () => void loadSupport().then(() => turnAllOn(), () => undefined);
  let timerAfter:ReturnType<typeof setTimeout>;
  const closed=addEventListener<[{step:string;steam?:number}]>("game",game=>{
    if(game.step!=="closed")return;
    clearTimeout(timerAfter);
    timerAfter=setTimeout(async()=>{
      if(state.playing)return;
      if(game.steam&&!state.settings.cupsOff?.includes(game.steam))await steamTrophies(game.steam);
      await loadTrophies().catch(()=>undefined);
      if(!state.playing)look();
    },6500);
  });
  const first = setTimeout(look, 25_000);
  const timer = setInterval(look, EVERY);
  return () => {
    removeEventListener("game",closed);clearTimeout(timerAfter);
    clearTimeout(first);
    clearInterval(timer);
  };
}
