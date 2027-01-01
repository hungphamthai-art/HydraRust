import { DialogButton } from "@decky/ui";
import { useEffect, useRef, useState } from "react";

import { callable } from "./calls";
import { games, state } from "./data";
import type { Whole } from "./data";
import { Art, KIT_CSS } from "./kit";
import { FRAME_CSS } from "./framecss";
import { FONT, giveLetters } from "./letters";
import type { Look } from "./play";
import { Backdrop } from "./scenes";
import type { Scene } from "./scenes";
import { CSS } from "./shared";

/** The colors of every page, and the picture behind them. One still picture is
 * blurred once: nothing is blurred again while the user scrolls. */

interface Palette {
  accent: string;
  accent2: string;
  main: string;
  mainOn: string;
  /** The words on it; white without. */
  mainText?: string;
  soft: string;
  card: [number, number, number];
  line: string;
  /** Frames with two corners cut off. */
  cut?: boolean;
  radius?: string;
  scene?: Scene;
  /** One quiet color behind the cards: no picture. */
  flat?: boolean;
  /** What the page fades to. */
  ground?: string;
  /** Cards that say the most, and a card that is stood on. */
  raise?: string;
  focus?: string;
  /** Buttons are round at both ends, and only a line. */
  pill?: boolean;
}
const PALETTES: Record<NonNullable<Look["color"]>, Palette> = {
  hub: { accent: "#b69cff", accent2: "#d3c4ff", main: "#f7f7fb", mainOn: "#ffffff", mainText: "#0a0b12", soft: "#33304f", card: [23, 26, 38], raise: "#1d2130", focus: "#282b41", line: "#2b3043", radius: "10px", flat: true, pill: true, ground: "#0a0b12" },
  steam: { accent: "#1a9fff", accent2: "#67c1f5", main: "#1a7fd4", mainOn: "#2b97ee", soft: "#1b3f5e", card: [35, 41, 51], line: "#3a4452" },
  violet: { accent: "#a855f7", accent2: "#c65bf2", main: "#6d28d9", mainOn: "#7c3aed", soft: "#3b1d6e", card: [23, 26, 33], line: "#2b303b" },
  red: { accent: "#ef4444", accent2: "#fb7185", main: "#b91c1c", mainOn: "#dc2626", soft: "#5a1c20", card: [28, 23, 25], line: "#3d2f33" },
  green: { accent: "#59bf40", accent2: "#a4d007", main: "#3f8f2c", mainOn: "#4fae38", soft: "#264a20", card: [24, 30, 26], line: "#2f3b33" },
  pilot: { accent: "#ff3348", accent2: "#9a7bff", main: "#c81f35", mainOn: "#ec2f47", soft: "#5a1430", card: [24, 18, 56], line: "#5546b0", cut: true, scene: "cockpit", ground: "#0b0820" },
  steel: { accent: "#35d0ff", accent2: "#9be9ff", main: "#0b77a8", mainOn: "#0f95d0", soft: "#0c3d57", card: [12, 27, 41], line: "#28627f", cut: true, scene: "steel", ground: "#07111b" },
  ember: { accent: "#ff7a1a", accent2: "#ffc14d", main: "#b9400a", mainOn: "#dd5312", soft: "#4d1d08", card: [31, 19, 15], line: "#6d3a22", cut: true, scene: "ember", ground: "#170a06" },
  neon: { accent: "#ff3ea5", accent2: "#22e6d3", main: "#b51d78", mainOn: "#dc2b95", soft: "#4a1040", card: [24, 14, 42], line: "#5d3a86", cut: true, scene: "neon", ground: "#0a0614" },
  noir: { accent: "#e8b84a", accent2: "#fbe3a0", main: "#8f6a1c", mainOn: "#b08527", soft: "#3a2e12", card: [24, 23, 27], line: "#4a4231", radius: "4px", scene: "noir", ground: "#0b0b0d" },
  console: { accent: "#5aa2ff", accent2: "#cfe4ff", main: "#1a66e0", mainOn: "#2f7cf5", soft: "#143b80", card: [16, 32, 70], line: "#2b4f92", radius: "18px", scene: "orbit", ground: "#060d20" },
  oled: { accent: "#dfe6ef", accent2: "#8f9bab", main: "#e6ebf2", mainOn: "#ffffff", mainText: "#0b0d10", soft: "#262b33", card: [14, 15, 18], line: "#23272e", ground: "#000000" },
  ocean: { accent: "#2aa7d8", accent2: "#7be0f0", main: "#0c6f9b", mainOn: "#118cc2", soft: "#0b3c55", card: [9, 28, 43], line: "#1d4d66", scene: "waves", ground: "#04121d" },
  aurora: { accent: "#7a6bff", accent2: "#4be3b0", main: "#1f8f73", mainOn: "#27b08e", soft: "#173f4a", card: [16, 24, 42], line: "#2f4a63", radius: "14px", scene: "aurora", ground: "#070d1c" },
  ice: { accent: "#8fd3ff", accent2: "#dff4ff", main: "#3f7fb5", mainOn: "#5296cf", soft: "#28475f", card: [24, 38, 53], line: "#456580", radius: "8px", scene: "frost", ground: "#0e1c2a" },
  emerald: { accent: "#2fd38a", accent2: "#b7f5cf", main: "#0f8053", mainOn: "#15a068", soft: "#0e4530", card: [12, 32, 26], line: "#235c47", scene: "glow", ground: "#05140f" },
  amber: { accent: "#ffb938", accent2: "#ffe3a3", main: "#a86d08", mainOn: "#c9850f", soft: "#4a330b", card: [35, 27, 16], line: "#66502a", scene: "glow", ground: "#130d05" },
  crimson: { accent: "#ff4d6d", accent2: "#ffb3bf", main: "#b0163a", mainOn: "#d32049", soft: "#561126", card: [36, 14, 22], line: "#6b2b3c", scene: "glow", ground: "#13050a" },
  titan: { accent: "#c5ced8", accent2: "#eef2f6", main: "#5d6b7a", mainOn: "#748496", soft: "#3a444f", card: [36, 41, 48], line: "#525d69", radius: "6px", scene: "titan", ground: "#15181c" },
  sunset: { accent: "#ff6f61", accent2: "#ffb45e", main: "#c2433f", mainOn: "#dd5650", soft: "#5b2440", card: [38, 20, 40], line: "#6e3c5c", radius: "14px", scene: "sunset", ground: "#160a1c" },
  // its colors come from the picture that shows
  art: { accent: "#7fb4e8", accent2: "#cfe3f7", main: "#2d68a3", mainOn: "#3b80c4", soft: "#23425f", card: [22, 27, 34], line: "#3b4653", ground: "#0b0e12" },
};
export const COLORS: [NonNullable<Look["color"]>, string][] = [
  ["hub", "Game Hub"],
  ["steam", "Steam"],
  ["violet", "Tím"],
  ["red", "Đỏ"],
  ["green", "Xanh lá"],
  ["pilot", "Buồng lái"],
  ["steel", "Thép lạnh"],
  ["ember", "Dung nham"],
  ["neon", "Đêm neon"],
  ["noir", "Vàng đen"],
  ["console", "Xanh sâu"],
  ["art", "Theo game"],
  ["oled", "OLED đen"],
  ["ocean", "Đại dương"],
  ["aurora", "Cực quang"],
  ["ice", "Băng"],
  ["emerald", "Ngọc lục"],
  ["amber", "Hổ phách"],
  ["crimson", "Đỏ thẫm"],
  ["titan", "Titan bạc"],
  ["sunset", "Hoàng hôn"],
];

