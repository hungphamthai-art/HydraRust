import { Focusable, GamepadButton } from "@decky/ui";
import type { GamepadEvent } from "@decky/ui";
import { callable } from "@decky/api";
import { useEffect, useState } from "react";
import type { CSSProperties, ReactNode, RefObject } from "react";

import { AMBER, BLUE, GREEN, RED, oneLine } from "./shared";
import { plain, shortcuts } from "./steamtime";

/** The look of every page: near black, soft cards, one glow behind the game
 * that matters. Flat colors and no blur: this runs beside a game. */
export const CARD = "var(--gh-card)";
export const LINE = "var(--gh-line)";
export const SUB = "#9aa1ae";
/** The color the user chose; see theme.tsx. */
export const ACCENT = "var(--gh-accent)";
/** For what is rare. */
export const VIOLET = "#a855f7";

export const KIT_CSS = `
.gh { position: relative; color: #f3f5f8; padding: 0 12px 20px; display: flex; flex-direction: column; gap: 12px; }
.gh-press { cursor: pointer; border: 1px solid ${LINE}; background: ${CARD}; border-radius: var(--gh-radius);
  transition: background-color var(--gh-time), border-color var(--gh-time), transform var(--gh-time); }
.gh-button { background: var(--gh-button); color: var(--gh-button-text); }
.gh-press.gh-on, .gh-press.gpfocus { background: #3d4757; border-color: #fff; transform: scale(var(--gh-grow)); }
.gh-button.gh-on, .gh-button.gpfocus { background: #fff; color: #0e141b; border-color: #fff; }
.gh-row { transition: background-color var(--gh-time); }
.gh-row.gh-on, .gh-row.gpfocus { background: #3d4757; box-shadow: inset 0 0 0 1px #fff; }
.gh-main { background: var(--gh-main); border-color: var(--gh-main); color: #fff; }
.gh-main.gh-on, .gh-main.gpfocus { background: var(--gh-main-on); border-color: #fff; color: #fff; }
.gh-glow { box-shadow: 0 0 24px -8px var(--gh-accent); }
`;

// ---- the pad, the same on every page

/** What B, LB and RB do on the page that shows now, where it isn't the usual. */
export const pad: {
  /** One step back inside the page; false: there is none, leave it. */
  back?: () => boolean;
  tab?: (by: 1 | -1) => void;
} = {};

/** Rows that LT and RT pass at once. */
const JUMP = 8;

/** Fast scrolling, and the tabs. */
export function onPad(event: GamepadEvent, page: RefObject<HTMLDivElement | null>): void {
  const { button } = event.detail;
  if (button === GamepadButton.BUMPER_LEFT || button === GamepadButton.BUMPER_RIGHT) {
    if (!pad.tab) return;
    pad.tab(button === GamepadButton.BUMPER_RIGHT ? 1 : -1);
  } else if (button === GamepadButton.TRIGGER_LEFT || button === GamepadButton.TRIGGER_RIGHT) {
    const rows = [...(page.current?.querySelectorAll<HTMLElement>(".gh-row,.gh-press") ?? [])];
    const at = rows.findIndex((row) => row.matches(".gh-on,.gpfocus") || row === row.ownerDocument.activeElement);
    const next = rows[Math.max(0, Math.min(rows.length - 1, at + (button === GamepadButton.TRIGGER_RIGHT ? JUMP : -JUMP)))];
    next?.focus();
    next?.scrollIntoView({ block: "center" });
  } else {
    return;
  }
  event.stopPropagation();
  event.preventDefault();
}

export function Press(props: {
  open?: () => void;
  /** X and Y, with what the foot of the screen says about them. */
  more?: [run: () => void, name: string];
  mark?: [run: () => void, name: string];
  className?: string;
  style?: CSSProperties;
  disabled?: boolean;
  /** Has the pad's focus when its page opens. */
  first?: boolean;
  children?: ReactNode;
}) {
  const open = props.disabled ? undefined : props.open;
  return (
    <Focusable
      className={props.className ?? "gh-press"}
      focusClassName="gh-on"
      noFocusRing
      {...(props.first ? { autoFocus: true, preferredFocus: true } : {})}
      onActivate={open ?? (() => undefined)}
      onClick={open}
      {...(props.more ? { onSecondaryButton: props.more[0], onSecondaryActionDescription: props.more[1] } : {})}
      {...(props.mark ? { onOptionsButton: props.mark[0], onOptionsActionDescription: props.mark[1] } : {})}
      style={{ opacity: props.disabled ? 0.5 : 1, ...props.style }}
    >
      {props.children}
    </Focusable>
  );
}

