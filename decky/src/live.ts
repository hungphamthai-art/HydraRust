
import { callable } from "./calls";
import { loadSupport } from "./data";
import { details, editOptions } from "./launchOptions";
import { getSettings, watchers } from "./play";
import { shortcuts } from "./steamtime";

/** Read Dead and GTA tell their achievements to nobody. For a copy the user
 * added by hand Steam starts a small program with it that listens. Only the
 * start options in Steam change: no file of the game does. */

const find = callable<
  [games: { app: number; program: string }[]],
  { play?: string; apps?: number[]; error?: string }
>("live_games");
const keep = callable<[programs: string[]], void>("live_kept");
const steam = () => (window as any).SteamClient?.Apps;
const REST = "%command%";

/** The program a shortcut starts; "" when Steam doesn't say. */
export const shortcutExe = async (app: number): Promise<string> =>
  ((await details(app))?.strShortcutExe ?? "").trim().replace(/^"|"$/g, "");

/** `before` with the listener in it, or without. Pure, so that it can be
 * checked: what the user wrote there stays. */
export function withPlay(before: string, play: string, on: boolean): string {
  const word = `"${play}" ${REST}`;
  const clean = before.split(`"${play}" `).join("");
  if (!on) return clean.trim() === REST ? "" : clean;
  if (clean.includes(REST)) return clean.replace(REST, word);
  return `${word} ${clean}`.trim();
}

let going = false;
export async function catchLive(): Promise<void> {
  if (going || !steam()?.RegisterForAppDetails) return;
  going = true;
  try {
    const on = (await getSettings().catch(() => undefined))?.live;
    if(typeof on!=="boolean")return;
    const known = new Map<number, { strShortcutExe?: string }>();
    for (const app of shortcuts()) {
      const found = await details(app.appid);
      if (found?.strShortcutExe) known.set(app.appid, found);
    }
    const programs = [...known].map(([app, one]) => ({ app, program: (one.strShortcutExe ?? "").replace(/^"|"$/g, "") }));
    const answer = await find(programs);
    if (!answer.play) return;
    for (const app of answer.apps ?? []) {
      await editOptions(app, (before) => withPlay(before, answer.play!, on));
    }
    await keep(on ? programs.filter((one) => answer.apps?.includes(one.app)).map((one) => one.program) : []);
    await loadSupport();
  } catch (error) {
    console.warn("[Game Hub] live achievements", error);
  } finally {
    going = false;
  }
}

/** After the start, and when the user turns it on or off. */
export function startLive(): () => void {
  let last: boolean | undefined;

  const first = setTimeout(catchLive, 25000);
  const changed = ({ live }: { live?: boolean }) => {
    if (last !== live && typeof live==="boolean") catchLive();
    last = live;
  };
  watchers.add(changed);
  return () => {
    clearTimeout(first);
    watchers.delete(changed);
  };
}
