import { Focusable } from "@decky/ui";
import type { CSSProperties, ReactNode } from "react";

import { Art, Press, SUB } from "./kit";
import { oneLine } from "./shared";

/** The parts of the pages of 1.4.2, in the sizes they were drawn in: 310 dots
 * wide, no word under 10.5. */

export const DIM = SUB;
export const FINE = "#7ee2a8";
export const WARN = "#ffc14d";
export const BAD = "#ff8a8a";

export function T({ size = 12, bold, color, lines, style, children }: { size?: number; bold?: boolean | 700; color?: string; /** More than one line, and no more than so many. */ lines?: number; style?: CSSProperties; children?: ReactNode }) {
  return (
    <div
      style={{
        fontSize: `${size}px`,
        lineHeight: `${Math.round(size * 1.36)}px`,
        fontWeight: bold === 700 ? 700 : bold ? 600 : 400,
        color,
        minWidth: 0,
        ...(lines ? { display: "-webkit-box", WebkitLineClamp: lines, WebkitBoxOrient: "vertical" as const, overflow: "hidden", overflowWrap: "anywhere" as const } : oneLine),
        ...style,
      }}
    >
      {children}
    </div>
  );
}
export const Row = ({ gap = 8, style, children }: { gap?: number; style?: CSSProperties; children?: ReactNode }) => <div style={{ display: "flex", alignItems: "center", gap: `${gap}px`, minWidth: 0, ...style }}>{children}</div>;
export const PadRow = ({ gap = 8, style, children }: { gap?: number; style?: CSSProperties; children?: ReactNode }) => (
  <Focusable flow-children="horizontal" style={{ display: "flex", alignItems: "center", gap: `${gap}px`, minWidth: 0, padding: "2px", margin: "0 -2px", ...style }}>
    {children}
  </Focusable>
);
export const Icon = ({ size = 17, color, children }: { size?: number; color?: string; children: ReactNode }) => <span style={{ display: "flex", flex: "none", fontSize: `${size}px`, color }}>{children}</span>;

export function Pill(props: { open: () => void; main?: boolean; first?: boolean; icon?: ReactNode; off?: boolean; wide?: boolean; children: ReactNode; style?: CSSProperties }) {
  return (
    <Press open={props.open} disabled={props.off} first={props.first} className={`gh-press gh-pill ${props.main ? "gh-main" : "gh-button"}`} style={{ ...(props.wide ? { flex: "1 1 0" } : { flex: "none" }), ...props.style }}>
      {props.icon && <Icon size={14}>{props.icon}</Icon>}
      <span style={oneLine}>{props.children}</span>
    </Press>
  );
}
export const Tag = ({ icon, color, children }: { icon?: ReactNode; color?: string; children: ReactNode }) => (
  <span className="gh-tag" style={{ color }}>
    {icon && <Icon size={12}>{icon}</Icon>}
    {children}
  </span>
);
export const Box = ({ children, style }: { children: ReactNode; style?: CSSProperties }) => (
  <div className="gh-box" style={style}>
    {children}
  </div>
);
export function Line({ part, color = "var(--gh-accent)", high = 4, style }: { part: number; color?: string; high?: number; style?: CSSProperties }) {
  return (
    <div style={{ height: `${high}px`, borderRadius: `${high}px`, background: "#ffffff2e", overflow: "hidden", ...style }}>
      <div style={{ width: `${Math.max(part > 0 ? 2 : 0, Math.min(1, part) * 100)}%`, height: "100%", borderRadius: `${high}px`, background: color }} />
    </div>
  );
}
/** One thing in one line: a sign or picture, two words on it, and what it is
 * at. Its height is always the same. */
export function Item(props: { open?: () => void; more?: [() => void, string]; left?: ReactNode; title: ReactNode; text?: ReactNode; color?: string; right?: ReactNode; first?: boolean; high?: number; keyed?: string; style?: CSSProperties }) {
  return (
    <Press open={props.open} more={props.more} first={props.first} className="gh-press gh-line1" style={{ height: `${props.high ?? 44}px`, cursor: props.open ? "pointer" : "default", ...props.style }}>
      {props.keyed && <span data-k={props.keyed} style={{ display: "none" }} />}
      {props.left}
      <div style={{ flex: 1, minWidth: 0 }}>
        <T size={12.5} bold>
          {props.title}
        </T>
        {props.text && (
          <T size={11} color={props.color ?? DIM}>
            {props.text}
          </T>
        )}
      </div>
      {props.right}
    </Press>
  );
}
export const Thumb = ({ title, steam, w = 30, h = 34 }: { title: string; steam?: number | null; w?: number; h?: number }) => <Art title={title} steam={steam} shape={w > h ? "small" : "tall"} style={{ width: `${w}px`, height: `${h}px`, borderRadius: "6px", flex: "none", fontSize: "10px" }} />;

/** A sign over its name. */
export function Act({ icon, color, open, first, off, children }: { icon: ReactNode; color?: string; open: () => void; first?: boolean; off?: boolean; children: ReactNode }) {
  return (
    <Press open={open} first={first} disabled={off} className="gh-press gh-act">
      <Icon color={color}>{icon}</Icon>
      <span style={{ ...oneLine, maxWidth: "100%" }}>{children}</span>
    </Press>
  );
}
export const Acts = ({ children }: { children: ReactNode }) => (
  <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: "repeat(4, minmax(0, 1fr))", gap: "7px" }}>
    {children}
  </Focusable>
);

/** One of a few, side by side. */
export function Choice<V extends string | number>({ value, options, change, off }: { value: V; options: [V, string][]; change: (value: V) => void; off?: V[] }) {
  return (
    <Focusable flow-children="horizontal" style={{ display: "flex", gap: "6px" }}>
      {options.map(([one, name]) => (
        <Press key={one} open={() => change(one)} preferred={one === value} disabled={off?.includes(one)} className={`gh-press gh-seg${one === value ? " gh-seg-on" : ""}`}>
          {name}
        </Press>
      ))}
    </Focusable>
  );
}

/** The game's picture behind the top of its page; it takes no room. */
export function Behind({ title, steam, high, dim }: { title: string; steam?: number | null; high: number; dim?: boolean }) {
  return (
    <div className="gh-back" style={{ height: `${high}px`, opacity: dim ? 0.55 : undefined }}>
      <Art eager title={title} steam={steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: 0 }} />
    </div>
  );
}
export const Label = ({ children, right }: { children: ReactNode; right?: ReactNode }) => (
  <Row gap={6} style={{ marginTop: "2px" }}>
    <T size={12.5} bold style={{ flex: 1 }}>
      {children}
    </T>
    {right !== undefined && (
      <T size={11} color={DIM}>
        {right}
      </T>
    )}
  </Row>
);
