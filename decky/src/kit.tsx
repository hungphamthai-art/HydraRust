import { Turning, useBusy } from "./busy";
import { Focusable, GamepadButton } from "@decky/ui";
import type { GamepadEvent } from "@decky/ui";
import { Component, useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode, RefObject } from "react";
import { LuChevronRight } from "react-icons/lu";

import { callable } from "./calls";
import { AMBER, BLUE, GREEN, RED, oneLine } from "./shared";
import { plain, shortcuts } from "./steamtime";

/** The look of every page: near black, soft cards, one glow behind the game
 * that matters. Flat colors and no blur: this runs beside a game. */
export const CARD = "var(--gh-card)";
export const LINE = "var(--gh-line)";
export const SUB = "#a9b0bc";
/** The color the user chose; see theme.tsx. */
export const ACCENT = "var(--gh-accent)";
/** For what is rare. */
export const VIOLET = "#a855f7";

/** One size of everything, so that a page is a grid and not a heap: buttons
 * and tabs in a row are as high and as wide as each other. */
export const HIGH = 38;

export const KIT_CSS = `
.gh { position: relative; color: #f3f5f8; padding: 0 12px 16px; display: flex; flex-direction: column; gap: var(--gh-gap); }
.gh-press { cursor: pointer; border: 1px solid ${LINE}; background: ${CARD}; border-radius: var(--gh-radius);
  min-width: 0; box-sizing: border-box; scroll-margin-block: 14px;
  transition: background-color var(--gh-time), border-color var(--gh-time), box-shadow var(--gh-time); }
.gh-button { background: var(--gh-button); color: var(--gh-button-text); border-color: var(--gh-button-line); border-radius: var(--gh-pill); }
.gh-main { background: var(--gh-main); border-color: transparent; color: var(--gh-main-text); border-radius: var(--gh-pill); }
.gh-plain { background: transparent; border-color: transparent; border-radius: 10px; }
.gh-raise { background: var(--gh-raise); border-radius: var(--gh-radius); }
.gh-line { height: 1px; background: #ffffff1f; margin: 3px 0; }
.gh-row { min-width: 0; box-sizing: border-box; scroll-margin-block: 14px; border-radius: var(--gh-radius); transition: background-color var(--gh-time); }
.gh-card { border-radius: var(--gh-radius); }
.gh-press:is(.gh-on, .gpfocus) { background: var(--gh-focus); }
.gh-main:is(.gh-on, .gpfocus) { background: var(--gh-main-on); }
.gh-row:is(.gh-on, .gpfocus) { background: var(--gh-focus); }
.gh-press:is(.gh-on, .gpfocus), .gh-row:is(.gh-on, .gpfocus) {
  outline: 2px solid #fff; outline-offset: -2px; box-shadow: 0 0 0 1px #0008, 0 0 14px -2px var(--gh-accent); z-index: 2; }
.gh-main:is(.gh-on, .gpfocus) { outline-color: var(--gh-main-ring); outline-offset: 2px; }
.gh-bar { cursor: pointer; min-width: 0; box-sizing: border-box; }
.gh-bar:is(.gh-on, .gpfocus) { outline: 2px solid #fff; outline-offset: -1px; }
.gh-list > .gh-row { background: var(--gh-card); border: 1px solid var(--gh-line); }
.gh-list > .gh-row:is(.gh-on, .gpfocus) { background: var(--gh-focus); }
.gh-chosen { border-color: #fff; }
.gh-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-top: 5px; min-width: 0; }
.gh-pair { display: grid; grid-template-columns: minmax(0,1fr) minmax(0,1fr); gap: 8px; }
.gh-pair > * { min-width: 0; }
.gh-pair button { min-width: 0; height: ${HIGH}px; padding-block: 0; font-size: 13px; }
.gh-buttons { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
.gh-buttons > .gh-main, .gh-buttons > :last-child:nth-child(odd):not(.gh-main ~ *) { grid-column: 1 / -1; }
.gh-search { position: relative; }
.gh-search input { height: ${HIGH}px; box-sizing: border-box; padding: 0 12px 0 38px !important; background: var(--gh-field) !important; border: 0 !important; border-radius: 11px !important; color: #fff !important; font-size: 14px !important; box-shadow: none !important; }
.gh-search input:focus { box-shadow: 0 0 0 2px var(--gh-accent) !important; }
.gh-search > svg { position: absolute; left: 12px; top: 11px; width: 17px; height: 17px; z-index: 1; pointer-events: none; }
/* the light around what is chosen shines out of its row: the row has room for it */
.gh-strip { display: flex; overflow-x: auto; scrollbar-width: none; padding: 14px 12px; margin: -14px -12px; }
.gh-tile { border-color: var(--gh-line); }
.gh-tile.gh-chosen, .gh-tile:is(.gh-on, .gpfocus) { border-color: transparent; }
.gh-tile.gh-chosen { box-shadow: 0 0 0 1.5px #ffffffb0; }
.gh-tile:is(.gh-on, .gpfocus) { outline: 0; box-shadow: 0 0 0 2px #fff, 0 0 12px 3px color-mix(in srgb, var(--gh-accent) 75%, transparent), 0 0 30px 8px color-mix(in srgb, var(--gh-accent) 38%, transparent); }
.gh-glass { background: linear-gradient(180deg, #0d141fa6, #080c13c9); border: 1px solid #ffffff26; border-radius: var(--gh-radius);
  box-shadow: inset 0 1px 0 #ffffff2b, 0 8px 22px #0006; }
@supports (backdrop-filter: blur(1px)) { .gh-glass { background: linear-gradient(180deg, #101927a1, #080c13bd); backdrop-filter: blur(14px) saturate(1.25); } }
.gh-tiles { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
.gh-tiles.gh-odd > :last-child:nth-child(odd) { grid-column: 1 / -1; }
.gh-shelf { gap: 9px; }
.gh-strip::-webkit-scrollbar { display: none; }
.gh-preview { position: sticky; bottom: 6px; background: #0b1016f5; border: 1px solid ${LINE}; border-radius: var(--gh-radius); padding: 9px 11px; z-index: 3; pointer-events: none; }
.gh-gallery .gh-row { scroll-margin-bottom: 120px; }
@keyframes gh-come { from { opacity: 0; } }
.gh-come { animation: gh-come calc(var(--gh-time) * 2) ease-out; }
@keyframes gh-wait { 50% { opacity: .45; } }
.gh-wait { animation: gh-wait 1.4s ease-in-out infinite; background: #ffffff14; border-radius: var(--gh-radius); }
@media (prefers-reduced-motion: reduce) { .gh * { animation-duration: .01ms !important; transition: none !important; } }
`;

