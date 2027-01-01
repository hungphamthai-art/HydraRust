import { callable } from "@decky/api";

import { rectOf } from "./rects";
import type { Place } from "./rects";

/** Writes down what happens while the user goes about, and what goes wrong in
 * it: a frame that moves, a button half hidden, a picture that doesn't come,
 * an installation or a save that fails. It knows no page and no other part of
 * Game Hub; they tell it. */

const shot = callable<[name: string], { kept: number; good?: boolean; full?: boolean; error?: string }>("record_shot");
const film = callable<[on: boolean], { on: boolean; frames?: number; screen?: boolean; why?: string }>("record_film");
const send = callable<[report: object], { file?: string; bytes?: number; pictures?: number; video?: number; screen?: boolean; sent?: boolean; error?: string }>("record_send");

export interface Fault {
  /** The same fault on the same page is counted, not written again. */
  code: string;
  text: string;
  page: string;
  times: number;
  atMs: number;
  more?: unknown;
}
interface Happening {
  ms: number;
  what: string;
  [more: string]: unknown;
}
export interface Check {
  name: string;
  good: boolean;
  text: string;
}
export interface Recording {
  on: boolean;
  startedMs: number;
  pictures: boolean;
  faults: Fault[];
  /** What was tried, and whether it went as it should. */
  checks: Check[];
  /** The test goes on in this game. */
  test?: { app: number; title: string; step: "opening" | "playing" | "closed" };
  /** What the last one came to. */
  end?: { good: boolean; text: string; faults: Fault[]; checks: Check[] };
  busy?: string;
  /** What the test found besides; goes into the report. */
  extra?: Record<string, unknown>;
  /** The whole screen is filmed; undefined: not known yet. */
  screen?: boolean;
}
export const recording: Recording = { on: false, startedMs: 0, pictures: true, faults: [], checks: [] };
let list: Happening[] = [];
let page = "";
let sizes: Record<string, unknown> = {};
const told = new Set<() => void>();
export function onRecording(run: () => void): () => void {
  told.add(run);
  return () => void told.delete(run);
}
const tell = () => told.forEach((run) => run());
const KEEP = "gamehub-recording";
/** A recording ends by itself: nobody forgets it for days. */
const LONGEST_MS = 45 * 60_000;
let kept: ReturnType<typeof setTimeout> | undefined;
function save(): void {
  if (kept || !recording.on) return;
  kept = setTimeout(() => {
    kept = undefined;
    if (!recording.on) return;
    try {
      localStorage.setItem(KEEP, JSON.stringify({ ...recording, end: undefined, list: list.slice(-1200), sizes }));
    } catch {
      // too much, or no room: it is still in memory
    }
  }, 2500);
}

/** Said by every part of Game Hub, always: the last of it is there when a
 * recording begins. */
export function note(what: string, more: Record<string, unknown> = {}): void {
  list.push({ ms: Date.now(), what, ...(page ? { page } : {}), ...more });
  const most = recording.on ? 4000 : 250;
  if (list.length > most) list = list.slice(-most + 50);
  save();
}
/** What went wrong lately, also while nothing was recorded. */
export function recentFaults(): Fault[] {
  const out = new Map<string, Fault>();
  for (const one of list) {
    if (one.what !== "FAULT") continue;
    const code = String(one.code ?? "");
    const where = String(one.page ?? "");
    const same = out.get(`${code}|${where}`);
    if (same) same.times++;
    else out.set(`${code}|${where}`, { code, text: String(one.text ?? ""), page: where, times: 1, atMs: one.ms, more: one.more });
  }
  return [...out.values()];
}
let shooting = 0;
let last = 0;
function picture(name: string): void {
  if (!recording.on || !recording.pictures || shooting > 1 || Date.now() - last < 900) return;
  last = Date.now();
  shooting++;
  shot(name).then((done) => note("picture", { of: name, ...(done?.good ? {} : { error: done?.error || (done?.full ? "full" : "none") }) }), () => undefined).finally(() => shooting--);
}
/** Something is wrong. The first time there is a picture of it. */
export function fault(code: string, text: string, more?: unknown): void {
  note("FAULT", { code, text, more });
  if (!recording.on) return;
  const same = recording.faults.find((one) => one.code === code && one.page === page);
  if (same) {
    same.times++;
  } else if (recording.faults.length < 120) {
    recording.faults.push({ code, text, page, times: 1, atMs: Date.now(), more });
    picture(`${page} ${code}`);
  }
  tell();
}
export function check(name: string, good: boolean, text: string): void {
  if (!recording.on) return;
  recording.checks = [...recording.checks.filter((one) => one.name !== name), { name, good, text }];
  note("check", { name, good, text });
  tell();
}
export function setBusy(text?: string): void {
  recording.busy = text;
  tell();
}
export function onPage(name: string): void {
  if (page === name) return;
  page = name;
  note("page");
}

