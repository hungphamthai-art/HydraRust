import { Router } from "@decky/ui";

import { callable } from "./calls";
import { NOT_GAMES, REMOTE_NAME, notify } from "./data";
import { playShortcut, shortcut } from "./install";
import { shortcutOf } from "./kit";
import { note } from "./recorder";

/** The PC that is paired in Moonlight: one press from "asleep" to a picture.
 * It goes on when the menu is closed. Moonlight does the streaming. */

export type Way = "lan" | "tailscale";
export interface Wish {
  way?: "auto" | Way;
  profile?: "picture" | "even" | "fast" | "saving" | "own";
  /** The kind of picture by Tailscale; without it the same. */
  away?: "" | "picture" | "even" | "fast" | "saving";
  size?: string;
  fps?: number;
  bitrate?: number;
  adaptive?: boolean;
  codec?: string;
  /** The PC keeps its wide screen as it is. */
  wide?: boolean;
  audio?: "here" | "pc";
  overlay?: boolean;
}
export interface PcApp {
  id: number;
  name: string;
}
export interface Pc {
  uuid: string;
  name: string;
  paired: boolean;
  apps: PcApp[];
  appsMs: number;
  canWake: boolean;
  tail: { online: boolean } | null;
  ways: Way[];
  wish: Wish;
  games: Record<string, Wish>;
  recent: number[];
  woke: { lan?: { atMs: number; seconds: number } };
  seen: { atMs?: number; way?: Way };
}
export interface Last {
  atMs?: number;
  picture?: boolean;
  sound?: boolean;
  way?: Way | "internet";
  fps?: number;
  shown?: number;
  lost?: number;
  jitter?: number;
  network?: number;
  decode?: number;
  size?: string;
  codec?: string;
  fault?: string;
}
export interface RemoteState {
  client: "flatpak" | "system" | "appimage" | "bundled" | null;
  tailscale: boolean | null;
  hosts: Pc[];
  last: Last;
  error?: string;
}
export interface Look {
  error?: string;
  online?: boolean;
  way?: Way;
  ms?: number;
  busy?: boolean;
  app?: number;
  running?: string;
  proven?: boolean;
  relay?: string;
  direct?: boolean;
  /** By an address that Moonlight doesn't know. */
  unknown?: boolean;
  /** Tailscale says the PC is on. */
  tail?: boolean;
  tried?: { way: Way; why: "silent" | "other" | "false" }[];
  atMs?: number;
}
interface Ready {
  error?: string;
  program?: string;
  name?: string;
  running?: string;
  way?: Way;
}

const getState = callable<[], RemoteState>("remote_state");
const lookAt = callable<[uuid: string], Look>("remote_look");
const askApps = callable<[uuid: string], { error?: string; apps?: PcApp[] }>("remote_refresh");
const wakeUp = callable<[uuid: string], { sent?: number; error?: string }>("remote_wake");
const didWake = callable<[uuid: string, seconds: number], unknown>("remote_woke");
const choose = callable<[uuid: string, wish: Wish, app: number | null], { error?: string }>("remote_choose");
const prepare = callable<[uuid: string, app: number, add: boolean], Ready>("remote_prepare");
const prepareQuit = callable<[uuid: string], Ready>("remote_quit");
const prepareOpen = callable<[], Ready>("remote_open");
const getLast = callable<[], Last>("remote_last");

export const WAY: Record<string, string> = { lan: "LAN", tailscale: "Tailscale", internet: "Internet" };
const WHY: Record<string, string> = {
  "no-mac": "Moonlight chưa lưu địa chỉ card mạng của PC nên chưa bật từ xa được. Kết nối thành công một lần khi PC đang bật là có.",
  "not-home": "Cần thiết bị đánh thức tại nhà: GPD đang không cùng mạng với PC. PC đang bật thì vẫn chơi được.",
  "not-sent": "Mạng không cho gửi lệnh bật máy.",
  silent: "Chưa nhận phản hồi từ PC.",
  "no-app": "Mục này không còn trong Sunshine. Bấm Làm mới danh sách.",
  "no-pc": "PC này không còn trong Moonlight.",
  "no-client": "Chưa thấy Moonlight trên máy này.",
  "has-address": "Moonlight chưa biết địa chỉ Tailscale của PC này, và đang giữ một địa chỉ bạn tự nhập. Mở Moonlight, thêm PC bằng địa chỉ Tailscale một lần.",
  list: "Moonlight chưa lấy được danh sách. Thử lại khi PC đang bật.",
};
export const reason = (code?: string) => WHY[code ?? ""] ?? `Chưa làm được (${code})`;