// ---- the pad, the same on every page

/** What B, LB and RB do on the page that shows now, where it isn't the usual. */
export const pad: {
  /** One step back inside the page; false: there is none, leave it. */
  back?: () => boolean;
  tab?: (by: 1 | -1) => void;
  /** The places at the foot, when the page has no tabs of its own. */
  places?: (by: 1 | -1) => void;
} = {};

type Act = [run: () => void, name: string];
/** What X and Y do on a whole page. Steam says so at the foot of the screen,
 * with the signs of the controller that is used: no page has a button for
 * it, nor words of its own. */
interface PageActs {
  x?: Act;
  y?: Act;
}
const acts: { now: PageActs; told: Set<() => void> } = { now: {}, told: new Set() };
export function usePageActs(own: PageActs): void {
  const names = `${own.x?.[1]}/${own.y?.[1]}`;
  const last = useRef(own);
  last.current = own;
  useEffect(() => {
    const mine: PageActs = {
      ...(own.x ? { x: [() => last.current.x?.[0](), brief(own.x[1])] } : {}),
      ...(own.y ? { y: [() => last.current.y?.[0](), brief(own.y[1])] } : {}),
    };
    acts.now = mine;
    acts.told.forEach((tell) => tell());
    return () => {
      if (acts.now !== mine) return;
      acts.now = {};
      acts.told.forEach((tell) => tell());
    };
  }, [names]);
}
/** The same, for the page's frame. */
export function useActs(): PageActs {
  const [now, setNow] = useState(acts.now);
  useEffect(() => {
    const tell = () => setNow(acts.now);
    acts.told.add(tell);
    tell();
    return () => void acts.told.delete(tell);
  }, []);
  return now;
}

/** Rows that LT and RT pass at once. */
const JUMP = 8;

type PageBox = RefObject<HTMLDivElement | null>;
export const rowsOf = (page: PageBox) => [...(page.current?.querySelectorAll<HTMLElement>(".gh-row,.gh-press,.gh-bar") ?? [])].filter((one) => !one.closest(".gh-top"));
/** Which button of a page has the pad's focus, by its place; -1: none. */
export const standing = (page: PageBox) =>
  rowsOf(page).findIndex((row) => row.matches(".gh-on,.gpfocus") || row === row.ownerDocument.activeElement);
export function stand(page: PageBox, at: number, quiet = false): void {
  const rows = rowsOf(page);
  const row = rows[Math.min(rows.length - 1, at)];
  row?.focus({ preventScroll: quiet });
  // only as far as it takes to see it: what is in sight already doesn't move
  if (!quiet) row?.scrollIntoView({ block: "nearest" });
}

/** Fast scrolling, and the tabs. */
export function onPad(event: GamepadEvent, page: RefObject<HTMLDivElement | null>): void {
  const { button } = event.detail;
  if (button === GamepadButton.BUMPER_LEFT || button === GamepadButton.BUMPER_RIGHT) {
    // LB and RB are the places at the foot, always; the page's own tabs have LT
    // and RT. Before 1.4.2 both had the same two and the page took them away.
    const turn = pad.places ?? pad.tab;
    if (!turn) return;
    if (!event.detail.is_repeat) turn(button === GamepadButton.BUMPER_RIGHT ? 1 : -1);
  } else if (button === GamepadButton.TRIGGER_LEFT || button === GamepadButton.TRIGGER_RIGHT) {
    if (pad.places && pad.tab) {
      if (!event.detail.is_repeat) pad.tab(button === GamepadButton.TRIGGER_RIGHT ? 1 : -1);
    } else stand(page, Math.max(0, standing(page) + (button === GamepadButton.TRIGGER_RIGHT ? JUMP : -JUMP)));
  } else {
    return;
  }
  event.stopPropagation();
  event.preventDefault();
}

