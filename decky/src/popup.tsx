import { toaster } from "@decky/api";
import { Navigation, QuickAccessTab, getGamepadNavigationTrees } from "@decky/ui";
import { useEffect, useLayoutEffect, useReducer, useRef, useState } from "react";
import type { ReactNode } from "react";
import { LuAlertTriangle, LuBell, LuCheck, LuCloud, LuDownload, LuFileCheck2, LuGitCompare, LuInfo, LuPackageCheck, LuRadar, LuRefreshCw, LuTrophy, LuUploadCloud, LuDownloadCloud, LuChevronsUp, LuLibrary } from "react-icons/lu";

import { state } from "./data";
import type { Popup, Sort } from "./data";
import { Badge, CUPS } from "./cups";
import { Emblem } from "./emblem";
import { Medal, colorOf } from "./honours";
import { FONT, giveLetters } from "./letters";
import { fault, note } from "./recorder";
import { play } from "./sounds";

/** What Game Hub says over a game. Steam gives a popup a small window of its
 * own and, in it, a bar with two lines of words: too little for a picture and
 * three lines. So Game Hub's own card is laid over the whole window, in the
 * size the window has, and the bar behind it isn't shown. Where that can't be
 * done the bar is there, whole and with the same words. */

const LABELS: Record<Sort, string> = {
  save: "Cloud Save",
  sync: "Cloud Save",
  ready: "Cloud Save",
  upload: "Cloud Save",
  restore: "Cloud Save",
  watch: "Cloud Save",
  conflict: "Xung đột save",
  download: "Tải xuống",
  install: "Cài đặt",
  added: "Thư viện",
  tool: "Runtime",
  report: "Báo cáo",
  level: "Level up",
  done: "Game Hub",
  warn: "Cần chú ý",
  trophy: "Achievement unlocked",
};
/** The color of the words, the card's own, and its sign. */
const SORTS: Record<Sort, { color: string; card: string; icon: any }> = {
  save: { color: "#94b8fb", card: "#202f42", icon: LuCloud },
  sync: { color: "#94b8fb", card: "#202f42", icon: LuRefreshCw },
  ready: { color: "#94b8fb", card: "#202f42", icon: LuCloud },
  upload: { color: "#94b8fb", card: "#202f42", icon: LuUploadCloud },
  restore: { color: "#94b8fb", card: "#202f42", icon: LuDownloadCloud },
  watch: { color: "#94b8fb", card: "#202f42", icon: LuRadar },
  conflict: { color: "#ff9d84", card: "#3a2828", icon: LuGitCompare },
  download: { color: "#94b8fb", card: "#202b3d", icon: LuDownload },
  install: { color: "#7fdcae", card: "#1f3433", icon: LuPackageCheck },
  added: { color: "#7fdcae", card: "#1f3433", icon: LuLibrary },
  tool: { color: "#c6b2ff", card: "#2c2a40", icon: LuPackageCheck },
  report: { color: "#c6b2ff", card: "#2c2a40", icon: LuFileCheck2 },
  level: { color: "#c6b2ff", card: "#2f2c41", icon: LuChevronsUp },
  done: { color: "#b8c4d6", card: "#202b3d", icon: LuInfo },
  warn: { color: "#f0c27a", card: "#362e24", icon: LuAlertTriangle },
  trophy: { color: "#e3c078", card: "#262c38", icon: LuTrophy },
};
const lookOf = (popup: Popup) => (popup.kind === "warn" && popup.sort !== "conflict" ? SORTS.warn : undefined) ?? SORTS[popup.sort ?? popup.kind] ?? { color: "#b8c4d6", card: "#202b3d", icon: LuBell };
const cover = (steam: number) => `https://shared.steamstatic.com/store_item_assets/steam/apps/${steam}/library_600x900.jpg`;

/** What Steam itself shows for a game, also for one added by hand. */
function steamsPicture(title?: string): string {
  try {
    const { appStore, collectionStore } = window as any;
    const list: any[] = appStore?.allApps ?? collectionStore?.allAppsCollection?.allApps ?? [];
    const app = title && list.find((one) => one?.display_name === title);
    if (!app) return "";
    return appStore.GetCustomVerticalCapsuleURLs?.(app)?.[0] ?? appStore.GetIconURLForApp?.(app) ?? "";
  } catch {
    return "";
  }
}

/** The picture's side, and the card's height: the window ends at 80. */
const SIDE = 46;
const TALL = 66;

