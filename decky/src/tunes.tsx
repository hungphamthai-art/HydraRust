import { Focusable, GamepadButton } from "@decky/ui";
import { useState } from "react";

import type { Tuning } from "./contracts";
import { Box, Choice, DIM, FINE, Item, T } from "./panel";

/** Everything of OptiScaler that can be set here. Each one that is left alone
 * stays with OptiScaler's own choice. */

export function Switch({ title, text, on, change }: { title: string; text: string; on: boolean; change: (on: boolean) => void }) {
  return (
    <Item
      title={title}
      text={text}
      high={42}
      open={() => change(!on)}
      right={
        <span style={{ width: "32px", height: "18px", borderRadius: "9px", background: on ? FINE : "#4a5262", position: "relative", flex: "none" }}>
          <span style={{ position: "absolute", top: "2px", left: on ? "16px" : "2px", width: "14px", height: "14px", borderRadius: "7px", background: on ? "#0a0b12" : "#fff" }} />
        </span>
      }
    />
  );
}
/** A number out of a few: left and right go through them, and before the
 * first one OptiScaler decides. */
export function Slide({ title, value, steps, words, change }: { title: string; value?: number; steps: (number | undefined)[]; words: (value: number) => string; change: (value?: number) => void }) {
  const at = Math.max(0, steps.indexOf(value));
  const go = (by: number) => change(steps[Math.max(0, Math.min(steps.length - 1, at + by))]);
  const part = at / (steps.length - 1);
  return (
    <Focusable
      className="gh-press gh-plain"
      focusClassName="gh-on"
      noFocusRing
      onActivate={() => change(steps[(at + 1) % steps.length])}
      onClick={() => change(steps[(at + 1) % steps.length])}
      onGamepadDirection={(event: any) => {
        const by = event.detail.button === GamepadButton.DIR_LEFT ? -1 : event.detail.button === GamepadButton.DIR_RIGHT ? 1 : 0;
        if (!by) return;
        event.stopPropagation();
        event.preventDefault();
        go(by);
      }}
      style={{ display: "flex", alignItems: "center", gap: "8px", height: "28px", padding: "0 4px" }}
    >
      <T size={12} bold style={{ width: "104px", flex: "none" }}>
        {title}
      </T>
      <div style={{ flex: 1, height: "5px", borderRadius: "3px", background: "#353a4e", position: "relative" }}>
        <div style={{ width: `${part * 100}%`, height: "5px", borderRadius: "3px", background: "var(--gh-accent)" }} />
        <span style={{ position: "absolute", left: `calc(${part * 100}% - 7px)`, top: "-5px", width: "15px", height: "15px", borderRadius: "8px", background: "#fff" }} />
      </div>
      <T size={11} bold style={{ width: "62px", flex: "none", textAlign: "right" }}>
        {value === undefined ? "Tự động" : words(value)}
      </T>
    </Focusable>
  );
}