/** A button that is held does its work once, and nobody behind it hears. */
export const once = (run: () => void) => (event?: GamepadEvent) => {
  event?.stopPropagation?.();
  event?.preventDefault?.();
  if (!event?.detail?.is_repeat) run();
};

/** What Steam's line at the foot says of X and Y: short words only. A second
 * line there takes the bar's place. */
const BRIEF: Record<string, string> = { "Tìm kiếm": "Tìm", "Bộ lọc": "Lọc", "Muốn chơi": "Để dành", "Bỏ Muốn chơi": "Bỏ lưu", "Nguồn đọc và sao lưu": "Nguồn", "Lọc và sắp xếp": "Lọc" };
const brief = (name: string) => BRIEF[name] ?? (name.length > 8 ? `${name.split(" ")[0]}` : name);

export function Press(props: {
  open?: () => unknown;
  /** X and Y, with what the foot of the screen says about them. */
  more?: [run: () => void, name: string];
  mark?: [run: () => void, name: string];
  /** Also stays when its page is told to start elsewhere. */
  className?: string;
  style?: CSSProperties;
  disabled?: boolean;
  /** Has the pad's focus when its page opens. */
  first?: boolean;
  /** Where the pad comes back to in its row. */
  preferred?: boolean;
  /** The pad came to it: nothing is pressed yet. */
  reached?: () => void;
  /** What A does, when the button has no words. */
  name?: string;
  children?: ReactNode;
}) {
  const { press: open, hit, since } = useBusy(props.disabled ? undefined : props.open);
  return (
    <Focusable
      className={`${props.className ?? "gh-press"}${props.first ? " gh-start" : ""}${hit ? " gh-hit" : ""}${since ? " gh-busy" : ""}`}
      focusClassName="gh-on"
      noFocusRing
      {...(props.first ? { autoFocus: true, preferredFocus: true } : {})}
      {...(props.preferred !== undefined ? { preferredFocus: props.preferred } : {})}
      {...(props.reached ? { onGamepadFocus: props.reached } : {})}
      onActivate={open ?? (() => undefined)}
      onClick={open}
      onOKActionDescription="Chọn"
      {...(props.more ? { onSecondaryButton: once(props.more[0]), onSecondaryActionDescription: brief(props.more[1]) } : {})}
      {...(props.mark ? { onOptionsButton: once(props.mark[0]), onOptionsActionDescription: brief(props.mark[1]) } : {})}
      style={{ opacity: props.disabled && !since ? 0.5 : 1, ...props.style }}
    >
      {props.children}
      {since > 0 && <span className="gh-busy-sign"><Turning since={since} /></span>}
    </Focusable>
  );
}

export function Text(props: { size?: number; bold?: boolean; color?: string; wrap?: boolean; children?: ReactNode }) {
  const size = Math.max(11.5, props.size ?? 13);
  return (
    <div
      style={{
        fontSize: `${size}px`,
        lineHeight: `${Math.round(size * 1.35)}px`,
        fontWeight: props.bold ? 600 : 400,
        color: props.color,
        ...(props.wrap ? {overflowWrap:"anywhere" as const} : oneLine),
      }}
    >
      {props.children}
    </div>
  );
}

export function Card({ children, style }: { children?: ReactNode; style?: CSSProperties }) {
  return (
    <div className="gh-card" style={{ background: CARD, border: `1px solid ${LINE}`, padding: "11px 12px", ...style }}>
      {children}
    </div>
  );
}

export const line: CSSProperties = { display: "flex", alignItems: "center", gap: "10px", minWidth: 0 };
export const grow: CSSProperties = { flex: 1, minWidth: 0 };

export function Button(props: {
  open: () => void;
  icon?: ReactNode;
  main?: boolean;
  disabled?: boolean;
  first?: boolean;
  children?: ReactNode;
}) {
  return (
    <Press
      open={props.open}
      disabled={props.disabled}
      first={props.first}
      className={props.main ? "gh-press gh-main" : "gh-press gh-button"}
      style={{
        ...line,
        justifyContent: "center",
        gap: "7px",
        minHeight: `${HIGH}px`,
        padding: "4px 8px",
        fontSize: "13px",
        lineHeight: "16px",
        fontWeight: 600,
        // as wide as the others in its row
        flex: "1 1 0",
        textAlign: "center",
      }}
    >
      {props.icon && <span style={{ display: "flex", flex: "none", fontSize: "15px" }}>{props.icon}</span>}
      <span style={{ minWidth: 0, overflowWrap: "anywhere" }}>{props.children}</span>
    </Press>
  );
}