function Picture({ popup, side: SIDE }: { popup: Popup; side: number }) {
  const { color, icon: Icon } = lookOf(popup);
  const trophy = popup.kind === "trophy";
  const list = [popup.icon, popup.steam ? cover(popup.steam) : "", steamsPicture(popup.game ?? popup.title)].filter((one): one is string => !!one);
  const [at, setAt] = useState(0);
  const address = list[at];
  if (popup.level) return <div style={{ width: SIDE, height: SIDE, flex: "none", display: "flex", alignItems: "center", justifyContent: "center" }}><Emblem level={popup.level} size={SIDE - 4} /></div>;
  if (popup.medal) return <Medal sign={popup.medal.sign} tier={popup.medal.tier} size={SIDE} />;
  if (popup.mark) return <Badge mark={{ name: popup.mark, title: "", description: "", have: 1, need: 1, atMs: 1 }} size={SIDE} />;
  const box = { width: SIDE, height: SIDE, borderRadius: `${Math.round(SIDE / 4.2)}px`, flex: "none", display: "block" } as const;
  if (address) return <img src={address} onError={() => setAt(at + 1)} style={{ ...box, objectFit: "cover", objectPosition: "50% 25%" }} />;
  return (
    <div style={{ ...box, display: "flex", alignItems: "center", justifyContent: "center", fontSize: `${Math.round(SIDE * 0.54)}px`, color, background: trophy ? "#483b28" : `${color}24` }}>
      <Icon />
    </div>
  );
}

const lines = (count: number) => ({ display: "-webkit-box", WebkitLineClamp: count, WebkitBoxOrient: "vertical", overflow: "hidden", overflowWrap: "anywhere", whiteSpace: "normal" }) as const;

/** How large the card may be in a window. Under 58 dots there is no room for
 * three lines: then the kind of news is told by its sign alone. Pure. */
export function roomIn(view: { width: number; height: number }): { width: number; height: number; small: boolean } | undefined {
  const width = Math.min(300, Math.floor(view.width) - 8);
  const height = Math.min(TALL, Math.floor(view.height) - 6);
  return width < 180 || height < 32 ? undefined : { width, height, small: height < 58 };
}

const STYLE = `
@keyframes gh-turn { to { transform: rotate(360deg); } }
@keyframes gh-drop { from { opacity: 0; transform: translateY(-10px); } }
@keyframes gh-rise { from { opacity: 0; transform: translateY(12px); } }
.gh-said-here { animation: gh-drop 180ms ease-out; }
.gh-said-over { animation: gh-rise 200ms ease-out; }
.gh-said-here .gh-pop { box-shadow: 0 8px 26px #000c, 0 0 0 1px #ffffff2e !important; }
.gh-turn { animation: gh-turn 1.1s linear infinite; }
.gh-pop, .gh-pop * { box-sizing: border-box; font-family: "${FONT}", "Motiva Sans", sans-serif !important; text-indent: 0; letter-spacing: normal; }
`;

/** Three lines, each about one thing: whose it is, what happened, and what to
 * do or know. */
export function wordsOf(popup: Popup): { of: string; title: string; under: string } {
  const sort = popup.sort ?? popup.kind;
  if (popup.level) return { of: LABELS.level, title: popup.title, under: popup.text };
  if (popup.medal) return { of: "Dấu ấn mới", title: popup.title, under: [popup.text, popup.more].filter(Boolean).join(" · ") };
  if (popup.kind === "trophy") {
    const cup = popup.cup ? { platinum: "Cúp bạch kim", gold: "Cúp vàng", silver: "Cúp bạc", bronze: "Cúp đồng" }[popup.cup] : "";
    return { of: popup.more || popup.game || "Mở khóa cúp", title: popup.title, under: [cup, popup.text].filter(Boolean).join(" · ") };
  }
  if (!popup.text) return { of: LABELS[sort], title: popup.title, under: popup.more ?? "" };
  return { of: popup.title || LABELS[sort], title: popup.text, under: popup.more || LABELS[sort] };
}