export function Text(props: { size?: number; bold?: boolean; color?: string; wrap?: boolean; children?: ReactNode }) {
  const size = props.size ?? 13;
  return (
    <div
      style={{
        fontSize: `${size}px`,
        lineHeight: `${Math.round(size * 1.35)}px`,
        fontWeight: props.bold ? 700 : 400,
        color: props.color,
        ...(props.wrap ? {} : oneLine),
      }}
    >
      {props.children}
    </div>
  );
}

export function Card({ children, style }: { children?: ReactNode; style?: CSSProperties }) {
  return (
    <div style={{ background: CARD, border: `1px solid ${LINE}`, borderRadius: "calc(var(--gh-radius) + 2px)", padding: "11px", ...style }}>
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
  children?: ReactNode;
}) {
  return (
    <Press
      open={props.open}
      disabled={props.disabled}
      className={props.main ? "gh-press gh-main" : "gh-press gh-button"}
      style={{
        ...line,
        justifyContent: "center",
        gap: "8px",
        minHeight: "40px",
        padding: "0 12px",
        fontSize: "14px",
        fontWeight: 600,
        flex: "1 1 auto",
      }}
    >
      {props.icon}
      <span style={oneLine}>{props.children}</span>
    </Press>
  );
}

/** A choice between a few views. */
export function Tabs<T extends string>(props: { value: T; options: [T, string][]; change: (value: T) => void }) {
  useEffect(() => {
    const own = (by: 1 | -1) => {
      const at = props.options.findIndex(([value]) => value === props.value) + by;
      const next = props.options[(at + props.options.length) % props.options.length];
      props.change(next[0]);
    };
    pad.tab = own;
    return () => {
      if (pad.tab === own) pad.tab = undefined;
    };
  }, [props.value, props.options.length]);
  return (
    <Focusable style={{ display: "flex", gap: "5px" }}>
      {props.options.map(([value, label]) => (
        <Press
          key={value}
          open={() => props.change(value)}
          style={{
            flex: "1 1 auto",
            textAlign: "center",
            padding: "8px 4px",
            fontSize: "12px",
            fontWeight: 600,
            ...oneLine,
            ...(value === props.value ? { background: "var(--gh-soft)", borderColor: ACCENT } : { color: SUB }),
          }}
        >
          {label}
        </Press>
      ))}
    </Focusable>
  );
}

/** Rows that belong together, with a line between them. */
export function List({ children }: { children?: ReactNode }) {
  return (
    <Focusable style={{ background: CARD, border: `1px solid ${LINE}`, borderRadius: "calc(var(--gh-radius) + 2px)", overflow: "hidden" }}>
      {children}
    </Focusable>
  );
}

export function ListRow(props: {
  open?: () => void;
  left?: ReactNode;
  title: ReactNode;
  text?: ReactNode;
  color?: string;
  right?: ReactNode;
  first?: boolean;
  chosen?: boolean;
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
      style={{ ...line, padding: "10px 12px", borderBottom: `1px solid ${LINE}`, ...(props.chosen ? { background: "var(--gh-soft)" } : {}), cursor: props.open ? "pointer" : undefined }}
    >
      {props.left}
      <div style={grow}>
        <Text size={14} bold>
          {props.title}
        </Text>
        {props.text && (
          <Text size={11} color={props.color ?? SUB}>
            {props.text}
          </Text>
        )}
      </div>
      {props.right ?? (props.open ? <span style={{ color: SUB, fontSize: "18px" }}>›</span> : null)}
    </Press>
  );
}