const point = (one: number, digits = 1) => one.toFixed(digits).replace(".", ",");
const of = (names: string[], from = 0) => (one: number) => names[one - from] ?? String(one);
const span = (low: number, high: number, by: number) => [undefined, ...Array.from({ length: Math.round((high - low) / by) + 1 }, (_, n) => Math.round((low + n * by) * 100) / 100)];
type Numbers = { [K in keyof Tuning]-?: NonNullable<Tuning[K]> extends number ? K : never }[keyof Tuning];
type Flags = { [K in keyof Tuning]-?: NonNullable<Tuning[K]> extends boolean ? K : never }[keyof Tuning];
type Row = { slide: Numbers; name: string; steps: (number | undefined)[]; words: (one: number) => string } | { flag: Flags; name: string; off: string; on: string } | { pick: "shader" | "spoof"; name: string; options: [string, string][] } | { say: string };
const GROUPS: [string, Row[]][] = [
  ["Ảnh", [
    { slide: "sharp", name: "Độ nét", steps: span(0, 1, 0.1), words: (one) => point(one) },
    { pick: "shader", name: "Bộ làm nét", options: [["", "Auto"], ["rcas", "RCAS"], ["da", "DA"], ["das", "DAS"], ["opti", "AI"], ["baba", "AI 2"]] },
    { slide: "motion", name: "Nét khi động", steps: [undefined, -1, -0.5, -0.2, 0, 0.2, 0.5, 1], words: (one) => point(one) },
    { slide: "contrast", name: "Nét tương phản", steps: [undefined, 0.25, 0.5, 0.75, 1, 1.5, 2], words: (one) => point(one, 2) },
    { slide: "ratio", name: "Tỉ lệ ảnh", steps: [undefined, 1, 1.3, 1.5, 1.7, 2, 2.3, 3], words: (one) => `${point(one)}×` },
    { slide: "over", name: "Vẽ dư", steps: [undefined, 1.25, 1.5, 1.75, 2], words: (one) => `${point(one, 2)}×` },
    { slide: "model", name: "Model FSR 4", steps: [undefined, 1, 3], words: (one) => ({ 1: "INT8", 3: "INT8 nhẹ" })[one] ?? "FP8" },
    { slide: "preset", name: "Bộ số FSR 4", steps: span(0, 5, 1), words: of(["Gốc", "Nét", "Cân bằng", "Nhanh", "Động", "Rất nhanh"]) },
    { slide: "velocity", name: "Giảm nhấp nháy", steps: [undefined, 0, 0.25, 0.5, 0.75, 1], words: (one) => point(one, 2) },
    { slide: "mip", name: "Chi tiết vân ảnh", steps: [undefined, -2, -1.5, -1, -0.5, 0], words: (one) => point(one) },
    { slide: "aniso", name: "Lọc vân nghiêng", steps: [undefined, 2, 4, 8, 16], words: (one) => `${one}×` },
    { flag: "exposure", name: "Tự cân sáng", off: "Theo game", on: "Bật khi vùng tối bị sai màu" },
  ]],
  ["FG", [
    { slide: "dynamic", name: "FPS muốn đạt", steps: [undefined, 60, 72, 90, 100, 116, 120, 144], words: String },
    { say: "Đặt số này thì app tự đổi mức nhân để giữ FPS. Mức ×3, ×4 đã chọn là mức cao nhất." },
    { flag: "stillUi", name: "Giữ yên chữ và HUD", off: "Tắt", on: "Chữ không bị nhòe, nếu game có gửi ảnh không HUD" },
    { slide: "hudfix", name: "Tách HUD", steps: [undefined, 1, 2, 3, 4], words: (one) => `Mức ${one}` },
    { flag: "noHudless", name: "Bỏ ảnh không HUD", off: "Tắt", on: "Dùng khi HUD bị bóng hoặc biến mất" },
    { slide: "ahead", name: "Khung đi trước", steps: [undefined, 1, 2, 3], words: String },
    { flag: "borderless", name: "Ép Borderless", off: "Theo game", on: "Dùng khi Frame Gen tắt ở toàn màn hình" },
    { flag: "showFg", name: "Hiện dấu Frame Gen", off: "Tắt", on: "Ô màu trên màn hình cho biết XeFG đang chạy" },
  ]],
  ["FPS", [
    { slide: "fps", name: "Giới hạn FPS", steps: [undefined, 30, 40, 45, 60, 72, 90, 100, 120, 144], words: String },
    { slide: "reflex", name: "Reflex", steps: [undefined, 1, 2], words: of(["Tắt", "Luôn bật"], 1) },
    { flag: "vsync", name: "VSync", off: "Theo game", on: "Luôn bật" },
  ]],
  ["Màn", [
    { slide: "meter", name: "Bảng FPS", steps: span(0, 6, 1), words: of(["FPS", "Gọn", "Chi tiết", "Đồ thị", "Đầy đủ", "Đủ + đồ thị", "Độ trễ"]) },
    { slide: "meterAt", name: "Chỗ đặt bảng", steps: span(0, 5, 1), words: of(["Trên trái", "Trên phải", "Dưới trái", "Dưới phải", "Trên giữa", "Dưới giữa"]) },
    { slide: "menu", name: "Cỡ bảng Insert", steps: [undefined, 0.75, 1, 1.25, 1.5, 1.75, 2], words: (one) => `${point(one, 2)}×` },
    { flag: "hdr", name: "Ép HDR", off: "Theo game", on: "Tắt khi hình bị sai màu" },
    { flag: "hdr10", name: "HDR10", off: "Tự động", on: "Dùng khi HDR bị tối hoặc bệt màu" },
  ]],
  ["Khác", [
    { pick: "spoof", name: "Giả làm card NVIDIA", options: [["", "Tự động"], ["true", "Bật"], ["false", "Tắt"]] },
    { say: "Bật khi game không cho chọn DLSS. Tắt khi hình xanh hoặc lỗi màu. Tự động là đúng với hầu hết game." },
    { slide: "vram", name: "Báo VRAM", steps: [undefined, 8, 12, 16, 24, 32], words: (one) => `${one} GB` },
  ]],
];
export const KEYS = GROUPS.flatMap(([, rows]) => rows.flatMap((one) => ("slide" in one ? [one.slide] : "flag" in one ? [one.flag] : "pick" in one ? [one.pick] : []))) as (keyof Tuning)[];

/** How many of them the user set. */
export const tuned = (extra: Tuning) => KEYS.filter((key) => extra[key] !== undefined && extra[key] !== false).length;

export function Tunes({ extra, change }: { extra: Tuning; change: (next: Tuning) => void }) {
  const [group, setGroup] = useState(0);
  const set = (patch: Tuning) => change({ ...extra, ...patch });
  return (
    <>
      <Choice value={group} options={GROUPS.map(([name], at) => [at, name])} change={setGroup} />
      <Box style={{ gap: "4px" }}>
        {GROUPS[group][1].map((one, at) =>
          "say" in one ? <T key={at} size={10.5} color={DIM} lines={3}>{one.say}</T>
          : "slide" in one ? <Slide key={one.slide} title={one.name} value={extra[one.slide]} steps={one.steps} words={one.words} change={(next) => set({ [one.slide]: next })} />
          : "flag" in one ? <Switch key={one.flag} title={one.name} text={extra[one.flag] ? one.on : one.off} on={!!extra[one.flag]} change={(on) => set({ [one.flag]: on || undefined })} />
          : (
            <div key={one.pick}>
              <T size={12} bold>{one.name}</T>
              <div style={{ height: "4px" }} />
              <Choice value={extra[one.pick] ?? ""} options={one.options} change={(next) => set({ [one.pick]: next || undefined })} />
            </div>
          ),
        )}
      </Box>
    </>
  );
}
