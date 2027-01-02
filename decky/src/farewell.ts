import { addEventListener, removeEventListener } from "@decky/api";

import type { Finished, Job } from "./contracts";
import { find, games, state, tellNow } from "./data";
import type { Whole } from "./data";
import { Sessions, endOf } from "./sessions";
import type { Waited } from "./sessions";
import { installs } from "./runtimes";
import type { Playing } from "./shared";
import { plain } from "./steamtime";

/** What is said when a game was closed: that its save is on its way, and how
 * that ended. Without it nobody knows whether the device may be put away.
 *
 * Every time a game runs is told apart. The end of one is only what the
 * program says of that very time: never what is missing in a list, and never
 * what was sent of another game. */

/** Steam's own page comes back first. */
const AFTER_MS = 1800;
/** Another sync, or a slow network, may hold it up for so long. */
const PATIENCE_MS = 4 * 60_000;

/** Whether there is a save to speak of. Pure, so that it can be checked. */
export function hasSave(game: Whole | undefined, last: Playing | null): boolean {
  if (game?.save?.message === "steam-cloud" || game?.save?.status === "ignored") return false;
  if (last && ["ready", "written", "found"].includes(last.step)) return true;
  return !!game?.save && game.save.localFiles > 0;
}

/** Games whose end was said here just now: nobody else says it too. */
const said = new Map<string, number>();
export const saidHere = (title: string) => Date.now() - (said.get(plain(title)) ?? 0) < 60_000;

export function startFarewell(): () => void {
  let last: Playing | null = null;
  const sessions = new Sessions();
  const timers = new Map<Waited, ReturnType<typeof setTimeout>[]>();
  const stop = (one: Waited) => {
    timers.get(one)?.forEach(clearTimeout);
    timers.delete(one);
  };
  const steamOf = (title: string) => find(plain(title))?.steam;
  const begin = (one: Waited | undefined, game: Whole | undefined) => {
    if (!one) return;
    if (!state.about?.connected || state.about.auto === false || !hasSave(game, last)) return sessions.forget(one);
    const { title } = one;
    timers.set(one, [
      setTimeout(() => state.about?.auto !== false && sessions.waits(one) && tellNow({ kind: "save", sort: "sync", title, text: "Đang sao lưu tiến trình", more: "Chờ xong rồi hãy tắt máy", game: title, steam: steamOf(title) }), AFTER_MS),
      setTimeout(() => {
        if (state.about?.auto !== false && sessions.late(one)) tellNow({ kind: "warn", sort: "warn", title, text: "Chưa xác nhận sao lưu", more: "Vẫn đang chạy nền", game: title, steam: steamOf(title) });
      }, PATIENCE_MS),
    ]);
  };
  const heard = addEventListener<[Playing]>("game", (now) => {
    if (now.shortcut && installs(now.shortcut)) return;
    if (now.step !== "closed") {
      last = now;
      return;
    }
    if (now.session) begin(sessions.closed(now.session, now.title, now.shortcut), find(plain(now.title)));
    last = null;
  });
  const started = addEventListener<[Job]>("job", (job) => sessions.started(job));
  const finished = addEventListener<[Finished]>("finished", (done) => {
    const one = sessions.finished(done);
    if (!one) return;
    stop(one);
    const end = endOf(done);
    if (!end || state.about?.auto === false) return;
    said.set(plain(done.title), Date.now());
    if(done.status==="unchanged"&&done.verifiedRemote)return;
    tellNow({ ...end, title: done.title, game: done.title, steam: done.steam ?? steamOf(done.title) });
  });
  // Steam knows some seconds earlier than the one that looks at programs
  const watch = (window as any).SteamClient?.GameSessions?.RegisterForAppLifetimeNotifications?.((note: { unAppID: number; bRunning: boolean }) => {
    const id = note.unAppID >>> 0;
    if (note.bRunning || installs(id)) return;
    const game = games().find((one) => (one.shortcut !== undefined && one.shortcut >>> 0 === id) || one.steams?.appid === id);
    if (game) begin(sessions.gone(last && last.shortcut && last.shortcut >>> 0 === id ? last.title : game.title, game.shortcut), game);
  });
  return () => {
    [...timers.keys()].forEach(stop);
    sessions.clear();
    removeEventListener("game", heard);
    removeEventListener("job", started);
    removeEventListener("finished", finished);
    watch?.unregister?.();
  };
}