const wheel = (h: number, s: number, l: number) => `hsl(${Math.round(h)} ${s}% ${l}%)`;
/** The palette with another accent: every shade of it is lit the same. */
function hued(p: Palette, hue: number, strength = 1): Palette {
  const s = (of: number) => Math.round(of * strength);
  return {
    ...p,
    accent: wheel(hue, s(88), 64),
    accent2: wheel(hue + 18, s(80), 80),
    main: wheel(hue, s(68), 36),
    mainOn: wheel(hue, s(70), 44),
    mainText: undefined,
    soft: wheel(hue, s(48), 20),
    line: wheel(hue, s(24), 32),
  };
}

/** The strongest color of a picture, as a place on the wheel; none when it
 * is gray, or when the server doesn't let it be read. */
const hues = new Map<string, number | null>();
export async function hueOf(address: string): Promise<number | null> {
  const known = hues.get(address);
  if (known !== undefined) return known;
  const found = await new Promise<number | null>((done) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    const late = setTimeout(() => done(null), 8000);
    image.onerror = () => done(null);
    image.onload = () => {
      clearTimeout(late);
      try {
        const box = document.createElement("canvas");
        box.width = box.height = 24;
        const pen = box.getContext("2d", { willReadFrequently: true })!;
        pen.drawImage(image, 0, 0, 24, 24);
        done(strongest(pen.getImageData(0, 0, 24, 24).data));
      } catch {
        done(null);
      }
    };
    image.src = address;
  });
  if (hues.size > 300) hues.clear();
  hues.set(address, found);
  return found;
}
/** Pure, so that it can be checked: twelve parts of the wheel, each as heavy
 * as its dots are strong. */