/** Buttons side by side, all of one size. */
export const Bar2 = ({ children, style }: { children: ReactNode; style?: CSSProperties }) => (
  <Focusable flow-children="horizontal" style={{ display: "flex", alignItems: "stretch", gap: "8px", ...style }}>
    {children}
  </Focusable>
);

/** A round or square sign without words, as high as a button. */
export function IconButton({ open, badge, main, name, high, plain, children }: { /** As high as the page's first button. */ high?: boolean; /** The sign alone, as at the head of a page. */ plain?: boolean; open: () => void; badge?: number; main?: boolean; /** Said at the foot of the screen. */ name?: string; children: ReactNode }) {
  return (
    <div style={{ position: "relative", flex: "none" }}>
      <Press
        open={open}
        name={name}
        className={main ? "gh-press gh-main" : plain ? "gh-press gh-plain" : "gh-press gh-button"}
        style={{ width: `${plain ? 29 : high ? 48 : HIGH}px`, padding: 0, height: `${plain ? 29 : high ? 48 : HIGH}px`, display: "flex", alignItems: "center", justifyContent: "center", fontSize: plain ? "18px" : "17px" }}
      >
        {children}
      </Press>
      {!!badge && (
        <div style={{ position: "absolute", top: plain ? "-3px" : "-5px", ...(plain ? { left: "17px" } : { right: "-5px" }), pointerEvents: "none", zIndex: 3 }}>
          {plain ? <span style={{ display: "block", minWidth: "14px", height: "14px", boxSizing: "border-box", padding: "0 3px", borderRadius: "7px", background: RED, color: "#fff", fontSize: "9px", lineHeight: "14px", fontWeight: 700, textAlign: "center" }}>{badge > 9 ? "9+" : badge}</span> : <Badge color={RED}>{badge > 9 ? "9+" : badge}</Badge>}
        </div>
      )}
    </div>
  );
}

/** Whether the pages are laid out as in 1.4.2; set by the frame. */
export const layout = { new: false };
/** The name of a button of the pad, beside what it does. */
export const Key = ({ children }: { children: ReactNode }) => <span className="gh-key">{children}</span>;

/** A choice between a few views, in one line however many there are: LT and
 * RT go through them. */
export function Tabs<T extends string>(props: { secondary?: boolean; value: T; options: [T, string][]; change: (value: T) => void }) {
  const row = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const own = (by: 1 | -1) => {
      const at = props.options.findIndex(([value]) => value === props.value) + by;
      const next = props.options[(at + props.options.length) % props.options.length];
      props.change(next[0]);
    };
    if (props.secondary) return;
    const previous = pad.tab;
    pad.tab = own;
    return () => {
      if (pad.tab === own) pad.tab = previous;
    };
  }, [props.value, props.options, props.secondary]);
  useEffect(() => {
    const box = row.current;
    const one = box?.querySelector<HTMLElement>("[data-chosen]");
    if (!box || !one) return;
    const [outer, inner] = [box.getBoundingClientRect(), one.getBoundingClientRect()];
    if (inner.left < outer.left || inner.right > outer.right) box.scrollLeft += inner.left + inner.width / 2 - outer.left - outer.width / 2;
    // LT and RT: the pad's own ring isn't left on another one
    const on = box.querySelector<HTMLElement>(".gh-on,.gpfocus") ?? (box.contains(box.ownerDocument.activeElement) ? (box.ownerDocument.activeElement as HTMLElement) : null);
    const press = one.closest<HTMLElement>(".gh-press");
    if (on && press && on !== press) press.focus({ preventScroll: true });
  }, [props.value]);
  // more of them than fit: the edge fades, no word is cut in the middle
  const edges = () => {
    const box = row.current;
    if (!box) return;
    box.toggleAttribute("data-less", box.scrollLeft > 2);
    box.toggleAttribute("data-more", box.scrollLeft + box.clientWidth < box.scrollWidth - 2);
  };
  useEffect(edges);
  if (layout.new) {
    const pick = (
      <Focusable ref={row} flow-children="horizontal" className="gh-tabs" onScroll={edges}>
        {props.options.map(([value, label]) => (
          <Press key={value} preferred={value === props.value} open={() => props.change(value)} className={`gh-press gh-tab${value === props.value ? " gh-tab-on" : ""}`}>
            <span {...(value === props.value ? { "data-chosen": "" } : {})}>{label}</span>
          </Press>
        ))}
      </Focusable>
    );
    if (props.secondary) return pick;
    return (
      <div className={props.options.reduce((sum, [, label]) => sum + label.length + 3, 0) > 34 ? "gh-tabline gh-tight" : "gh-tabline"}>
        <Key>LT</Key>
        {pick}
        <Key>RT</Key>
      </div>
    );
  }
  return (
    <Focusable ref={row} flow-children="horizontal" className="gh-strip" style={{ gap: "8px" }}>
      {props.options.map(([value, label]) => (
        <Press
          key={value}
          preferred={value === props.value}
          open={() => props.change(value)}
          style={{
            flex: "1 0 auto",
            minHeight: "36px",
            padding: "4px 11px",
            borderRadius: "min(var(--gh-radius), 10px)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: "13px",
            lineHeight: "17px",
            fontWeight: 500,
            whiteSpace: "nowrap",
            ...(value === props.value ? { background: "var(--gh-soft)", color: "#fff" } : { color: "#e4e8ef" }),
          }}
        >
          <span {...(value === props.value ? { "data-chosen": "" } : {})}>{label}</span>
        </Press>
      ))}
    </Focusable>
  );
}