// ---- what is known

export type Step = "look" | "wake" | "wait" | "sunshine" | "ready" | "start" | "picture" | "quit" | "again";
export interface Job {
  uuid: string;
  app: number;
  name: string;
  step: Step;
  sinceMs: number;
  stop?: boolean;
}
export interface End {
  good: boolean;
  text: string;
  /** The step that is tried again. */
  again?: () => void;
}
export const remote: { state?: RemoteState; looks: Record<string, Look>; job?: Job; end?: End; streaming?: { uuid: string; app: number; name: string; sinceMs: number; picture: boolean } } = { looks: {} };
const watchers = new Set<() => void>();
export const watchRemote = (own: () => void) => {
  watchers.add(own);
  return () => void watchers.delete(own);
};
const tell = () => watchers.forEach((one) => one());
export const tellRemote = tell;
const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
export const pcOf = (uuid: string) => remote.state?.hosts.find((one) => one.uuid === uuid);

export async function loadRemote(): Promise<void> {
  const answer = await getState().catch((error) => ({ error: String(error) }) as RemoteState);
  if (!Array.isArray(answer?.hosts)) remote.state = { client: null, tailscale: null, hosts: [], last: {}, error: answer?.error || "missing-hosts" };
  else remote.state = answer;
  tell();
}
export async function check(uuid: string): Promise<Look> {
  const answer = await lookAt(uuid).catch((error) => ({ error: String(error) }) as Look);
  remote.looks[uuid] = { ...answer, atMs: Date.now() };
  tell();
  return answer;
}
export async function refreshApps(uuid: string): Promise<void> {
  const answer = await askApps(uuid).catch((error) => ({ error: String(error) }) as { error?: string });
  remote.end = answer.error ? { good: false, text: reason(answer.error) } : { good: true, text: "Đã cập nhật danh sách từ PC." };
  await loadRemote();
}
/** `app`: only for this one. */
export async function setWish(uuid: string, wish: Wish, app?: number): Promise<void> {
  await choose(uuid, wish, app ?? null).catch(() => undefined);
  await loadRemote();
}

// ---- Steam

/** What Steam runs now. */
export const runs = (): { appid: number; display_name?: string }[] => (window as any).SteamUIStore?.RunningApps ?? (Router as any)?.RunningApps ?? [];
/** Whether Steam still runs our Moonlight. */
export function streams(): boolean {
  const id = shortcutOf(REMOTE_NAME);
  return !!id && runs().some((one) => one.appid >>> 0 === id >>> 0);
}
const plays = (): boolean => runs().some((one) => !NOT_GAMES.includes(one.display_name ?? ""));

async function launch(program: string): Promise<void> {
  const id = await shortcut(REMOTE_NAME, program);
  playShortcut(id);
}

/** Ends the picture; on the PC all goes on. */
let meant = false;
export function cut(): void {
  const id = shortcutOf(REMOTE_NAME);
  if (!id) return;
  meant = true;
  if (remote.job) remote.job.stop = true;
  const long = ((BigInt(id >>> 0) << 32n) | 0x02000000n).toString();
  (window as any).SteamClient?.Apps?.TerminateApp?.(long, false);
}

// ---- one press

/** What the app on the PC does before every picture; see pc.ts. */
let before: ((uuid: string) => Promise<undefined>) | undefined;
export const setBefore = (own: (uuid: string) => Promise<undefined>) => void (before = own);

export type Asked = "busy" | "new-address";
/** The page's own question; what it returns is done. */
let question: (what: Asked, pc: Pc, app: PcApp, running: string) => void = () => undefined;
export const setQuestion = (own: typeof question) => void (question = own);

const over = (good: boolean, text: string, again?: () => void) => {
  const job = remote.job;
  remote.end = { good, text, again };
  remote.job = undefined;
  note("remote", { step: job?.step, good, text });
  tell();
};
const step = (job: Job, now: Step) => {
  job.step = now;
  tell();
};

/** How long a PC is waited for, and when the packet is sent again. */
const PATIENCE = 150_000;
const SEND = [0, 20_000, 60_000];

/** PC asleep, awake or playing: until its picture is here. A second press
 * while it works does nothing. */