// ---- where everything stands

const round = (box: Place) => [box.left, box.top, box.width, box.height].map((one) => Math.round(one * 10) / 10);
const wordsOf = (one: Element | null | undefined) => (one?.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40);
interface Parts {
  frame: HTMLElement;
  mid: HTMLElement;
}
/** Every box around the frame, up to the window: what Steam and Decky do to it. */
export function measure({ frame, mid }: Parts): object {
  const doc = frame.ownerDocument;
  const view = doc.defaultView!;
  const around: object[] = [];
  for (let one: HTMLElement | null = frame; one && around.length < 24; one = one.parentElement) {
    const style = view.getComputedStyle(one);
    around.push({
      is: `${one.tagName.toLowerCase()}.${String(one.className).slice(0, 80)}`, box: round(rectOf(one)), client: [one.clientWidth, one.clientHeight], scroll: [one.scrollTop, one.scrollHeight],
      overflow: style.overflowY, position: style.position, padding: style.padding, margin: style.margin, zoom: (style as any).zoom, transform: style.transform === "none" ? undefined : style.transform, shadow: style.boxShadow === "none" ? undefined : style.boxShadow.slice(0, 90),
    });
  }
  const title = doc.querySelector<HTMLElement>(".gh-title")?.parentElement;
  const look = title && view.getComputedStyle(title);
  const foot = frame.querySelector(".gh-foot");
  return {
    window: [view.innerWidth, view.innerHeight, view.devicePixelRatio], loose: frame.classList.contains("gh-loose"),
    title: title && { is: String(title.className).slice(0, 80), box: round(rectOf(title)), position: look!.position, shadow: look!.boxShadow.slice(0, 90), background: look!.background.slice(0, 90), before: view.getComputedStyle(title, "::after").content },
    foot: foot && round(rectOf(foot)), cells: [...frame.querySelectorAll(".gh-foot-sign")].map((one) => round(rectOf(one))),
    mid: { box: round(rectOf(mid)), scroll: [mid.scrollTop, mid.scrollHeight, mid.clientHeight] },
    main: (() => {
      const one = frame.querySelector<HTMLElement>(".gh-main");
      const style = one && view.getComputedStyle(one.querySelector("span") ?? one);
      return style ? { color: style.color, weight: style.fontWeight, font: style.fontFamily.slice(0, 60), size: style.fontSize } : undefined;
    })(),
    around,
  };
}