interface HeadAct {
  icon: ReactNode;
  name: string;
  open: () => void;
  badge?: number;
}
/** What stands at the right of the page's own title. */
const top: { now: HeadAct[]; told: Set<() => void> } = { now: [], told: new Set() };
export function useHead(own: HeadAct[]): void {
  const last = useRef(own);
  last.current = own;
  const names = own.map((one) => `${one.name}${one.badge ?? ""}`).join("/");
  useEffect(() => {
    const mine = own.map((one, at) => ({ ...one, open: () => last.current[at]?.open() }));
    top.now = mine;
    top.told.forEach((tell) => tell());
    return () => {
      if (top.now !== mine) return;
      top.now = [];
      top.told.forEach((tell) => tell());
    };
  }, [names]);
}
export function HeadActs() {
  const [now, setNow] = useState(top.now);
  useEffect(() => {
    const tell = () => setNow(top.now);
    top.told.add(tell);
    tell();
    return () => void top.told.delete(tell);
  }, []);
  if (!now.length) return null;
  return (
    <Focusable flow-children="horizontal" className="gh-top" style={{ display: "flex", gap: "1px", flex: "none", marginRight: "-4px" }}>
      {now.map((one) => (
        <IconButton plain key={one.name} name={one.name} badge={one.badge} open={one.open}>
          {one.icon}
        </IconButton>
      ))}
    </Focusable>
  );
}

/** Rows that belong together, each a card of its own. */
export function List({ children }: { children?: ReactNode }) {
  return (
    <Focusable className="gh-list" style={{ display: "flex", flexDirection: "column", gap: "9px" }}>
      {children}
    </Focusable>
  );
}

/** There is a page behind it. */
export const Next = () => <LuChevronRight size={18} color="#e4e8ef" style={{ flex: "none" }} />;

export function ListRow(props: {
  open?: () => void;
  left?: ReactNode;
  title: ReactNode;
  text?: ReactNode;
  color?: string;
  right?: ReactNode;
  first?: boolean;
  chosen?: boolean;
  /** Its sign stands beside the first line, not in the middle. */
  top?: boolean;
  more?: [run: () => void, name: string];
  mark?: [run: () => void, name: string];
}) {
  return (
    <Press
      className="gh-row"
      open={props.open}
      first={props.first}
      more={props.more}
      mark={props.mark}
      style={{ ...line, gap: "12px", minHeight: "54px", padding: "11px 13px", ...(props.top && props.text ? { alignItems: "flex-start" } : {}), ...(props.chosen ? { background: "var(--gh-soft)" } : {}), cursor: props.open ? "pointer" : undefined }}
    >
      {props.left}
      <div style={grow}>
        <Text size={15} bold wrap>
          {props.title}
        </Text>
        {props.text && (
          <Text size={12.5} wrap color={props.color ?? SUB}>
            {props.text}
          </Text>
        )}
      </div>
      {props.right ?? (props.open ? <Next /> : null)}
    </Press>
  );
}

export function Head({ children, right }: { children: ReactNode; right?: ReactNode }) {
  return (
    <div className="gh-head">
      <Text size={16} bold>
        {children}
      </Text>
      {right !== undefined && (
        <Text size={12} color={SUB}>
          {right}
        </Text>
      )}
    </div>
  );
}

const tellProblem = callable<[page: string, problem: string, code: string], void>("page_problem");
/** One step back, from where nothing can be drawn; set by the frame. */
export const leave: { back?: () => void } = {};
/** Short, and the same for the same mistake: to find it again in the log. */
export function codeOf(error: unknown): string {
  const text = error instanceof Error ? `${error.name}${error.message.replace(/["'`].*?["'`]|\d+/g, "")}` : String(error);
  let sum = 7;
  for (const letter of text) sum = (sum * 31 + letter.charCodeAt(0)) >>> 0;
  return `GH-${sum.toString(36).toUpperCase().slice(-5)}`;
}
/** What can't be drawn says so in its place: the rest of the page stays, and
 * the log has the reason. */
export class Guard extends Component<{ page: string; back?: boolean; children: ReactNode }, { failed: boolean; code: string }> {
  state = { failed: false, code: "" };
  static getDerivedStateFromError(error: unknown) {
    return { failed: true, code: codeOf(error) };
  }
  componentDidCatch(error: unknown) {
    console.error("[Game Hub] could not be drawn", error);
    tellProblem(this.props.page, error instanceof Error ? `${error.message}\n${error.stack ?? ""}` : String(error), codeOf(error)).catch(() => undefined);
  }
  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <Card>
        <Text bold wrap>
          Phần này chưa hiển thị được
        </Text>
        <Text size={12} color={SUB} wrap>
          Lỗi {this.state.code} đã được ghi lại trong nhật ký.
        </Text>
        <Bar2 style={{ marginTop: "10px" }}>
          <Button open={() => this.setState({ failed: false })}>Thử lại</Button>
          {this.props.back && leave.back && <Button open={() => leave.back?.()}>Quay về</Button>}
        </Bar2>
      </Card>
    );
  }
}