export async function play(uuid: string, app: PcApp, more: { add?: boolean; quit?: boolean; again?: boolean; /** What is really played, when that is only the way to it. */ title?: string; /** Done when the PC is on, before the picture; a word stops it. */ first?: () => Promise<string | undefined> } = {}): Promise<void> {
  if (remote.job || streams()) return;
  const pc = pcOf(uuid);
  if (!pc) return;
  const job: Job = (remote.job = { uuid, app: app.id, name: more.title ?? app.name, step: "look", sinceMs: Date.now() });
  const retry = () => void play(uuid, app, more);
  remote.end = undefined;
  meant = false;
  tell();
  try {
    let found = await check(uuid);
    if (job.stop) return over(false, "Đã hủy.");
    if (!found.online) {
      if (found.tried?.some((one) => one.why === "false")) return over(false, "Máy trả lời không đúng chứng chỉ đã ghép nên không kết nối. Ghép lại trong Moonlight nếu bạn vừa cài lại Sunshine.");
      // on already, by Tailscale's word: only Sunshine is missing
      if (!found.tail) {
        step(job, "wake");
        const sent = await wakeUp(uuid).catch((error) => ({ error: String(error), sent: 0 }));
        if (sent.error) return over(false, `Chưa nhận phản hồi từ PC. ${reason(sent.error)}`, retry);
      }
      const began = Date.now();
      let sent = 1;
      step(job, found.tail ? "sunshine" : "wait");
      while (!found.online) {
        if (job.stop) return over(false, "Đã hủy. Lệnh bật máy đã gửi vẫn có thể có tác dụng.");
        if (Date.now() - began > PATIENCE) return over(false, found.tail ? "PC đã vào mạng nhưng Sunshine chưa trả lời. Xem PC có đang chờ đăng nhập không." : "Đã gửi lệnh bật máy, chưa nhận phản hồi sau 2 phút rưỡi.", retry);
        await wait(3500);
        if (!found.tail && sent < SEND.length && Date.now() - began > SEND[sent]) {
          sent++;
          await wakeUp(uuid).catch(() => undefined);
        }
        found = await check(uuid);
        step(job, found.tail ? "sunshine" : "wait");
      }
      if (sent) void didWake(uuid, (Date.now() - began) / 1000).catch(() => undefined);
    }
    if (job.stop) return over(false, "Đã hủy.");
    if (found.busy && found.app !== app.id) {
      if (!more.quit) {
        remote.job = undefined;
        tell();
        return question("busy", pc, app, found.running ?? "");
      }
      if (!(await quitNow(uuid, job))) return;
    }
    if (more.first ?? before) {
      step(job, "ready");
      const trouble = await (more.first ?? (() => before!(uuid)))();
      if (trouble) return over(false, trouble, retry);
      if (job.stop) return over(false, "Đã hủy.");
    }
    const ready = await prepare(uuid, app.id, !!more.add).catch((error) => ({ error: String(error) }) as Ready);
    if (ready.error === "busy" || ready.error === "new-address") {
      remote.job = undefined;
      tell();
      return question(ready.error, pc, app, ready.running ?? "");
    }
    if (ready.error || !ready.program) return over(false, reason(ready.error), retry);
    if (job.stop) return over(false, "Đã hủy.");
    step(job, "start");
    await launch(ready.program);
    remote.streaming = { uuid, app: app.id, name: job.name, sinceMs: Date.now(), picture: false };
    step(job, "picture");
    // Steam took it, Moonlight started, a picture came: three things
    for (let n = 0; n < 60; n++) {
      await wait(1000);
      const last = await getLast().catch(() => ({}) as Last);
      if (last.picture) {
        if (remote.streaming) remote.streaming.picture = true;
        void loadRemote();
        return over(true, `Đã có hình: ${job.name}${last.way ? `, qua ${WAY[last.way]}` : ""}.`);
      }
      if (last.fault) return over(false, `Moonlight báo: ${last.fault}`, retry);
      if (n > 12 && !streams()) return over(false, "Moonlight đã đóng trước khi có hình.", retry);
      if (job.stop) return over(false, "Đã hủy.");
    }
    over(false, "Đã gửi lệnh mở, chưa xác nhận được hình. Xem màn hình Moonlight.");
  } catch (error) {
    over(false, `Chưa mở được: ${error}`, retry);
  }
}