/** The card, all of it. Pure, so that it can be looked at without Steam. */
export function PopupCard({ popup, width = 292, height, small }: { popup: Popup; width?: number; height?: number; small?: boolean }) {
  const own = useRef<HTMLDivElement>(null);
  useEffect(() => giveLetters(own.current?.ownerDocument), []);
  const sort = popup.sort ?? popup.kind;
  const look = lookOf(popup);
  const trophy = popup.kind === "trophy" || !!popup.level;
  const color = popup.level ? look.color : popup.medal ? colorOf(popup.medal.tier) : popup.cup ? CUPS[popup.cup] : look.color;
  const { of, title, under } = wordsOf(popup);
  useEffect(() => {
    // is it there, whole, with its picture?
    const timer = setTimeout(() => {
      const card = own.current;
      const view = card?.ownerDocument.defaultView;
      if (!card || !view) return;
      const box = card.getBoundingClientRect();
      const picture = card.querySelector("img");
      const more = { title, box: [box.left, box.top, box.width, box.height].map(Math.round), window: [view.innerWidth, view.innerHeight, view.devicePixelRatio] };
      note("popup is there", { ...more, picture: picture ? picture.naturalWidth > 0 : "sign" });
      if (box.left < -1 || box.top < -1 || box.right > view.innerWidth + 1 || box.bottom > view.innerHeight + 1) fault("popup-cut", "Thông báo bị cắt hoặc lệch", more);
      if (picture?.complete && !picture.naturalWidth) fault("popup-picture", "Thông báo không hiện được ảnh", { title, of: picture.src.slice(0, 140) });
    }, 900);
    return () => clearTimeout(timer);
  }, []);
  // a long line is written a little smaller: the card never grows
  const big = title.length > 26 ? 12 : 13.5;
  const Icon = look.icon;
  const right = trophy ? null : sort === "ready" || sort === "upload" || sort === "restore" || sort === "added" ? <LuCheck /> : <Icon className={sort === "sync" ? "gh-turn" : undefined} />;
  return (
    <>
      <style>{STYLE}</style>
      <div
        ref={own}
        className="gh-pop"
        style={{ width: `${width}px`, height: `${height ?? 66}px`, display: "flex", alignItems: "center", gap: small ? "9px" : "11px", padding: small ? "0 11px 0 4px" : "0 12px 0 9px", borderRadius: small ? "10px" : "13px", overflow: "hidden", color: "#fff", textAlign: "left", background: look.card, border: `1px solid ${trophy ? `${color}8c` : "#ffffff1f"}`, boxShadow: popup.rare ? `0 0 0 1px ${color}, 0 2px 10px ${color}66` : "0 2px 8px #0009" }}
      >
        <Picture popup={popup} side={small ? Math.min(SIDE, (height ?? 40) - 8) : SIDE} />
        <div style={{ flex: 1, minWidth: 0 }}>
          {!small && <div style={{ ...lines(1), color, fontSize: "11px", lineHeight: "14px", fontWeight: 600 }}>{of}</div>}
          <div style={{ ...lines(1), fontSize: small ? "13px" : `${big}px`, lineHeight: small ? "17px" : "19px", fontWeight: 700 }}>{title}</div>
          {(!small || (height ?? 0) >= 36) && <div style={{ ...lines(1), fontSize: "11px", lineHeight: "14px", color: "#c3cad6" }}>{small ? of : under}</div>}
        </div>
        {right && <span style={{ flex: "none", display: "flex", fontSize: "18px", color }}>{right}</span>}
      </div>
    </>
  );
}

const portal = (what: ReactNode, into: Element): any => (window as any).SP_REACTDOM?.createPortal?.(what, into) ?? null;

/** What Steam's bar is given: its words, and the card over the whole window.
 * The card isn't inside the bar: whatever Steam cuts, moves or colors there
 * doesn't touch it. */
export function InSteam({ popup }: { popup: Popup }) {
  const own = useRef<HTMLSpanElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ body: HTMLElement; room: NonNullable<ReturnType<typeof roomIn>> }>();
  useLayoutEffect(() => {
    const page = own.current?.ownerDocument;
    const view = page?.defaultView;
    // over a game it is a window of its own; Steam's list of notices isn't
    if (!page || !view || !own.current?.closest(".DeckyGamepadUIPopupToast") || view.innerHeight > 200) return undefined;
    if (typeof (window as any).SP_REACTDOM?.createPortal !== "function") {
      fault("popup-plain", "Thông báo rơi về thanh của Steam", { why: "no portal" });
      return undefined;
    }
    const measure = () => {
      const room = roomIn({ width: view.innerWidth, height: view.innerHeight });
      setPlace(room && { body: page.body, room });
      note("popup window", { size: [view.innerWidth, view.innerHeight, view.devicePixelRatio], room });
    };
    measure();
    // Steam may give the window its size a moment after what is in it
    view.addEventListener("resize", measure);
    // its window is one dot large at first: only what it is later counts
    const timer = setTimeout(() => !roomIn({ width: view.innerWidth, height: view.innerHeight }) && fault("popup-plain", "Thông báo rơi về thanh của Steam", { size: [view.innerWidth, view.innerHeight] }), 900);
    return () => {
      clearTimeout(timer);
      view.removeEventListener("resize", measure);
    };
  }, []);
  useLayoutEffect(() => {
    let bar: HTMLElement | null = own.current;
    while (bar && bar.parentElement !== place?.body) bar = bar.parentElement;
    if (!place || !bar || !card.current) return undefined;
    const was = bar.style.visibility;
    bar.style.visibility = "hidden";
    return () => void (bar!.style.visibility = was);
  }, [place]);
  return (
    <>
      <span ref={own}>{wordsOf(popup).title}</span>
      {place && portal(
        <div ref={card} className="gh-said-over" style={{ position: "fixed", right: "4px", bottom: "3px", zIndex: 9, visibility: "visible" }}>
          <PopupCard popup={popup} {...place.room} />
        </div>,
        place.body,
      )}
    </>
  );
}