/** One place to go to: its sign, its name, what it holds. */
export function Nav(props: { open: () => void; icon: ReactNode; title: ReactNode; text?: ReactNode; color?: string; right?: ReactNode; badge?: number }) {
  return (
    <ListRow
      open={props.open}
      top
      left={
        <span style={{ width: "24px", flex: "none", display: "flex", alignItems: "center", justifyContent: "center", fontSize: "21px", color: props.color ?? ACCENT }}>
          {props.icon}
        </span>
      }
      title={props.title}
      text={props.text}
      right={props.right ?? (props.badge ? <Badge color={AMBER}>{props.badge > 99 ? "99+" : props.badge}</Badge> : undefined)}
    />
  );
}

/** Short choices side by side, for what is looked for most: more of them than
 * fit go on to the right. */
export function Chips<T extends string>({ value, options, change }: { value: T; options: [T, string][]; change: (value: T) => void }) {
  return <Tabs secondary value={value} options={options} change={change} />;
}

export function Empty({ children }: { children: ReactNode }) {
  return (
    <Card>
      <Text color={SUB} wrap>
        {children}
      </Text>
    </Card>
  );
}

export function Dot({ color }: { color: string }) {
  return <span style={{ width: "8px", height: "8px", borderRadius: "50%", background: color, flex: "none", display: "block" }} />;
}

export function Badge({ children, color }: { children: ReactNode; color: string }) {
  return (
    <span
      style={{
        background: color,
        color: color === RED ? "#fff" : "#14161c",
        borderRadius: "10px",
        minWidth: "18px",
        padding: "0 5px",
        boxSizing: "border-box",
        fontSize: "11px",
        lineHeight: "18px",
        fontWeight: 700,
        textAlign: "center",
      }}
    >
      {children}
    </span>
  );
}

export function Meter({ part, color = ACCENT }: { part: number; color?: string }) {
  return (
    <div style={{ height: "6px", borderRadius: "3px", background: "var(--gh-track)", overflow: "hidden" }}>
      <div
        style={{
          width: `${Math.max(part > 0 ? 3 : 0, Math.min(1, part) * 100)}%`,
          height: "100%",
          borderRadius: "3px",
          background: color,
        }}
      />
    </div>
  );
}

/** Game Hub's own sign. */
export function Sign({ size = 34 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 40 40" fill="none" style={{ flex: "none" }}>
      <defs>
        <linearGradient id="gh-sign" x1="4" y1="4" x2="36" y2="36" gradientUnits="userSpaceOnUse">
          <stop stopColor="#ff3b3b" />
          <stop offset="1" stopColor="#8b3dff" />
        </linearGradient>
      </defs>
      <path
        d="M33 13.500V11L20 3.500 6 11.500v17L20 36.500 34 28.500V19H20.500L15 22v4.500l5 3 7.500-4.300M27 12.500l-7-4-9.500 5.500v12"
        stroke="url(#gh-sign)"
        strokeWidth="3.200"
        strokeLinejoin="round"
      />
    </svg>
  );
}

// ---- pictures

const getCover = callable<[number: number, kind: string], string>("cover");
export type Shape = "tall" | "wide" | "small";
/** What fits the shape. Others are cut and blown up, so they come last. */
const NAMES = { wide: ["library_hero.jpg"], small: ["header.jpg"] };
/** Steam's own functions for the pictures the user gave a game. */
const OWN: Record<Shape, string[]> = {
  tall: ["GetCustomVerticalCapsuleURLs", "GetVerticalCapsuleURLForApp"],
  wide: ["GetCustomHeroImageURLs", "GetCustomLandcapeImageURLs"],
  small: ["GetCustomLandcapeImageURLs", "GetCustomVerticalCapsuleURLs"],
};
/** What worked, so that a page opened again asks for nothing twice. */
const known = new Map<string, string>();
const MOST_KNOWN = 1500;

type Kept = Partial<Record<"tall" | "hero" | "wide", string>>;
const getPictures = callable<[steam: number], Kept>("pictures");
const asked = new Map<number, Promise<Kept>>();
/** Steam's word on where the pictures are: a new game's names can't be
 * guessed. */
function askSteam(steam: number): Promise<Kept> {
  let answer = asked.get(steam);
  if (!answer) {
    answer = getPictures(steam).catch(() => ({}) as Kept);
    asked.set(steam, answer);
    // nothing found: perhaps the network, so ask again another time
    answer.then((found) => Object.keys(found ?? {}).length || asked.delete(steam));
  }
  return answer;
}
const getEpics = callable<[title: string], Kept>("epic_pictures");
const askedEpic = new Map<string, Promise<Kept>>();
/** For a game Steam doesn't have. */
function askEpic(title: string): Promise<Kept> {
  let answer = askedEpic.get(title);
  if (!answer) {
    answer = getEpics(title).catch(() => ({}) as Kept);
    askedEpic.set(title, answer);
    answer.then((found) => Object.keys(found ?? {}).length || askedEpic.delete(title));
  }
  return answer;
}
const WANTED: Record<Shape, (keyof Kept)[]> = {
  tall: ["tall", "wide"],
  wide: ["hero", "wide"],
  small: ["wide", "hero", "tall"],
};