const still = ({ frame }: Parts): Record<string, number[]> => {
  const doc = frame.ownerDocument;
  const out: Record<string, number[]> = { frame: round(rectOf(frame)) };
  const foot = frame.querySelector(".gh-foot");
  const title = doc.querySelector(".gh-title");
  if (foot) out.foot = round(rectOf(foot));
  if (title) out.title = round(rectOf(title));
  frame.querySelectorAll(".gh-foot-sign").forEach((one, at) => (out[`sign${at + 1}`] = round(rectOf(one))));
  return out;
};
const NAMES: Record<string, string> = { frame: "Khung", foot: "Hàng dưới", title: "Tiêu đề", sign: "Icon hàng dưới" };
/** What moved between two looks; a dot more or less is rounding. */
export function moved(before: Record<string, number[]>, now: Record<string, number[]>): string[] {
  return Object.keys(now).filter((name) => before[name] && now[name].some((one, at) => Math.abs(one - before[name][at]) > 1.2));
}

/** What the user sees at rest: is anything cut, hidden or missing? */
export function look({ frame, mid }: Parts): void {
  const doc = frame.ownerDocument;
  const view = doc.defaultView!;
  if (doc.hidden) return;
  const outer = rectOf(mid);
  const foot = frame.querySelector<HTMLElement>(".gh-foot");
  const under = foot?.getBoundingClientRect();
  if (!under || under.height < 20 || under.bottom > view.innerHeight + 1) fault("foot-gone", "Hàng mục dưới bị khuất", { foot: under && round(under), window: view.innerHeight });
  const on = frame.querySelector<HTMLElement>(".gh-mid .gh-on, .gh-mid .gpfocus");
  if (on) {
    const box = rectOf(on);
    if (box.height < outer.height - 12 && (box.top < outer.top - 1.5 || box.bottom > outer.bottom + 1.5)) fault("focus-cut", "Nút đang chọn bị che một phần", { button: wordsOf(on), box: round(box), page: round(outer) });
    else {
      // what is drawn over it: Steam's title fades out into the page
      const at = doc.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
      if (at && mid.contains(at) && !on.contains(at) && !at.contains(on)) fault("focus-covered", "Nút đang chọn bị thứ khác đè lên", { button: wordsOf(on), by: `${at.tagName}.${String(at.className).slice(0, 60)}` });
    }
  }
  if (!on && !doc.querySelector(".gh-title .gh-on, .gh-title .gpfocus") && doc.querySelector(".gh-title")?.parentElement?.querySelector("button.gpfocus, button:focus") && mid.scrollTop > 2) fault("not-at-top", "Lên tới mũi tên mà trang chưa cuộn về đầu", { scrollTop: mid.scrollTop });
  const tabs = frame.querySelector(".gh-tabs");
  const ring = tabs?.querySelector(".gh-on, .gpfocus");
  if (ring && !ring.classList.contains("gh-tab-on")) note("ring on another tab", { ring: wordsOf(ring), chosen: wordsOf(tabs!.querySelector(".gh-tab-on")) });
  const seen = (box: Place) => box.width > 0 && box.bottom > outer.top + 2 && box.top < outer.bottom - 2;
  for (const one of frame.querySelectorAll("img")) {
    if (one.complete && !one.naturalWidth && one.getAttribute("src") && seen(rectOf(one))) fault("picture-gone", "Ảnh không hiện", { of: (one.currentSrc || one.src).split("?")[0].slice(0, 140), near: wordsOf(one.closest(".gh-press,.gh-row,.gh-box")) });
  }
  for (const one of frame.querySelectorAll("svg")) {
    const box = rectOf(one);
    if (box.width < 3 || box.height < 3) fault("icon-gone", "Icon không hiện", { near: wordsOf(one.closest(".gh-press,.gh-row,.gh-box")), box: round(box) });
  }
  const cut: string[] = [];
  for (const one of frame.querySelectorAll<HTMLElement>(".gh-mid div, .gh-mid span, .gh-title div")) {
    if (one.childElementCount || one.scrollWidth <= one.clientWidth + 1 || !one.clientWidth) continue;
    const box = rectOf(one);
    if ((seen(box) || one.closest(".gh-title")) && view.getComputedStyle(one).overflowX !== "visible") cut.push(wordsOf(one));
  }
  const short = doc.querySelector<HTMLElement>(".gh-title > div");
  if (short && short.scrollWidth > short.clientWidth + 1) fault("title-cut", "Tiêu đề bị cắt chữ", { title: wordsOf(short) });
  if (cut.length) note("words cut", { of: cut.slice(0, 12) });
}

