import { Focusable } from "@decky/ui";
import { useState } from "react";
import type { ReactNode } from "react";

import { Press, SUB, Text, line } from "./kit";

/** Bars that say what they are: a title, a scale with its unit, a name under
 * each, and the exact number of the one that is stood on. */

export interface Bar {
  /** Under the bar; "" where there is no room for each. */
  label: string;
  value: number;
  /** The bar in full words: `Thứ hai, 28/12`. */
  full: string;
}

/** The scale's top and step, in whole numbers a person would choose. */
export function scaleOf(most: number): { top: number; step: number } {
  const steps = [1, 2, 3, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000, 10000];
  const step = steps.find((one) => one * 3 >= most) ?? Math.ceil(most / 3);
  return { top: Math.max(step, Math.ceil(most / step - 1e-9) * step), step };
}

export function Chart(props: {
  /** The whole of it, large: `18,5 giờ`. */
  title: string;
  /** Beside it: which time it is of. */
  span: string;
  /** Under the bars: what is counted, and in what. */
  unit: string;
  bars: Bar[];
  /** The number in full: `2 giờ 5 phút`. */
  say: (value: number) => string;
  /** Behind the numbers of the scale. */
  short: string;
  height?: number;
  /** Which bar is stood on. */
  pick?: (at: number) => void;
}) {
  const { bars, height = 104 } = props;
  const [at, set] = useState<number>();
  const setAt = (n: number) => {
    set(n);
    props.pick?.(n);
  };
  const own = at !== undefined && at < bars.length ? at : undefined;
  const { top, step } = scaleOf(Math.max(...bars.map((one) => one.value), 0));
  const marks = Array.from({ length: Math.round(top / step) + 1 }, (_, n) => n * step);
  const lit = own ?? bars.length - 1;
  return (
    <div className="gh-card" style={{ background: "var(--gh-card)", padding: "13px 14px" }}>
      <div style={{ ...line, justifyContent: "space-between", gap: "8px" }}>
        <Text size={20} bold>
          {props.title}
        </Text>
        <span style={{ flex: "none", fontSize: "12.5px", color: SUB }}>{props.span}</span>
      </div>
      <div style={{ display: "flex", marginTop: "17px" }}>
        <div style={{ position: "relative", width: "28px", height, flex: "none", fontSize: "11.5px", color: SUB }}>
          {marks.map((mark) => (
            <span key={mark} style={{ position: "absolute", left: 0, bottom: `${(mark / top) * height - 6}px`, lineHeight: "12px" }}>
              {mark}
              {props.short}
            </span>
          ))}
        </div>
        <div style={{ position: "relative", flex: 1, minWidth: 0 }}>
          <div style={{ position: "absolute", left: 0, right: 0, top: 0, height }}>
            {marks.map((mark) => (
              <div key={mark} style={{ position: "absolute", left: 0, right: 0, bottom: `${(mark / top) * 100}%`, borderTop: "1px dashed #ffffff2b" }} />
            ))}
          </div>
          <Focusable flow-children="horizontal" style={{ position: "relative", display: "grid", gridTemplateColumns: `repeat(${bars.length}, minmax(0, 1fr))` }}>
            {bars.map((one, n) => (
              <Press
                key={one.full}
                className="gh-bar"
                reached={() => setAt(n)}
                open={() => setAt(n)}
                preferred={n === lit}
                style={{ height, display: "flex", alignItems: "flex-end", justifyContent: "center", borderRadius: "5px" }}
              >
                <div
                  style={{
                    width: bars.length > 14 ? "66%" : "52%",
                    maxWidth: "22px",
                    height: `${one.value > 0 ? Math.max(3, (one.value / top) * 100) : 0}%`,
                    borderRadius: bars.length > 14 ? "2px" : "4px",
                    background: n === lit ? "var(--gh-accent2)" : "color-mix(in srgb, var(--gh-accent) 62%, #101721)",
                  }}
                />
              </Press>
            ))}
          </Focusable>
          <div style={{ display: "grid", gridTemplateColumns: `repeat(${bars.length}, minmax(0, 1fr))`, height: "17px", marginTop: "7px", fontSize: "11.5px" }}>
            {bars.map((one, n) => (
              <span key={one.full} style={{ display: "flex", justifyContent: "center", whiteSpace: "nowrap", color: n === lit ? "#fff" : "#c9d0db" }}>
                {one.label}
              </span>
            ))}
          </div>
        </div>
      </div>
      <div style={{ marginTop: "12px" }}>
        <Text size={12.5} color={own === undefined ? SUB : "#fff"}>
          {own === undefined ? props.unit : `${bars[own].full}: ${props.say(bars[own].value)}`}
        </Text>
      </div>
    </div>
  );
}