async function quitNow(uuid: string, job: Job): Promise<boolean> {
  step(job, "quit");
  const ready = await prepareQuit(uuid).catch((error) => ({ error: String(error) }) as Ready);
  if (ready.error || !ready.program) return over(false, reason(ready.error)), false;
  meant = true;
  await launch(ready.program);
  for (let n = 0; n < 30; n++) {
    await wait(2000);
    if (job.stop) return over(false, "Đã hủy. Lệnh thoát game đã gửi đi."), false;
    const found = await check(uuid);
    if (found.online && !found.busy) {
      for (let m = 0; m < 10 && streams(); m++) await wait(1000);
      meant = false;
      return true;
    }
  }
  over(false, "Đã gửi lệnh thoát, game trên PC vẫn chưa đóng.");
  return false;
}
/** Only after the user said yes. */
export async function quitGame(uuid: string): Promise<void> {
  if (remote.job) return;
  const job: Job = (remote.job = { uuid, app: 0, name: "", step: "quit", sinceMs: Date.now() });
  tell();
  if (await quitNow(uuid, job)) over(true, "Game trên PC đã thoát.");
}
export async function wakeOnly(uuid: string): Promise<void> {
  if (remote.job) return;
  const job: Job = (remote.job = { uuid, app: 0, name: "", step: "wake", sinceMs: Date.now() });
  remote.end = undefined;
  tell();
  const sent = await wakeUp(uuid).catch((error) => ({ error: String(error) }) as { error?: string });
  if (sent.error) return over(false, reason(sent.error));
  step(job, "wait");
  while (!job.stop && Date.now() - job.sinceMs < PATIENCE) {
    await wait(3500);
    if ((await check(uuid)).online) {
      void didWake(uuid, (Date.now() - job.sinceMs) / 1000).catch(() => undefined);
      return over(true, `PC đã trả lời sau ${Math.round((Date.now() - job.sinceMs) / 1000)} giây.`);
    }
  }
  over(false, job.stop ? "Đã hủy." : "Đã gửi lệnh bật máy, chưa nhận phản hồi sau 2 phút rưỡi.", () => void wakeOnly(uuid));
}
export async function openMoonlight(): Promise<void> {
  const ready = await prepareOpen().catch((error) => ({ error: String(error) }) as Ready);
  if (ready.error || !ready.program) return over(false, reason(ready.error));
  meant = true;
  await launch(ready.program);
}

/** The line went, not the user: the same session is looked for a few times,
 * each time after a longer while. */
const AFTER = [3000, 6000, 12_000, 24_000, 45_000];
async function mend(was: NonNullable<typeof remote.streaming>): Promise<void> {
  const pc = pcOf(was.uuid);
  const app = pc?.apps.find((one) => one.id === was.app);
  if (!app || remote.job) return;
  const job: Job = (remote.job = { uuid: was.uuid, app: was.app, name: was.name, step: "again", sinceMs: Date.now() });
  remote.end = undefined;
  tell();
  notify("warn", "Remote PC", `Mất kết nối. Game trên PC vẫn chạy, đang nối lại ${was.name}.`);
  const retry = () => void play(was.uuid, app);
  for (const ms of AFTER) {
    for (let at = 0; at < ms; at += 500) {
      await wait(500);
      if (job.stop) return over(false, "Đã hủy nối lại. Game trên PC vẫn chạy.", retry);
    }
    // another game was started here meanwhile: it isn't talked into
    if (plays()) return over(false, "Đã mất kết nối với PC. Game trên PC vẫn chạy.", retry);
    const found = await check(was.uuid);
    if (found.online && found.busy && found.app === was.app) {
      remote.job = undefined;
      return play(was.uuid, app, { again: true });
    }
    if (found.online && !found.busy) return over(false, "Game trên PC đã đóng nên không nối lại.");
  }
  over(false, "Chưa nối lại được sau 5 lần. Game trên PC vẫn được giữ.", retry);
}

export function startRemote(): () => void {
  let mended = 0;
  const watch = (window as any).SteamClient?.GameSessions?.RegisterForAppLifetimeNotifications?.((told: { unAppID: number; bRunning: boolean }) => {
    const id = shortcutOf(REMOTE_NAME);
    if (!id || told.bRunning || told.unAppID >>> 0 !== id >>> 0) return;
    const was = remote.streaming;
    remote.streaming = undefined;
    tell();
    setTimeout(async () => {
      const last = await getLast().catch(() => ({}) as Last);
      void loadRemote();
      if (!was?.picture || meant || remote.job) return;
      if (last.fault?.startsWith("lost") && Date.now() - mended > 60_000) {
        mended = Date.now();
        void mend(was);
      } else if (!last.fault) remote.end = { good: true, text: "Đã ngắt stream. Game trên PC vẫn được giữ." };
      tell();
    }, 1200);
  });
  return () => {
    watch?.unregister?.();
    if (remote.job) remote.job.stop = true;
  };
}