const BUTTONS: Record<number, string> = { 1: "A", 2: "B", 3: "X", 4: "Y", 5: "LB", 6: "RB", 7: "LT", 8: "RT", 9: "UP", 10: "DOWN", 11: "LEFT", 12: "RIGHT" };
/** Follows one panel for as long as it is there. */
export function follow(parts: () => Parts | undefined): () => void {
  const first = parts();
  const doc = first?.frame.ownerDocument;
  const view = doc?.defaultView;
  if (!first || !doc || !view) return () => undefined;
  let base = still(first);
  let room = view.innerHeight;
  let until = 0;
  let frame = 0;
  let rest: ReturnType<typeof setTimeout> | undefined;
  let measured = "";
  const step = () => {
    frame = 0;
    const now = parts();
    if (!now || !now.frame.isConnected) return;
    const at = still(now);
    const names = moved(base, at);
    if (names.length) {
      const which = [...new Set(names.map((one) => NAMES[one.replace(/\d+$/, "")] ?? one))].join(", ");
      // another height of the panel is Steam's doing; it is told as well
      if (room !== view.innerHeight) note("room", { from: room, to: view.innerHeight });
      fault("moved", `${which} bị xê dịch`, Object.fromEntries(names.slice(0, 6).map((name) => [name, { from: base[name], to: at[name] }])));
      base = at;
      room = view.innerHeight;
    }
    if (Date.now() < until) frame = view.requestAnimationFrame(step);
  };
  const quiet = () => {
    const now = parts();
    if (!now || !recording.on) return;
    look(now);
    if (measured !== page) {
      measured = page;
      sizes[page] = measure(now);
      picture(page);
    }
    // still nothing to press: the user looks at an empty page
    if (!now.mid.querySelector(".gh-press,.gh-row,.gh-bar")) {
      const on = page;
      setTimeout(() => {
        const later = parts();
        if (recording.on && page === on && later && !later.mid.querySelector(".gh-press,.gh-row,.gh-bar")) fault("slow", "Trang tải lâu hoặc trống", { says: wordsOf(later.mid) });
      }, 3500);
    }
  };
  const stir = () => {
    until = Date.now() + 700;
    if (recording.on && !frame) frame = view.requestAnimationFrame(step);
    clearTimeout(rest);
    rest = setTimeout(quiet, 650);
  };
  const button = (event: Event) => {
    const now = (event as CustomEvent).detail?.button;
    note("button", { button: BUTTONS[now] ?? now, held: (event as CustomEvent).detail?.is_repeat || undefined });
    stir();
  };
  const focus = (event: Event) => {
    const at = event.target as Element | null;
    if (!at?.closest) return;
    const box = rectOf(at);
    note("focus", { on: at.closest(".gh-foot") ? `[foot] ${wordsOf(at)}` : wordsOf(at) || at.tagName, box: round(box), scrollTop: parts()?.mid.scrollTop });
    stir();
  };
  const click = (event: Event) => {
    note("press", { on: wordsOf((event.target as Element)?.closest?.(".gh-press,.gh-row,button")) });
    stir();
  };
  doc.addEventListener("vgp_onbuttondown", button, true);
  doc.addEventListener("focusin", focus, true);
  doc.addEventListener("click", click, true);
  view.addEventListener("resize", stir);
  stir();
  return () => {
    doc.removeEventListener("vgp_onbuttondown", button, true);
    doc.removeEventListener("focusin", focus, true);
    doc.removeEventListener("click", click, true);
    view.removeEventListener("resize", stir);
    if (frame) view.cancelAnimationFrame(frame);
    clearTimeout(rest);
  };
}

// ---- begin and end