// ---- hours played

const DAY = 86_400_000;
const HOUR = 3_600_000;
interface Part {
  name: string;
  playedMs: number;
}
const WEEKDAYS = ["Chủ nhật", "Thứ hai", "Thứ ba", "Thứ tư", "Thứ năm", "Thứ sáu", "Thứ bảy"];
const SHORT = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"];
const nameOf = (date: Date) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
export const longHours = (hours: number): string => {
  const minutes = Math.round(hours * 60);
  if (!minutes) return "Không chơi";
  return [minutes >= 60 ? `${Math.floor(minutes / 60)} giờ` : "", minutes % 60 ? `${minutes % 60} phút` : ""].filter(Boolean).join(" ");
};

/** The last `count` days, today on the right. Days nobody played are there. */
export function daysOf(calendar: Part[], count: number): Bar[] {
  const played = new Map(calendar.map((one) => [one.name, one.playedMs]));
  const today = new Date();
  today.setHours(12, 0, 0, 0);
  return Array.from({ length: count }, (_, n) => {
    const back = count - 1 - n;
    const date = new Date(today.getTime() - back * DAY);
    const day = `${date.getDate()}/${date.getMonth() + 1}`;
    return {
      label: count <= 7 ? (back === 0 ? "Nay" : SHORT[date.getDay()]) : back % 7 === 0 && back < count - 1 ? day : "",
      value: (played.get(nameOf(date)) ?? 0) / HOUR,
      full: `${back === 0 ? "Hôm nay" : back === 1 ? "Hôm qua" : WEEKDAYS[date.getDay()]}, ${day}`,
    };
  });
}
export const monthsOf = (months: Part[]): Bar[] =>
  months.slice(-12).map((one) => {
    const [year, month] = one.name.split("-").map(Number);
    return { label: String(month), value: one.playedMs / HOUR, full: `Tháng ${month}, ${year}` };
  });

const SPANS = [
  ["week", "7 ngày"],
  ["month", "30 ngày"],
  ["year", "12 tháng"],
] as const;
export function HoursChart({ calendar, months, only, day }: { calendar: Part[]; months: Part[]; only?: "week"; /** What stands under the days: `back` days ago. */ day?: (back: number) => ReactNode }) {
  const [span, setSpan] = useState<(typeof SPANS)[number][0]>("week");
  // another span begins at its last bar
  const [back, setBack] = useState(0);
  const bars = span === "year" ? monthsOf(months) : daysOf(calendar, span === "month" ? 30 : 7);
  const all = bars.reduce((sum, one) => sum + one.value, 0);
  return (
    <>
      {!only && (
        <Focusable flow-children="horizontal" style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "7px" }}>
          {SPANS.map(([name, label]) => (
            <Press key={name} preferred={name === span} open={() => { setSpan(name); setBack(0); }} style={{ minHeight: "34px", display: "flex", alignItems: "center", justifyContent: "center", borderRadius: "10px", fontSize: "13px", fontWeight: 500, ...(name === span ? { background: "var(--gh-soft)" } : { color: SUB }) }}>
              {label}
            </Press>
          ))}
        </Focusable>
      )}
      <Chart
        key={span}
        title={`${all.toLocaleString("vi-VN", { maximumFractionDigits: 1 })} giờ`}
        span={span === "week" ? "7 ngày gần nhất" : span === "month" ? "30 ngày gần nhất" : "12 tháng gần nhất"}
        unit={`Thời gian chơi mỗi ${span === "year" ? "tháng" : "ngày"} · Đơn vị: giờ`}
        bars={bars}
        say={longHours}
        short="h"
        pick={(n) => setBack(bars.length - 1 - n)}
      />
      {span !== "year" && day?.(back)}
    </>
  );
}