export function strongest(dots: ArrayLike<number>): number | null {
  const parts = Array.from({ length: 12 }, () => ({ weight: 0, x: 0, y: 0 }));
  let all = 0;
  for (let i = 0; i + 3 < dots.length; i += 4) {
    const [r, g, b] = [dots[i] / 255, dots[i + 1] / 255, dots[i + 2] / 255];
    const [high, low] = [Math.max(r, g, b), Math.min(r, g, b)];
    const span = high - low;
    if (span < 0.12 || high < 0.18) continue;
    let hue = high === r ? ((g - b) / span) % 6 : high === g ? (b - r) / span + 2 : (r - g) / span + 4;
    hue = (hue * 60 + 360) % 360;
    const weight = span * (0.4 + high);
    const own = parts[Math.floor(hue / 30) % 12];
    own.weight += weight;
    own.x += Math.cos((hue * Math.PI) / 180) * weight;
    own.y += Math.sin((hue * Math.PI) / 180) * weight;
    all += weight;
  }
  if (all < 6) return null;
  const most = parts.reduce((a, b) => (b.weight > a.weight ? b : a));
  return Math.round(((Math.atan2(most.y, most.x) * 180) / Math.PI + 360) % 360);
}

/** The hue of the game that shows, for the look that follows it. */
let artHue: number | null = null;
const artTold = new Set<() => void>();
export function followArt(address: string): void {
  if (lookOf(state.settings.look).color !== "art") return;
  hueOf(address).then((hue) => {
    if (hue === artHue) return;
    artHue = hue;
    artTold.forEach((tell) => tell());
  });
}

function paletteOf(look: ReturnType<typeof lookOf>): Palette {
  const p = PALETTES[look.color];
  if (look.color === "art") return artHue === null ? p : hued(p, artHue, 0.85);
  return look.hue === undefined ? p : hued(p, look.hue);
}

export const LAYOUTS: [NonNullable<Look["layout"]>, string][] = [
  ["tiles", "Console"],
  ["poster", "Áp phích"],
  ["list", "Tối giản"],
];

/** A look in small, for choosing. */
export function Swatch({ color }: { color: NonNullable<Look["color"]> }) {
  const p = PALETTES[color];
  return (
    <div style={{ position: "relative", height: "38px", marginBottom: "5px", overflow: "hidden", borderRadius: "4px", background: p.ground ?? "#0b0d12" }}>
      {p.scene && <Backdrop scene={p.scene} tint={{ accent: p.accent, accent2: p.accent2, ground: p.ground ?? "#0b0d12" }} />}
      {color === "art" && <div style={{ position: "absolute", inset: 0, background: "conic-gradient(from 210deg at 60% 40%, #d65a5a, #d6a85a, #5ad67f, #5aa9d6, #a05ad6, #d65a5a)", opacity: 0.55 }} />}
      <div style={{ position: "absolute", left: "7px", right: "7px", bottom: "7px", height: "9px", background: p.main, clipPath: p.cut ? "polygon(4px 0,100% 0,calc(100% - 4px) 100%,0 100%)" : undefined, borderRadius: p.cut ? 0 : "3px" }} />
      <div style={{ position: "absolute", left: "7px", top: "8px", width: "45%", height: "5px", background: p.accent2 }} />
    </div>
  );
}

