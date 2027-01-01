import { useId } from "react";
import type { CSSProperties } from "react";
import { LuCalendarDays, LuClock, LuCrown, LuFlame, LuGem, LuTarget } from "react-icons/lu";

import type { Milestone } from "./data";
import type { Trophy } from "./trophies";

/** The metal everything is cast in: how hard it was says which one. */
export type Cup = "platinum" | "gold" | "silver" | "bronze";
export const ORDER: Cup[] = ["platinum", "gold", "silver", "bronze"];
export const CUPS: Record<Cup, string> = { platinum: "#ade1f2", gold: "#e3c078", silver: "#c9d0e0", bronze: "#c08f6b" };
export const NAMES: Record<Cup, string> = { platinum: "Platinum", gold: "Gold", silver: "Silver", bronze: "Bronze" };
/** Light, middle and shadow of each. */
const METAL: Record<Cup, [string, string, string]> = {
  platinum: ["#f4fbff", "#9fd0f5", "#4b7fb0"],
  gold: ["#fff3c0", "#f5bd35", "#9a6410"],
  silver: ["#ffffff", "#bcc7d3", "#66727f"],
  bronze: ["#ffd9b5", "#c67c42", "#6b3a17"],
};

/** The one for having all the others. */
const LAST = /\ball\b.*\b(achievements?|troph(y|ies))\b|(tất cả|mọi) (các )?(thành tựu|cúp|danh hiệu)/i;
export const isLast = (trophy: Trophy) => LAST.test(trophy.description);

export function cupOf(trophy: Trophy): Cup | undefined {
  if (trophy.rarity && trophy.rarity in CUPS) return trophy.rarity as Cup;
  if (!trophy.hub && isLast(trophy)) return "platinum";
  const { percent } = trophy;
  if (percent === undefined || percent === null) return undefined;
  return percent < 10 ? "gold" : percent < 30 ? "silver" : "bronze";
}
export const isRare = (trophy: Trophy) => ["gold", "platinum"].includes(cupOf(trophy) ?? "");

export function CupIcon({ cup, size = 20, off }: { cup: Cup; size?: number | string; off?: boolean }) {
  const color = CUPS[cup];
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" style={{ flex: "none", display: "block", opacity: off ? 0.45 : 1 }}>
      <path d="M9 4.500H3.500v4.200c0 3.600 2.400 6 6.200 6.300M23 4.500h5.500v4.200c0 3.600-2.400 6-6.200 6.300" fill="none" stroke={color} strokeWidth="2.300" />
      <path d="M8.500 3h15v10.500c0 4.200-3 7-7.500 7s-7.500-2.800-7.500-7z" fill={color} />
      <path d="M14.400 19h3.200v6h-3.200zM8.500 25h15v4h-15z" fill={color} />
      <path d="M11 5.800h2.300V13" fill="none" stroke="#fff" strokeOpacity=".8" strokeWidth="1.500" />
    </svg>
  );
}

/** How many of each were reached. */
export function CupRow({ trophies, size = 22 }: { trophies: Trophy[]; whole: boolean; size?: number }) {
  const all = trophies.filter((one) => !one.hub);
  if (!all.some(cupOf)) return null;
  return (
    <div style={{ display: "flex", justifyContent: "space-between" }}>
      {ORDER.map((cup) => {
        const some = all.filter((one) => cupOf(one) === cup);
        const [have, of] = [some.filter((one) => one.unlock).length, some.length];
        return (
          <div key={cup} style={{ display: "flex", alignItems: "center", gap: "6px" }}>
            <CupIcon cup={cup} size={size} off={!have} />
            <span style={{ fontSize: "14px", fontWeight: 700, color: have ? "#fff" : "#7d8694" }}>
              {have}
              <span style={{ fontSize: "11px", fontWeight: 400, color: "#7d8694" }}>/{of}</span>
            </span>
          </div>
        );
      })}
    </div>
  );
}

/** `28/12`; another year is said. */
export function dayOf(ms: number): string {
  if (!ms) return "";
  const date = new Date(ms);
  const short = `${date.getDate()}/${date.getMonth() + 1}`;
  return date.getFullYear() === new Date().getFullYear() ? short : `${short}/${date.getFullYear()}`;
}
// ---- Game Hub's own marks

const MARKS: [RegExp, any][] = [
  [/hour/, LuClock],
  [/row/, LuFlame],
  [/day/, LuCalendarDays],
  [/part/, LuTarget],
  [/rare/, LuGem],
  [/all/, LuCrown],
];
export const metalOf = (one: Milestone): Cup =>
  /-(all|200)$/.test(one.name) ? "platinum" : /(hour-100|part-100|rare-5|day-30)$/.test(one.name) ? "gold" : /(hour-50|part-50|row-7|rare-1)$/.test(one.name) ? "silver" : "bronze";

/** A plate of metal with six sides and the mark's own sign. */
export function Badge({ mark, size = 54, style }: { mark: Milestone; size?: number; style?: CSSProperties }) {
  const id = useId();
  const [light, middle, dark] = METAL[metalOf(mark)];
  const off = mark.atMs === null;
  const Icon = MARKS.find(([name]) => name.test(mark.name.replace("hub-", "")))?.[1] ?? LuTarget;
  return (
    <div style={{ position: "relative", width: size, height: size, flex: "none", filter: off ? undefined : `drop-shadow(0 2px 7px ${middle}66)`, ...style }}>
      <svg width={size} height={size} viewBox="0 0 60 60" style={{ display: "block" }}>
        <defs>
          <linearGradient id={id} x1="10" y1="4" x2="50" y2="56" gradientUnits="userSpaceOnUse">
            <stop stopColor={off ? "#59616d" : light} />
            <stop offset=".5" stopColor={off ? "#3b424d" : middle} />
            <stop offset="1" stopColor={off ? "#242a33" : dark} />
          </linearGradient>
        </defs>
        <path d="M30 2 54 16v28L30 58 6 44V16z" fill={`url(#${id})`} />
        <path d="M30 7.500 49.200 18.700v22.600L30 52.500 10.800 41.300V18.700z" fill={off ? "#1a1f27" : "#12161d"} />
        <path d="M30 7.500 49.200 18.700v22.600L30 52.500 10.800 41.300V18.700z" fill={`url(#${id})`} opacity={off ? 0.12 : 0.24} />
      </svg>
      <div style={{ position: "absolute", inset: 0, display: "flex", alignItems: "center", justifyContent: "center", color: off ? "#6d7683" : light }}>
        <Icon size={Math.round(size * 0.4)} strokeWidth={2.2} />
      </div>
    </div>
  );
}