/** The frame of Game Hub, while the panel shows it. */
let panel: HTMLElement | null = null;
export const setPanel = (own: HTMLElement | null) => void (panel = own);
/** Where the pages are drawn: Steam has a window for each of its parts. */
export const pagesWindow = (): Window | null | undefined => panel?.ownerDocument.defaultView;

/** The window of Steam's quick menu, when it is open: with Game Hub in it, or
 * another plugin, or Steam's own tabs. */
function menuWindow(): Window | undefined {
  const own = panel?.ownerDocument.defaultView;
  if (own && !own.document.hidden) return own;
  try {
    const trees: any[] = getGamepadNavigationTrees() ?? [];
    const found = trees.find((tree) => tree?.id === "QuickAccess-NA")?.m_Root?.m_element?.ownerDocument?.defaultView;
    return found && !found.document.hidden ? found : undefined;
  } catch {
    return undefined;
  }
}

const queue: { popup: Popup; ms: number }[] = [];
interface Over {
  popup: Popup;
  body: HTMLElement;
  at: { top: number; left: number; width: number };
}
let over: Over | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;
/** Who draws what lies over the menu. One part of Steam's own page is always
 * there, whichever plugin is open; the panel itself is the other one. */
const hosts: (() => void)[] = [];
const draw = () => hosts.forEach((run) => run());
export function PopupHost() {
  const [, again] = useReducer((count: number) => count + 1, 0);
  const me = useRef<() => void>(undefined as any);
  me.current ??= () => again();
  useEffect(() => {
    hosts.push(me.current);
    draw();
    return () => {
      hosts.splice(hosts.indexOf(me.current), 1);
      draw();
    };
  }, []);
  if (!over || hosts[0] !== me.current) return null;
  const { popup, body, at } = over;
  return portal(
    <div className="gh-said-here" style={{ position: "fixed", zIndex: 2147483000, pointerEvents: "none", top: `${at.top}px`, left: `${at.left}px` }}>
      <PopupCard key={`${popup.title}/${popup.text}`} popup={popup} width={at.width} />
    </div>,
    body,
  );
}

/** Steam draws its popups under the quick menu, where nobody sees them. While
 * it is open the same card is laid over the menu itself. */
function overMenu(view: Window): void {
  const next = queue[0];
  if (over || !next) return;
  const page = view.document;
  const frame = panel && panel.ownerDocument === page && panel.isConnected ? panel.getBoundingClientRect() : undefined;
  const width = Math.min(292, (frame?.width || view.innerWidth) - 12);
  over = {
    popup: next.popup,
    body: page.body,
    at: { width, top: Math.max(6, (frame?.top ?? 0) + 4), left: Math.max(4, frame ? frame.left + (frame.width - width) / 2 : view.innerWidth - width - 8) },
  };
  draw();
  timer = setTimeout(() => {
    over = undefined;
    queue.shift();
    draw();
    const now = menuWindow();
    if (now) overMenu(now);
    // the menu was closed meanwhile: what is left goes the usual way
    else for (const left of queue.splice(0)) steamToast(left.popup);
  }, next.ms);
}
export const stopPopups = () => {
  queue.length = 0;
  clearTimeout(timer);
  over = undefined;
  draw();
};

const lasts = (popup: Popup) => (state.settings.popupSeconds ?? 4) * 1000 + (popup.kind === "warn" ? 2000 : 0);
export function toast(popup: Popup): void {
  note("popup", { ...wordsOf(popup), sort: popup.sort ?? popup.kind });
  if (popup.kind === "trophy") play(undefined, popup.rare || !!popup.level);
  const view = hosts.length && typeof (window as any).SP_REACTDOM?.createPortal === "function" ? menuWindow() : undefined;
  if (!view) return steamToast(popup);
  if (queue.length > 4) queue.splice(1, 1);
  queue.push({ popup, ms: lasts(popup) });
  overMenu(view);
}

export function steamToast(popup: Popup): void {
  const look = lookOf(popup);
  const Icon = look.icon;
  toaster.toast({
    title: wordsOf(popup).of,
    body: <InSteam popup={popup} />,
    logo: (
      <div style={{ width: "100%", height: "100%", minWidth: "36px", minHeight: "36px", display: "flex", alignItems: "center", justifyContent: "center", color: look.color }}>
        <Icon size={22} />
      </div>
    ),
    duration: lasts(popup),
    // an achievement has its own
    playSound: popup.kind === "warn",
    onClick: () => Navigation.OpenQuickAccessMenu(QuickAccessTab.Decky),
  });
}