export const lookOf = (look: Look = {}) => ({
  color: look.color && look.color in PALETTES ? look.color : ("hub" as const),
  picture: (look.picture ?? true) && !look.plain,
  blur: look.blur ?? 12,
  clear: look.clear ?? 35,
  motion: (look.motion ?? true) && !look.plain,
  wall: look.wall,
  layout: look.layout ?? ("tiles" as const),
  hue: look.hue,
  text: look.text ?? 100,
  round: look.round,
  dense: look.dense ?? false,
  dark: look.dark ?? 45,
  plain: look.plain ?? false,
  font: look.font,
});

/** How Steam's own buttons look now: a theme from CSS Loader shows here too. */
let steams: { background: string; color: string; radius: string } | undefined;

function variables(): string {
  const look = lookOf(state.settings.look);
  const p = paletteOf(look);
  const own = look.color === "steam" && look.hue === undefined ? steams : undefined;
  const solid = look.picture && !p.flat ? Math.max(0.72, 1 - look.clear / 100) : 1;
  const [r, g, b] = p.card;
  const cut = p.cut && look.round === undefined;
  const radius = look.round !== undefined ? `${look.round}px` : (p.radius ?? (cut ? "2px" : (own?.radius ?? "12px")));
  return `:root {
  --gh-card: rgba(${p.card.join(",")},${solid.toFixed(2)}); --gh-line: ${p.line};
  --gh-focus: ${p.focus ?? `rgb(${r + 26},${g + 30},${b + 36})`}; --gh-raise: ${p.raise ?? `rgba(${r + 7},${g + 8},${b + 11},${solid.toFixed(2)})`};
  --gh-light: ${p.pill ? "#2c394c" : "var(--gh-raise)"}; --gh-field: ${p.raise ?? `rgb(${r + 7},${g + 8},${b + 11})`}; --gh-track: ${p.pill ? "#0e151f" : "#ffffff1c"};
  --gh-accent: ${p.accent}; --gh-accent2: ${p.accent2}; --gh-soft: ${p.soft};
  --gh-main: ${p.main}; --gh-main-on: ${p.mainOn}; --gh-main-text: ${p.mainText ?? "#fff"}; --gh-main-ring: ${p.mainText ? "var(--gh-accent)" : "#fff"};
  --gh-button: ${own?.background ?? (p.pill ? "transparent" : "var(--gh-card)")}; --gh-button-line: ${p.pill ? "#515963" : "var(--gh-line)"}; --gh-pill: ${p.pill && look.round === undefined ? "24px" : "var(--gh-radius)"}; --gh-button-text: ${own?.color ?? "inherit"};
  --gh-radius: ${radius}; --gh-time: ${look.motion ? "140ms" : "0ms"}; --gh-gap: ${look.dense ? "8px" : "11px"};
}
.gh { zoom: ${look.text / 100}; }
:root { --gh-zoom: ${look.text / 100}; --gh-ground: ${p.ground ?? "#0a0b12"}; }
${look.font === "steam" ? "" : `.gh.gh, .gh.gh *, .gh-frame.gh-frame, .gh-frame.gh-frame *, .gh-title.gh-title, .gh-title.gh-title * { font-family: "${FONT}", "Motiva Sans", sans-serif !important; }`}
${cut ? CUT : ""}`;
}


/** Two corners cut off, with the frame's line along the cut. A round button
 * stays round. */
const FRAMED = ['.gh-press:not([style*="50%"]):not(.gh-tile)', ".gh-card"].join(",");
const each = (after: string) => FRAMED.split(",").map((one) => one + after).join(",");
const CUT = `
${FRAMED} { position: relative; clip-path: polygon(11px 0, 100% 0, 100% calc(100% - 11px), calc(100% - 11px) 100%, 0 100%, 0 11px); }
${each("::before")}, ${each("::after")} { content: ""; position: absolute; width: 11px; height: 11px; pointer-events: none; z-index: 2;
  background: linear-gradient(135deg, transparent calc(50% - .8px), var(--gh-line) calc(50% - .8px) calc(50% + .8px), transparent calc(50% + .8px)); }
${each("::before")} { left: -1px; top: -1px; }
${each("::after")} { right: -1px; bottom: -1px; }
.gh-main { background: linear-gradient(100deg, var(--gh-main), var(--gh-main-on)); }
`;

