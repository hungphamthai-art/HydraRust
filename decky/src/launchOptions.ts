/** Steam's launch options, written from one place. Several parts of Game Hub
 * change them: one after the other for each game, each on what is there then,
 * and read again afterwards. What Steam hasn't told yet is never taken for an
 * empty line. */

interface Details {
  strLaunchOptions?: string;
  strShortcutExe?: string;
}
const apps = () => (globalThis as any).window?.SteamClient?.Apps;
const kept = (app: number): Details | undefined => (globalThis as any).window?.appDetailsStore?.GetAppDetails?.(app) ?? undefined;
/** A game the user added by hand. */
export const isShortcut = (app: number) => app >>> 0 >= 0x80000000;
const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

/** What Steam knows of a game; it answers when it has read it. */
export function details(app: number, patience = 4000): Promise<Details | undefined> {
  return new Promise((done) => {
    let watch: { unregister?: () => void } | undefined;
    let ended = false;
    const end = (found?: Details) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      setTimeout(() => watch?.unregister?.(), 0);
      done(found);
    };
    const timer = setTimeout(() => end(kept(app)), patience);
    try {
      watch = apps().RegisterForAppDetails(app, (found: Details) => found && end(found));
    } catch {
      end(kept(app));
    }
  });
}

/** undefined: Steam doesn't say, also after a while. */
export async function readOptions(app: number, tries = 3): Promise<string | undefined> {
  for (let turn = 0; turn < tries; turn++) {
    const found = await details(app);
    if (typeof found?.strLaunchOptions === "string") return found.strLaunchOptions;
    // there, and Steam leaves an empty one out
    if (found && "strShortcutExe" in found) return "";
    if (turn + 1 < tries) await wait(400);
  }
  return undefined;
}

export type Edited =
  | { ok: true; before: string; after: string }
  /** Nothing was written, or Steam says something else than what was. */
  | { ok: false; why: "unknown" | "no-setter" | "not-kept"; before?: string; after?: string };

/** Whether Steam says so by now. What its page keeps is only as new as the last
 * time a page asked, so that alone never means "no": Steam itself is asked,
 * again and again, until it says the new line or the time is over. */
export async function holds(app: number, wanted: string, patience = 9000): Promise<boolean> {
  const until = Date.now() + patience;
  const is = (one?: Details) => !!one && (one.strLaunchOptions ?? "") === wanted;
  if (is(kept(app))) return true;
  return new Promise((done) => {
    let ended = false;
    let watch: { unregister?: () => void } | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const leave = (one?: { unregister?: () => void }) => {
      try {
        one?.unregister?.();
      } catch {
        // it was gone already
      }
    };
    const end = (answer: boolean) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      setTimeout(() => leave(watch), 0);
      done(answer);
    };
    const look = () => {
      if (ended) return;
      if (is(kept(app))) return end(true);
      if (Date.now() >= until) return end(false);
      const before = watch;
      try {
        // each new asking gets an answer of now, and hears of later ones
        watch = apps().RegisterForAppDetails(app, (found: Details) => is(found) && end(true));
      } catch {
        watch = undefined;
      }
      leave(before);
      timer = setTimeout(look, 400);
    };
    look();
  });
}

const lines = new Map<number, Promise<unknown>>();
/** `make` gets what is there and says what is to be; undefined: leave it. */
export function editOptions(app: number, make: (before: string) => string | undefined): Promise<Edited> {
  const id = app >>> 0;
  const work = async (): Promise<Edited> => {
    const before = await readOptions(id);
    if (before === undefined) return { ok: false, why: "unknown" };
    const after = make(before);
    if (after === undefined || after === before) return { ok: true, before, after: before };
    const { SetAppLaunchOptions: own, SetShortcutLaunchOptions: short } = apps() ?? {};
    const setters = (isShortcut(id) ? [short, own] : [own]).filter((one) => typeof one === "function");
    if (!setters.length) return { ok: false, why: "no-setter", before, after };
    for (const set of setters) {
      await set.call(apps(), id, after);
      if (await holds(id, after, setters.length > 1 && set === setters[0] ? 5000 : 9000)) return { ok: true, before, after };
    }
    return { ok: false, why: "not-kept", before, after };
  };
  const mine = (lines.get(id) ?? Promise.resolve()).then(work, work);
  lines.set(id, mine);
  const over = () => void (lines.get(id) === mine && lines.delete(id));
  mine.then(over, over);
  return mine;
}
export const writeOptions = (app: number, options: string) => editOptions(app, () => options);