export function Head({ children, right }: { children: ReactNode; right?: ReactNode }) {
  return (
    <div style={{ ...line, justifyContent: "space-between", margin: "4px 2px -4px" }}>
      <Text size={14} bold>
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
    <div style={{ height: "6px", borderRadius: "3px", background: "#ffffff1c", overflow: "hidden" }}>
      <div
        style={{
          width: `${Math.max(part > 0 ? 3 : 0, Math.min(1, part) * 100)}%`,
          height: "100%",
          borderRadius: "3px",
          background: color === ACCENT ? "linear-gradient(90deg,var(--gh-accent),var(--gh-accent2))" : color,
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
const NAMES: Record<Shape, string[]> = {
  tall: ["library_600x900.jpg", "header.jpg"],
  wide: ["library_hero.jpg", "header.jpg"],
  small: ["header.jpg", "capsule_231x87.jpg", "library_600x900.jpg"],
};
/** Steam's own functions for the pictures the user gave a game. */
const OWN: Record<Shape, string[]> = {
  tall: ["GetCustomVerticalCapsuleURLs", "GetVerticalCapsuleURLForApp"],
  wide: ["GetCustomHeroImageURLs", "GetCustomLandcapeImageURLs"],
  small: ["GetCustomLandcapeImageURLs", "GetCustomVerticalCapsuleURLs"],
};
/** What worked, so that a page opened again asks for nothing twice. */
const known = new Map<string, string>();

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
const WANTED: Record<Shape, (keyof Kept)[]> = {
  tall: ["tall", "wide"],
  wide: ["hero", "wide"],
  small: ["wide", "hero", "tall"],
};

export function shortcutOf(title: string): number | undefined {
  const name = plain(title);
  return shortcuts().find((app) => plain(app.display_name) === name)?.appid;
}

function addresses(shape: Shape, shortcut?: number, steam?: number | null): string[] {
  const out: string[] = [];
  const { appStore } = window as any;
  if (shortcut) {
    const app = appStore?.GetAppOverviewByAppID?.(shortcut);
    for (const name of OWN[shape]) {
      try {
        const answer = app && appStore?.[name]?.(app);
        out.push(...(Array.isArray(answer) ? answer : [answer]).filter((one: unknown) => typeof one === "string" && one));
      } catch {
        // not in this Steam
      }
    }
  }
  if (steam) {
    for (const name of NAMES[shape]) {
      out.push(
        `https://shared.steamstatic.com/store_item_assets/steam/apps/${steam}/${name}`,
        `https://cdn.cloudflare.steamstatic.com/steam/apps/${steam}/${name}`,
      );
    }
  }
  return out;
}

/** A game's picture: the user's own from Steam, else the store's, else its
 * first letters. */
export function Art(props: { title: string; steam?: number | null; shape: Shape; style?: CSSProperties }) {
  const { title, steam, shape } = props;
  const key = `${shape}/${plain(title)}`;
  const [list, setList] = useState<string[]>(() => (known.has(key) ? [known.get(key)!] : []));
  const [at, setAt] = useState(0);
  useEffect(() => {
    if (known.has(key)) {
      setList([known.get(key)!]);
      setAt(0);
      return undefined;
    }
    let gone = false;
    const shortcut = shortcutOf(title);
    const own = shortcut ? getCover(shortcut, shape).catch(() => "") : Promise.resolve("");
    own.then((picture) => {
      if (gone) return;
      setList([picture, ...addresses(shape, shortcut, steam)].filter(Boolean));
      setAt(0);
    });
    return () => {
      gone = true;
    };
  }, [key, steam]);
  const address = list[at];
  const tried = list.length > 0 && at >= list.length;
  useEffect(() => {
    if (!tried || !steam) return undefined;
    let gone = false;
    askSteam(steam).then((found) => {
      const more = WANTED[shape].map((kind) => found?.[kind]).filter((one): one is string => !!one && !list.includes(one));
      if (!gone && more.length) setList([...list, ...more]);
    });
    return () => {
      gone = true;
    };
  }, [tried, steam]);
  const hue = [...plain(title)].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) % 360, 7);
  return (
    <div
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
      {title.slice(0, 2)}
      {address && (
        <img
          key={address}
          src={address}
          loading="lazy"
          decoding="async"
          style={{ position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover", objectPosition: "50% 25%" }}
          onLoad={() => known.set(key, address)}
          onError={() => {
            known.delete(key);
            setAt(at + 1);
          }}
        />
      )}
    </div>
  );
}

export { AMBER, BLUE, GREEN, RED };

/** A game's wide picture with something written over its lower part. */
export function Banner(props: { title: string; steam?: number | null; height?: number; children?: ReactNode; style?: CSSProperties }) {
  return (
    <div style={{ position: "relative", height: `${props.height ?? 130}px`, borderRadius: "13px", overflow: "hidden", ...props.style }}>
      <Art title={props.title} steam={props.steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: "30px" }} />
      <div style={{ position: "absolute", inset: 0, background: "linear-gradient(180deg,#07090d00 25%,#07090df2)" }} />
      <div style={{ position: "absolute", left: "11px", right: "11px", bottom: "9px" }}>{props.children}</div>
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
