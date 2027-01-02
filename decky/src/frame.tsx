import {state} from "./data";
import { Focusable } from "@decky/ui";
import type { GamepadEvent } from "@decky/ui";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ReactNode, RefObject } from "react";
import { LuWrench, LuCloud, LuCompass, LuGamepad2, LuHome, LuTrophy } from "react-icons/lu";

import { HeadActs, Key, Press, once } from "./kit";
import { AMBER, oneLine } from "./shared";
import { rectOf } from "./rects";
import type { Place } from "./trails";

/** The six places at the foot of the panel, each with its own way back. */

export const PLACES: [Place, string, ReactNode][] = [
  ["home", "Home", <LuHome />],
  ["library", "Game", <LuGamepad2 />],
  ["discover", "Khám phá", <LuCompass />],
  ["saves", "Save", <LuCloud />],
  ["trophies", "Cúp", <LuTrophy />],
  ["tools", "Công cụ", <LuWrench />],
];

/** Six cells of one width: which place is open changes a color and nothing
 * else, so that no sign ever stands somewhere else. */
export function BottomBar({ now, go, needs, recording }: { now: Place; go: (place: Place) => void; needs: number; /** A fault is being looked for. */ recording?: boolean }) {
  const count:Partial<Record<Place,number>>={
    saves:needs||Number(!!state.live||state.working),
    discover:state.downloads.filter(d=>d.error||["waiting","loading","queued","unpacking","unpack-queued"].includes(d.step)).length,
    trophies:state.notices.filter(n=>n.kind==="trophy"&&!n.read).length,
    tools:state.notices.filter(n=>n.kind==="warn"&&!n.read).length,
  };
  return (
    <Focusable flow-children="horizontal" className="gh-foot">
      <Key>LB</Key>
      <div className="gh-foot-in">
        {PLACES.map(([name, label, icon]) => (
          <Press key={name} className={`gh-press gh-foot-one${name === now ? " gh-here" : ""}`} preferred={name === now} open={() => go(name)}>
            <span className="gh-foot-sign">
              {icon}
              {name === "tools" && recording && <span className="gh-foot-dot" style={{ background: "#ff5252" }} />}
              {!!count[name]&&!(name==="tools"&&recording)&&<span style={{position:"absolute",top:-3,left:12,minWidth:11,height:11,paddingInline:1,lineHeight:"11px",textAlign:"center",borderRadius:8,fontSize:9,color:"#091222",fontWeight:800,background:name==="tools"||name==="saves"&&needs?AMBER:"#91ddff"}}>{count[name]!>9?"9+":count[name]}</span>}
            </span>
            <span className="gh-foot-name">{label}</span>
          </Press>
        ))}
      </div>
      <Key>RB</Key>
    </Focusable>
  );
}

// ---- the title, in Decky's own line

interface Head {
  title: string;
  /** One page back; without it the arrow is Decky's. */
  back?: () => void;
  pad?: (event: GamepadEvent) => void;
  /** Pages of before 1.4.2 have a head of their own. */
  off?: boolean;
}
const head: { now: Head; shown: number; told: Set<() => void> } = { now: { title: "Game Hub" }, shown: 0, told: new Set() };
const tell = () => head.told.forEach((run) => run());
function useTold() {
  const [, again] = useState(0);
  useEffect(() => {
    const run = () => again((count) => count + 1);
    head.told.add(run);
    return () => void head.told.delete(run);
  }, []);
}
/** What the page that shows is called. Answers whether Decky's line has it:
 * else the page has to say it itself. */
export function useTitle(own: Head): boolean {
  useTold();
  const last = useRef(own);
  last.current = own;
  useLayoutEffect(() => {
    head.now = {
      ...own,
      back: own.back && (() => last.current.back?.()),
      pad: (event) => last.current.pad?.(event),
    };
    tell();
  }, [own.title, !own.back, own.off]);
  return head.shown > 0 && !own.off;
}

/** Stands beside Decky's arrow. The arrow leaves Game Hub; on a page inside it
 * goes one page back, as B does. */
export function TitleHead() {
  useTold();
  const own = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    head.shown++;
    tell();
    const bar = own.current?.parentElement;
    const arrow = bar?.querySelector("button");
    const press = (event: Event) => {
      if (!head.now.back || head.now.off) return;
      event.stopImmediatePropagation();
      event.preventDefault();
      head.now.back();
    };
    if (arrow && !own.current?.contains(arrow)) arrow.addEventListener("click", press, true);
    return () => {
      head.shown--;
      arrow?.removeEventListener("click", press, true);
      setTimeout(tell);
    };
  }, []);
  const { title, back, pad, off } = head.now;
  return (
    <Focusable
      ref={own}
      flow-children="horizontal"
      className="gh-title"
      {...(back && !off ? { onCancelButton: once(back) } : {})}
      onButtonDown={(event: GamepadEvent) => !off && pad?.(event)}
      style={{ flex: "1 1 0", minWidth: 0, display: "flex", alignItems: "center", gap: "6px", height: "30px", overflow: "visible" }}
    >
      {!off && (
        <>
          <div style={{ ...oneLine, flex: 1, minWidth: 0, fontSize: "15px", lineHeight: "20px", fontWeight: 700, textAlign: "left" }}>{title}</div>
          <HeadActs />
        </>
      )}
    </Focusable>
  );
}

// ---- the room there is, and nothing that moves in it

/** How high the frame may be: what Steam's own scrolling box shows below the
 * title. The empty line Decky leaves under its title stays: the title fades
 * out into it, and what stood there was half hidden. 0: it can't be told, and
 * the page scrolls with Steam's box. */
