import { Navigation, QuickAccessTab } from "@decky/ui";

import { games, state } from "./data";
import type { Whole } from "./data";
import { callable } from "./calls";
import { inspect } from "./diagnose";
import { checkGraphics } from "./graphics";
import { saveShort } from "./modern";
import { start } from "./parts";
import { check, fault, note, onPage, recording, stopRecording } from "./recorder";
import { looks } from "./recordpage";
import { supportOf } from "./support";

/** The test of the whole app: what can be tried without changing anything of
 * the user's. A game is opened by it, and never closed: only the user does
 * that, or what wasn't saved would be lost. */

const health = callable<[], { checks: { name: string; good: boolean; text: string }[] }>("record_health");

/** Every game on the device, one after the other: its program, its save, its
 * achievements. What is known of each goes into the report. */
export async function checkGames(tell: (text: string) => void, gone: () => boolean): Promise<object[]> {
  const list = games().filter((one) => one.installed || one.shortcut).slice(0, 60);
  const reports: object[] = [];
  onPage("từng game");
  const until = Date.now() + 150_000;
  let bad = 0;
  for (const [n, game] of list.entries()) {
    if (gone() || Date.now() > until) break;
    tell(`Đang xem game ${n + 1}/${list.length}`);
    const found = await inspect(game, () => undefined, gone).catch((error) => ({ lines: [], report: { title: game.title }, failed: [String(error)] }));
    reports.push({ ...found.report, missing: game.missing, places: game.save?.places });
    const wrong = found.lines.filter((one) => one.mark === "bad" && ["File chạy", "Save", "Đồng bộ", "Trong Steam"].includes(one.name) && !(one.name === "Đồng bộ" && !state.about?.connected));
    if (wrong.length || found.failed.length) {
      bad++;
      fault(`game ${game.key}`, `${game.title}: ${[...wrong.map((one) => `${one.name.toLowerCase()}, ${one.text.toLowerCase()}`), ...found.failed].join("; ")}`.slice(0, 200));
    }
  }
  check("Từng game trên máy", !bad && reports.length === list.length, `${reports.length}/${list.length} game đã xem, ${bad} game có vấn đề`);
  const words = state.outcome;
  note("saves", { lastSyncMs: words.lastSyncMs, error: words.error, offline: words.offline, games: (words.games ?? []).map((one) => ({ title: one.title, status: one.status, files: one.localFiles, places: one.places })), missing: words.withoutSaves, unknown: (words.unknown ?? []).slice(0, 40) });
  return reports;
}

export async function checkParts(game?: Whole): Promise<void> {
  check("Thư viện", games().length > 0, `${games().length} game, ${games().filter((one) => one.installed).length} đã cài`);
  check("Google Drive", !!state.about?.connected, state.about?.connected ? "Đã kết nối" : "Chưa kết nối");
  const own = await health().catch((error) => ({ checks: [{ name: "Phần nền", good: false, text: String(error) }] }));
  for (const one of own.checks) check(one.name, one.good, one.text);
  if (!game) return;
  const save = game.save;
  const words = saveShort(game).text;
  check(`Save của ${game.title}`, !!save?.localFiles && save.status !== "conflict", save?.localFiles ? words : `${words}, không thấy file save trên máy`);
  const cups = supportOf(game, state.support);
  check(`Thành tựu của ${game.title}`, !!game.trophies || !!cups, game.trophies ? `${game.trophies.unlocked}/${game.trophies.total}${cups ? `, ${cups.short.replace("Thành tựu: ", "")}` : ""}` : (cups?.short ?? "Chưa có danh sách"));
  for (const one of await checkGraphics(game)) check(one.name, one.good, one.text);
}

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
let timer: ReturnType<typeof setTimeout> | undefined;
/** Opens the game; what follows is told by `gameStep`. */
export function openGame(game: Whole): void {
  recording.test = { app: game.shortcut ?? game.steams!.appid, title: game.title, step: "opening" };
  note("test opens a game", { title: game.title });
  start(game);
  Navigation.CloseSideMenus?.();
  clearTimeout(timer);
  timer = setTimeout(() => {
    if (recording.test?.step !== "opening") return;
    check("Mở game", false, `${game.title} chưa chạy sau 2 phút`);
    fault("game-not-open", `${game.title}: bấm Chơi mà game không chạy`);
    void stopRecording(looks());
  }, 120_000);
}
/** Whatever is heard of a game while the test waits for it. */
export async function gameStep(title: string, closed: boolean, over: () => Promise<void>): Promise<void> {
  const test = recording.test;
  if (!recording.on || !test || test.title !== title) return;
  if (!closed && test.step === "opening") {
    test.step = "playing";
    clearTimeout(timer);
    check("Mở game", true, `${title} đã chạy`);
    // the game's own first pictures, and what is said of the save over them
    await wait(28_000);
    if (recording.test !== test || test.step !== "playing") return;
    Navigation.OpenQuickAccessMenu(QuickAccessTab.Decky);
    await wait(9000);
    if (recording.test === test && test.step === "playing") Navigation.CloseSideMenus?.();
  } else if (closed && test.step !== "closed") {
    test.step = "closed";
    // the save goes out, and what ran is looked up
    await wait(25_000);
    await over();
    await stopRecording(looks());
  }
}
/** How the save of the game went, after it was closed. */
export function saveStep(title: string, status: string): void {
  if (recording.test?.title !== title) return;
  const words: Record<string, string> = { synced: "Đã sao lưu", unchanged: "Không có gì mới", conflict: "Có hai phiên bản", offline: "Mất mạng", failed: "Bị lỗi", "no-save": "Không thấy save", "not-ours": "Steam Cloud giữ" };
  check("Sao lưu save khi thoát game", ["synced", "unchanged", "not-ours"].includes(status), words[status] ?? status);
}
export const stopCheckup = (): void => clearTimeout(timer);