export function setPictures(on: boolean): void {
  recording.pictures = on;
  tell();
}
/** The films begin; whether the whole screen could be had is known after a while. */
function filming(): void {
  recording.screen = undefined;
  if (!recording.pictures) return;
  void film(true).catch(() => undefined);
  setTimeout(async () => {
    if (!recording.on) return;
    const now = await film(false).catch(() => undefined);
    recording.screen = !!now?.screen;
    note("film", { ...now });
    tell();
  }, 9000);
}
let ending: ReturnType<typeof setTimeout> | undefined;
export function startRecording(): void {
  if (recording.on) return;
  void shot("").catch(() => undefined);
  sizes = {};
  Object.assign(recording, { on: true, startedMs: Date.now(), faults: [], checks: [], test: undefined, extra: undefined, end: undefined, busy: undefined });
  note("recording begins");
  filming();
  clearTimeout(ending);
  ending = setTimeout(() => void stopRecording(), LONGEST_MS);
  tell();
}
export async function stopRecording(more: object = {}): Promise<void> {
  if (!recording.on || recording.busy === "send") return;
  note("recording ends");
  clearTimeout(ending);
  recording.busy = "send";
  tell();
  const { faults, checks, startedMs } = recording;
  const dom = (globalThis as any).window;
  const steam = {
    agent: dom?.navigator?.userAgent, react: dom?.SP_REACT?.version, dom: Object.keys(dom?.SP_REACTDOM ?? {}).filter((one) => /create|render|hydrate|version/i.test(one)),
  };
  const answer = await send({ startedMs, endedMs: Date.now(), faults, checks, test: recording.test, sizes, steam, ...recording.extra, ...more, happened: list }).catch((error) => ({ error: String(error) }) as Awaited<ReturnType<typeof send>>);
  recording.on = false;
  recording.busy = undefined;
  recording.test = undefined;
  recording.extra = undefined;
  recording.end = answer.file
    ? { good: true, faults, checks, text: `${answer.sent ? "Đã gửi lên Drive và lưu ở Downloads" : "Đã lưu ở Downloads, sẽ lên Drive khi có mạng"}${answer.video ? ". Có thêm file GameHub ghi man hinh.zip" : ""}` }
    : { good: false, faults, checks, text: `Chưa lưu được: ${answer.error ?? "không rõ"}` };
  try {
    localStorage.removeItem(KEEP);
  } catch {
    // nothing was kept
  }
  tell();
}
/** Goes on after Steam's page was loaded again, and hears of what breaks. */
export function startRecorder(): () => void {
  try {
    const old = JSON.parse(localStorage.getItem(KEEP) ?? "null");
    if (old?.on && Date.now() - old.startedMs < LONGEST_MS) {
      Object.assign(recording, { on: true, startedMs: old.startedMs, pictures: old.pictures !== false, faults: old.faults ?? [], checks: old.checks ?? [], test: old.test });
      list = old.list ?? [];
      sizes = old.sizes ?? {};
      fault("reloaded", "Steam hoặc plugin bị tải lại giữa chừng");
      ending = setTimeout(() => void stopRecording(), LONGEST_MS - (Date.now() - old.startedMs));
    }
  } catch {
    // it was cut off while it was written
  }
  const own = (text: string) => /game.?hub|GH-/i.test(text);
  const broke = (event: any) => {
    const text = String(event?.error?.stack ?? event?.reason?.stack ?? event?.message ?? event?.reason ?? "").slice(0, 600);
    if (own(text) || recording.on) (own(text) ? fault : (_: string, __: string, more: any) => note("error elsewhere", more))("error", "Lỗi trong mã của Game Hub", { text });
  };
  window.addEventListener("error", broke);
  window.addEventListener("unhandledrejection", broke);
  return () => {
    clearTimeout(ending);
    window.removeEventListener("error", broke);
    window.removeEventListener("unhandledrejection", broke);
  };
}
