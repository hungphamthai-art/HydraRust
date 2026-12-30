import { DialogButton } from "@decky/ui";
import { useEffect, useRef, useState } from "react";

import { games, state } from "./data";
import type { Whole } from "./data";
import { Art, KIT_CSS } from "./kit";
import type { Look } from "./play";
import { CSS } from "./shared";

/** The colors of every page, and the picture behind them. One still picture is
 * blurred once: nothing is blurred again while the user scrolls. */

interface Palette {
  accent: string;
  accent2: string;
  main: string;
  mainOn: string;
  soft: string;
  card: [number, number, number];
  line: string;
}
const PALETTES: Record<NonNullable<Look["color"]>, Palette> = {
  steam: { accent: "#1a9fff", accent2: "#67c1f5", main: "#1a7fd4", mainOn: "#2b97ee", soft: "#1b3f5e", card: [35, 41, 51], line: "#3a4452" },
  violet: { accent: "#a855f7", accent2: "#c65bf2", main: "#6d28d9", mainOn: "#7c3aed", soft: "#3b1d6e", card: [23, 26, 33], line: "#2b303b" },
  red: { accent: "#ef4444", accent2: "#fb7185", main: "#b91c1c", mainOn: "#dc2626", soft: "#5a1c20", card: [28, 23, 25], line: "#3d2f33" },
  green: { accent: "#59bf40", accent2: "#a4d007", main: "#3f8f2c", mainOn: "#4fae38", soft: "#264a20", card: [24, 30, 26], line: "#2f3b33" },
};
export const COLORS: [NonNullable<Look["color"]>, string][] = [
  ["steam", "Steam"],
  ["violet", "Tím"],
  ["red", "Đỏ"],
  ["green", "Xanh lá"],
];

export const lookOf = (look: Look = {}) => ({
  color: look.color && look.color in PALETTES ? look.color : ("steam" as const),
  picture: look.picture ?? true,
  blur: look.blur ?? 12,
  clear: look.clear ?? 35,
  motion: look.motion ?? true,
});

/** How Steam's own buttons look now: a theme from CSS Loader shows here too. */
let steams: { background: string; color: string; radius: string } | undefined;

function variables(): string {
  const look = lookOf(state.settings.look);
  const p = PALETTES[look.color];
  const own = look.color === "steam" ? steams : undefined;
  const solid = look.picture ? 1 - look.clear / 100 : 1;
  return `:root {
  --gh-card: rgba(${p.card.join(",")},${solid.toFixed(2)}); --gh-line: ${p.line};
  --gh-accent: ${p.accent}; --gh-accent2: ${p.accent2}; --gh-soft: ${p.soft};
  --gh-main: ${p.main}; --gh-main-on: ${p.mainOn};
  --gh-button: ${own?.background ?? "var(--gh-card)"}; --gh-button-text: ${own?.color ?? "inherit"};
  --gh-radius: ${own?.radius ?? "12px"}; --gh-time: ${look.motion ? "140ms" : "0ms"}; --gh-grow: ${look.motion ? "1.015" : "1"};
}`;
}

/** The styles; a window over the menu is a page of its own and needs them too. */
export const Styles = () => <style>{variables() + CSS + KIT_CSS}</style>;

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

/** Behind a page: the picture of its game, else of the last one played. */
export function Behind({ game }: { game?: Whole }) {
  const [measured, setMeasured] = useState(!!steams);
  const look = lookOf(state.settings.look);
  const shown = game ?? games()[0];
  return (
    <>
      {!measured && <Probe done={() => setMeasured(true)} />}
      <Styles />
      {look.picture && shown && (
        <div
          style={{
            position: "absolute",
            top: 0,
            left: 0,
            right: 0,
            height: "430px",
            overflow: "hidden",
            pointerEvents: "none",
            opacity: 0.55,
            WebkitMaskImage: "linear-gradient(180deg,transparent,#000 14%,#000 45%,transparent)",
          }}
        >
          <Art
            title={shown.title}
            steam={shown.steam}
            shape="tall"
            style={{ position: "absolute", inset: "-30px", fontSize: 0, filter: look.blur ? `blur(${look.blur}px)` : undefined }}
          />
        </div>
      )}
    </>
  );
}