export function shortcutOf(title: string): number | undefined {
  const name = plain(title);
  return shortcuts().find((app) => plain(app.display_name) === name)?.appid;
}

/** Steam's own word on the pictures the user gave a game. */
function custom(shape: Shape, shortcut?: number): string[] {
  const { appStore } = window as any;
  const app = shortcut && appStore?.GetAppOverviewByAppID?.(shortcut);
  if (!app) return [];
  return OWN[shape].flatMap((name) => {
    try {
      const answer = appStore?.[name]?.(app);
      return (Array.isArray(answer) ? answer : [answer]).filter((one: unknown): one is string => typeof one === "string" && !!one);
    } catch {
      // not in this Steam
      return [];
    }
  });
}

/** Where the store has these files of a game, when it is an older one. */
const at = (steam: number | null | undefined, names: string[]): string[] =>
  steam
    ? names.flatMap((name) => [
        `https://shared.steamstatic.com/store_item_assets/steam/apps/${steam}/${name}`,
        `https://cdn.cloudflare.steamstatic.com/steam/apps/${steam}/${name}`,
      ])
    : [];

/** How many dots a box needs across, and what that asks of a picture that
 * fills it. */
interface Box {
  width: number;
  height: number;
}
/** Of the need that a picture must meet to pass as sharp. */
const SHARP = 0.9;
const LOADING_MS = 12000;

interface Loaded {
  address: string;
  /** Its dots for each dot of the box; from 1 on it is as sharp as can be. */
  fit: number;
}
function load(address: string, box: Box): Promise<Loaded | undefined> {
  return new Promise((done) => {
    const image = new Image();
    const end = (found?: Loaded) => {
      clearTimeout(timer);
      image.onload = image.onerror = null;
      done(found);
    };
    const timer = setTimeout(() => end(), LOADING_MS);
    image.onerror = () => end();
    image.onload = () => {
      const fit = Math.min(image.naturalWidth / box.width, image.naturalHeight / box.height);
      // shown when it is ready to be painted: no half a picture, no flash
      const ready = image.decode ? image.decode().catch(() => undefined) : Promise.resolve();
      ready.then(() => end(fit > 0 ? { address, fit } : undefined));
    };
    image.src = address;
  });
}

/** So many are looked for at a time: a long list must not hold up the rest. */
const AT_A_TIME = 6;
let busy = 0;
const waiting: (() => void)[] = [];
async function inTurn<T>(work: () => Promise<T>): Promise<T> {
  if (busy >= AT_A_TIME) await new Promise<void>((go) => waiting.push(go));
  busy++;
  try {
    return await work();
  } finally {
    busy--;
    waiting.shift()?.();
  }
}

/** Calls once when the box is near what the screen shows. */
function whenNear(box: Element, run: () => void): () => void {
  const Watch = box.ownerDocument.defaultView?.IntersectionObserver;
  if (!Watch) {
    run();
    return () => undefined;
  }
  const watch = new Watch((seen) => {
    if (!seen.some((one) => one.isIntersecting)) return;
    watch.disconnect();
    run();
  }, { rootMargin: "400px" });
  watch.observe(box);
  return () => watch.disconnect();
}

/** The first picture sharp enough for the box, else the sharpest there is.
 * `show` hears of each that is better than the one before. */
async function sharpest(
  { title, steam, shape }: { title: string; steam?: number | null; shape: Shape },
  box: Box,
  show: (address: string) => void,
  gone: () => boolean,
): Promise<string> {
  let best: Loaded | undefined;
  const seen = new Set<string>();
  const look = async (list: (string | undefined)[]) => {
    for (const address of list) {
      if (gone() || !address || seen.has(address)) continue;
      seen.add(address);
      const found = await load(address, box);
      if (found && (!best || found.fit > best.fit)) {
        best = found;
        if (!gone()) show(found.address);
      }
      if (best && best.fit >= SHARP) return true;
    }
    return false;
  };
  const shortcut = shortcutOf(title);
  const own = shortcut ? await getCover(shortcut, shape).catch(() => "") : "";
  // the user's own choice stays, unless it is a stamp
  if (own) {
    await look([own]);
    if (best && best.fit >= 0.6) return best.address;
  }
  const tall = Math.max(box.width, (box.height * 2) / 3) > 640 ? ["library_600x900_2x.jpg", "library_600x900.jpg"] : ["library_600x900.jpg", "library_600x900_2x.jpg"];
  const right = shape === "tall" ? tall : NAMES[shape];
  if (await look([...custom(shape, shortcut), ...at(steam, right)])) return best!.address;
  if (title.length >= 3 || steam) {
    const found: Kept = await (steam ? askSteam(steam) : askEpic(title)).catch(() => ({}));
    if (await look(WANTED[shape].map((kind) => found?.[kind]))) return best!.address;
  }
  await look(at(steam, ["header.jpg", "capsule_616x353.jpg"]));
  return best?.address ?? "";
}