export function useRoom(own: RefObject<HTMLDivElement | null>): number {
  const [found, setFound] = useState(0);
  const last = useRef(found);
  last.current = found;
  useLayoutEffect(() => {
    const one = own.current;
    const view = one?.ownerDocument.defaultView;
    if (!one || !view) return undefined;
    let box: HTMLElement | null = one.parentElement;
    while (box && !/(auto|scroll|hidden)/.test(view.getComputedStyle(box).overflowY)) box = box.parentElement;
    const outer = box ?? one.ownerDocument.documentElement;
    const measure = () => {
      const top = one.getBoundingClientRect().top - (outer.getBoundingClientRect().top - outer.scrollTop);
      const room = Math.floor(outer.clientHeight - Math.max(0, top));
      const next = room >= 180 ? room : 0;
      if (next !== last.current) setFound(next);
    };
    measure();
    const soon = view.requestAnimationFrame(measure);
    const later = view.setTimeout(measure, 350);
    view.addEventListener("resize", measure);
    // Steam's line of hints at the foot takes one line or two: then the box
    // around the page is another height, and the bar has to come along
    const Watch = (view as any).ResizeObserver as typeof ResizeObserver | undefined;
    const watch = Watch ? new Watch(measure) : undefined;
    watch?.observe(outer);
    if (one.parentElement) watch?.observe(one.parentElement);
    return () => {
      view.cancelAnimationFrame(soon);
      view.clearTimeout(later);
      view.removeEventListener("resize", measure);
      watch?.disconnect();
    };
  }, []);
  return found;
}

/** Where a page has to stand for one of its buttons. All that fits on the
 * first screen is shown with the page at its very top, and all of the last
 * one with the page at its end: nothing above or below is ever left hidden.
 * Pure, so that it can be checked. */
export function placeFor(row: { top: number; bottom: number }, now: number, view: number, whole: number, head = 0): number {
  const most = Math.max(0, whole - view);
  if (row.bottom + 6 <= view) return 0;
  if (row.top - head - 6 >= most) return most;
  const [low, high] = [row.bottom + 8 - view, row.top - head - 8];
  // taller than what is seen: from its beginning
  if (low > high) return Math.max(0, Math.min(most, high));
  return Math.max(0, Math.min(most, Math.max(low, Math.min(high, now))));
}

/** The page is moved from here alone. Steam moves it too, a little at a time
 * and not to its top: for a moment after each step of the pad the page is held
 * where it belongs. A finger moves it as it likes. */
export function useKeep(mid: RefObject<HTMLDivElement | null>, on: boolean): void {
  useEffect(() => {
    const box = mid.current;
    const page = box?.ownerDocument;
    if (!on || !box || !page) return undefined;
    let want: number | undefined;
    let until = 0;
    const put = () => {
      if (want !== undefined && Date.now() < until && Math.abs(box.scrollTop - want) > 0.5) box.scrollTop = want;
    };
    const focused = (event: Event) => {
      const at = event.target as HTMLElement | null;
      if (!at?.getBoundingClientRect || at === box) return;
      if (box.contains(at)) {
        const row = at.closest<HTMLElement>(".gh-row,.gh-press,.gh-bar") ?? at;
        if (!box.contains(row) || row.contains(box)) return;
        const [inner, outer] = [rectOf(row), rectOf(box)];
        const stick = box.querySelector<HTMLElement>(".gh-stick");
        const top = inner.top - outer.top + box.scrollTop;
        // what sticks to the top is always seen
        if (stick?.contains(row)) want = box.scrollTop;
        else want = placeFor({ top, bottom: top + inner.height }, box.scrollTop, box.clientHeight, box.scrollHeight, stick ? rectOf(stick).height : 0);
      } else if (page.querySelector(".gh-title")?.parentElement?.contains(at)) want = 0;
      else return;
      until = Date.now() + 450;
      put();
    };
    const free = () => {
      want = undefined;
    };
    page.addEventListener("focusin", focused, true);
    page.addEventListener("vgp_onfocus", focused, true);
    box.addEventListener("scroll", put);
    box.addEventListener("touchstart", free, { passive: true });
    box.addEventListener("wheel", free, { passive: true });
    box.addEventListener("pointerdown", free);
    return () => {
      page.removeEventListener("focusin", focused, true);
      page.removeEventListener("vgp_onfocus", focused, true);
      box.removeEventListener("scroll", put);
      box.removeEventListener("touchstart", free);
      box.removeEventListener("wheel", free);
      box.removeEventListener("pointerdown", free);
    };
  }, [on]);
}

/** Only the page between title and foot scrolls. Steam moves every box around
 * a button that gets the focus: those around the frame are put back before
 * they are painted, so that title and foot stand still. */
export function useStill(own: RefObject<HTMLDivElement | null>, on: boolean): void {
  useEffect(() => {
    const one = own.current;
    const page = one?.ownerDocument;
    if (!on || !one || !page) return undefined;
    const back = (box: Element) => {
      if (box.scrollTop) box.scrollTop = 0;
      if (box.scrollLeft) box.scrollLeft = 0;
    };
    const moved = (event: Event) => {
      const box = (event.target === page ? page.scrollingElement : event.target) as Element | null;
      if (box && box !== one && box.contains?.(one)) back(box);
    };
    for (let box = one.parentElement; box; box = box.parentElement) if (box.scrollTop && box.scrollHeight - box.clientHeight < 60) back(box);
    page.addEventListener("scroll", moved, true);
    return () => page.removeEventListener("scroll", moved, true);
  }, [on]);
}