/** The styles; a window over the menu is a page of its own and needs them too. */
export function Styles() {
  const own = useRef<HTMLStyleElement>(null);
  useEffect(() => giveLetters(own.current?.ownerDocument), []);
  return <style ref={own}>{variables() + CSS + KIT_CSS + FRAME_CSS}</style>;
}

function Probe({ done }: { done: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    try {
      const button = box.current?.firstElementChild;
      const view = button?.ownerDocument.defaultView;
      if (button && view) {
        const found = view.getComputedStyle(button);
        const radius = Math.min(20, parseFloat(found.borderTopLeftRadius) || 0);
        const clear = /^rgba\(.*, 0\)$|^transparent$/.test(found.backgroundColor);
        if (!clear && found.backgroundColor) {
          steams = { background: found.backgroundColor, color: found.color, radius: `${Math.max(8, radius)}px` };
        }
      }
    } catch (error) {
      console.warn("[Game Hub] Steam's look", error);
    }
    done();
  }, []);
  return (
    <div ref={box} style={{ position: "absolute", visibility: "hidden", pointerEvents: "none", height: 0, overflow: "hidden" }}>
      <DialogButton>.</DialogButton>
    </div>
  );
}

const getWall = callable<[path: string], string>("wallpaper");
const walls = new Map<string, string>();
function useWall(path?: string): string {
  const [, setSeen] = useState("");
  useEffect(() => {
    if (!path || walls.has(path)) return;
    getWall(path)
      .then((picture) => {
        walls.set(path, picture);
        setSeen(path);
      })
      .catch(() => undefined);
  }, [path]);
  return (path && walls.get(path)) || "";
}

/** Behind a page: the picture of its game, else of the last one played. */
export function Behind({ game }: { game?: Whole }) {
  const [measured, setMeasured] = useState(!!steams);
  const look = lookOf(state.settings.look);
  const shown = game ?? games()[0];
  const palette = paletteOf(look);
  const { scene } = palette;
  const ground = palette.ground ?? "#0b0d12";
  const [, again] = useState(0);
  useEffect(() => {
    const tell = () => again((count) => count + 1);
    artTold.add(tell);
    return () => void artTold.delete(tell);
  }, []);
  const wall = useWall(look.wall);
  return (
    <>
      {!measured && <Probe done={() => setMeasured(true)} />}
      <Styles />
      {(scene || wall || PALETTES[look.color].ground) && (
        <div style={{ position: "absolute", inset: 0, overflow: "hidden", pointerEvents: "none", background: ground }}>
          {wall ? (
            <img src={wall} style={{ position: "absolute", left: 0, top: 0, width: "100%", height: "900px", objectFit: "cover" }} />
          ) : (
            scene && !look.plain && <Backdrop scene={scene} tint={{ accent: palette.accent, accent2: palette.accent2, ground }} />
          )}
          <div style={{ position: "absolute", left: 0, right: 0, top: 0, height: "900px", background: palette.flat && !wall ? undefined : `linear-gradient(180deg, transparent 45%, ${ground})` }} />
          {wall && <div style={{ position: "absolute", inset: 0, background: "#07090d", opacity: look.dark / 100 }} />}
        </div>
      )}
      {look.picture && shown && !scene && !wall && !palette.flat && (
        <div
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            right: 0,
            height: "430px",
            overflow: "hidden",
            pointerEvents: "none",
            opacity: 1 - look.dark / 100,
            WebkitMaskImage: "linear-gradient(180deg,transparent,#000 14%,#000 45%,transparent)",
          }}
        >
          <Art
            title={shown.title}
            steam={shown.steam}
            shape="tall"
            painted={followArt}
            style={{ position: "absolute", inset: "-30px", fontSize: 0, filter: look.blur ? `blur(${look.blur}px)` : undefined }}
          />
        </div>
      )}
    </>
  );
}