/** A game's picture: the user's own from Steam, else the store's, else its
 * first letters. It is as sharp as the screen can show, and the one before
 * stays until the next is ready. */
export function Art(props: { title: string; steam?: number | null; shape: Shape; className?: string; /** Also when it can't be seen yet: it will be the next one. */ eager?: boolean; /** Told which picture it is. */ painted?: (address: string) => void; style?: CSSProperties }) {
  const { title, steam, shape } = props;
  const place = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState("");
  useEffect(() => {
    const own = place.current;
    if (!own) return undefined;
    let gone = false;
    const rect = own.getBoundingClientRect();
    const dots = own.ownerDocument.defaultView?.devicePixelRatio || 1;
    const box = { width: Math.max(1, (rect.width || 60) * dots), height: Math.max(1, (rect.height || 60) * dots) };
    const size = box.width > 600 ? "large" : box.width > 230 ? "middle" : "small";
    const key = (of: string) => `${shape}/${of}/${steam ?? 0}/${plain(title)}`;
    const before = known.get(key(size));
    if (before) {
      setShown(before);
      return undefined;
    }
    // one of another size is there at once, and the right one follows
    setShown(["large", "middle", "small"].map((one) => known.get(key(one))).find(Boolean) ?? "");
    const near = props.eager ? (_: Element, run: () => void) => (run(), () => undefined) : whenNear;
    const stop = near(own, () => {
      void inTurn(async () => {
        if (gone) return;
        const address = await sharpest({ title, steam, shape }, box, (one) => !gone && setShown(one), () => gone);
        if (!address || gone) return;
        if (known.size >= MOST_KNOWN) known.delete(known.keys().next().value!);
        known.set(key(size), address);
      }).catch(() => undefined);
    });
    return () => {
      gone = true;
      stop();
    };
  }, [title, steam, shape]);
  useEffect(() => {
    if (shown) props.painted?.(shown);
  }, [shown, !!props.painted]);
  const hue = [...plain(title)].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) % 360, 7);
  return (
    <div
      ref={place}
      className={props.className}
      style={{
        position: "relative",
        overflow: "hidden",
        flex: "none",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        background: `linear-gradient(150deg, hsl(${hue} 45% 34%), hsl(${(hue + 50) % 360} 45% 15%))`,
        color: "#ffffffc0",
        fontWeight: 700,
        ...props.style,
      }}
    >
      {shown ? (
        <img
          src={shown}
          decoding="sync"
          draggable={false}
          style={{ position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover", objectPosition: "50% 25%", display: "block" }}
        />
      ) : (
        title.slice(0, 2)
      )}
    </div>
  );
}

export { AMBER, BLUE, GREEN, RED };

/** A game's wide picture with something written over its lower part. */
export function Banner(props: { title: string; steam?: number | null; height?: number; children?: ReactNode; style?: CSSProperties }) {
  return (
    <div className="gh-card" style={{ position: "relative", display:"flex",alignItems:"flex-end",minHeight: `${props.height ?? 130}px`, borderRadius: "var(--gh-radius)", overflow: "hidden", ...props.style }}>
      <Art title={props.title} steam={props.steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: "30px" }} />
      <div style={{ position: "absolute", inset: 0, background: "linear-gradient(180deg,#07090d40,#07090df7)" }} />
      <div style={{ position:"relative",width:"100%",minWidth:0,padding:"20px 11px 9px",textShadow:"0 1px 4px #000" }}>{props.children}</div>
    </div>
  );
}

/** Two or more facts beside each other, the value over what it is. */
export function Facts({ list }: { list: [value: ReactNode, name: string][] }) {
  return (
    <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "9px 12px" }}>
      {list.map(([value, name]) => (
        <div key={name} style={{ minWidth: 0 }}>
          <Text size={14} bold>
            {value}
          </Text>
          <Text size={11} color={SUB}>
            {name}
          </Text>
        </div>
      ))}
    </div>
  );
}

/** A line over time, filled below. */
export function Graph({ list, height = 54 }: { list: number[]; height?: number }) {
  const top = Math.max(...list, 1) * 1.1;
  const step = 100 / Math.max(1, list.length - 1);
  const points = list.map((value, at) => `${(at * step).toFixed(2)},${(height - (value / top) * height).toFixed(2)}`);
  return (
    <svg width="100%" height={height} viewBox={`0 0 100 ${height}`} preserveAspectRatio="none" style={{ display: "block" }}>
      <polygon points={`0,${height} ${points.join(" ")} 100,${height}`} fill={ACCENT} fillOpacity="0.25" />
      <polyline points={points.join(" ")} fill="none" stroke="var(--gh-accent2)" strokeWidth="1.6" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
