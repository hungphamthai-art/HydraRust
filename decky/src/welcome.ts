import { games, loadSaves, notify, playedMs, state } from "./data";
import type { Popup, Whole } from "./data";
import { installs } from "./runtimes";
import { getFinding } from "./shared";
import type { Playing } from "./shared";

/** What is said when a game has started: that its save is known and in step,
 * and how far its achievements are. It waits until the game's own first
 * pictures are over, or nobody would see it. */

const AFTER_MS = 9000;

/** The state of the save in a few words. Pure, so that it can be checked. */
export function greet(game: Whole | undefined, now: Playing | null, connected: boolean): Pick<Popup, "kind" | "sort" | "text"> {
  const say = (sort: Popup["sort"], text: string, kind: Popup["kind"] = "save") => ({ kind, sort, text });
  switch (now?.step) {
    case "ready":
    case "written":
      return now.synced && now.step === "ready" ? say("ready", "Đã nhận diện save") : say("ready", connected ? "Đã nhận diện save" : "Đã nhận diện save trên máy");
    case "found":
      return say("ready", "Đã nhận diện save");
    case "fresh":
      return say("restore", "Có save trên Google Drive", "warn");
    case "needs-you":
      return say("conflict", "Save cần được xác nhận", "warn");
    case "searching":
      return say("watch", "Đang nhận diện save");
    case "missing":
      return say("warn", "Chưa nhận diện được save", "warn");
  }
  const save = game?.save;
  if (save?.status === "conflict") return say("conflict", "Save có hai phiên bản", "warn");
  if (save?.message === "steam-cloud") return say("ready", "Steam Cloud giữ save");
  if (save?.localFiles) return say("ready", "Đang kiểm tra vị trí save");
  if (game?.steams && !game.shortcut) return say("ready", "Đang theo dõi thành tựu");
  return say("watch", "Đang nhận diện save");
}

export function startWelcome(): () => void {
  const timers = new Map<number, ReturnType<typeof setTimeout>>();
  const watch = (window as any).SteamClient?.GameSessions?.RegisterForAppLifetimeNotifications?.((note: { unAppID: number; bRunning: boolean }) => {
    const id = note.unAppID >>> 0;
    clearTimeout(timers.get(id));
    timers.delete(id);
    if (!note.bRunning || installs(id)) return;
    // Refresh cached paths without writing into a game that Steam already started.
    void loadSaves().catch(()=>undefined);
    timers.set(
      id,
      setTimeout(async () => {
        const current = timers.get(id);
        const f = await getFinding().catch(()=>undefined);
        if (!current || current !== timers.get(id)) return;
        timers.delete(id);
        if (f?.learning) return;

        const game = games().find((one) => (one.shortcut !== undefined && one.shortcut >>> 0 === id) || one.steams?.appid === id);
        const now = state.playing && ((state.playing.shortcut||state.playing.steam||0)>>>0)===id ? state.playing : null;
        const save=game?.save;
        const risk=save && !now && ["local-missing","cloud-newer","conflict","blocked"].includes(save.status);
        if(!risk && state.settings.tellOpen !== true)return;
        if (!game && !now) return;
        const title = game?.title ?? now!.title;
        const own = game?.trophies;
        const words = risk?{kind:"warn" as const,sort:"warn" as const,text:"Kiểm tra save trước khi chơi tiếp"}:greet(game, now, !!state.about?.connected);
        const hours = game ? Math.floor(playedMs(game) / 3600000) : 0;
        notify(words.kind, title, `${words.text}.`, title, {
          ...words,
          title,
          steam: game?.steam ?? now?.steam,
          more: [own?.complete ? `${own.unlocked}/${own.total} thành tựu` : "", hours ? `${hours} giờ chơi` : ""].filter(Boolean).join(", ") || undefined,
        });
      }, AFTER_MS),
    );
  });
  return () => {
    timers.forEach((one) => clearTimeout(one));
    watch?.unregister?.();
  };
}
