/** The frame of 1.4.2: Decky's own line on top has the title, the page is in
 * between, and the foot stays. Made for the 310 by about 320 dots that Steam
 * really shows of a plugin on this device. */
export const FRAME_CSS = `
.gh-frame { --z: 1; position: relative; display: flex; flex-direction: column; overflow: clip; }
.gh-top-line { flex: none; height: 34px; padding: 0 12px; display: flex; align-items: center; gap: 8px; }
.gh-mid { flex: 1; min-height: 0; overflow-x: hidden; overscroll-behavior: contain; overflow-anchor: none; scrollbar-width: none; position: relative; }
.gh-mid::-webkit-scrollbar { display: none; }
.gh-mid > .gh { --z: .88; zoom: calc(.88 * var(--gh-zoom)); padding: 5px 13px 12px; gap: 9px; }
.gh-mid > .gh.gh-n { --z: 1; zoom: var(--gh-zoom); padding: 2px 12px 10px; gap: 7px; font-size: 12px; line-height: 16px; }
.gh-n .gh-z { --z: .88; zoom: .88; display: flex; flex-direction: column; gap: 9px; margin-top: 4px; }
.gh-foot { flex: none; height: 42px; box-sizing: border-box; display: flex; align-items: center; gap: 1px; padding: 0 3px; background: #10121c; background: color-mix(in srgb, var(--gh-card) 45%, #0a0b12); border-top: 1px solid #23273a; z-index: 6; }
.gh-foot-in { flex: 1; min-width: 0; height: 38px; display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); }
.gh-foot .gh-key { padding: 0 3px; font-size: 9px; line-height: 13px; }
.gh-foot-one { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; height: 38px; min-width: 0; padding: 0; background: transparent; border: 0; border-radius: 9px; color: #9aa3b2; }
.gh-foot-sign { position: relative; display: flex; font-size: 17px; }
.gh-foot-dot { position: absolute; top: -2px; right: -4px; width: 7px; height: 7px; border-radius: 4px; pointer-events: none; }
.gh-foot-name { font-size: 9px; line-height: 12px; font-weight: 600; white-space: nowrap; letter-spacing: -.25px; }
.gh-foot-one.gh-here { background: #ffffff24; color: #fff; }
.gh-foot-one.gh-here .gh-foot-sign { color: var(--gh-accent); }
.gh-foot .gh-foot-one:is(.gh-on, .gpfocus) { outline: 0; background: #ffffff24; box-shadow: inset 0 0 0 2px #fff; }
/* where one is shows at once: nothing of the place before fades away */
.gh-foot *, .gh-tabs *, .gh-seg { transition: none !important; }
.gh-loose .gh-foot { position: sticky; bottom: 0; }
.gh-key { flex: none; font-size: calc(10px / var(--z, 1)); line-height: calc(14px / var(--z, 1)); font-weight: 600; padding: 0 5px; border: 1px solid #4a5262; border-radius: 4px; color: #a7b0bf; }
.gh-tabline { display: flex; align-items: center; justify-content: space-between; gap: 4px; min-width: 0; }
.gh-tabline .gh-tabs { flex: 0 1 auto; justify-content: flex-start; }
.gh-tabs { display: flex; min-width: 0; overflow-x: auto; scrollbar-width: none; gap: 1px; padding: 3px; margin: -3px 0; }
.gh-tabs::-webkit-scrollbar { display: none; }
.gh-tab { flex: none; display: flex; align-items: center; height: calc(26px / var(--z, 1)); padding: 0 calc(8px / var(--z, 1)); border-color: transparent; border-radius: calc(13px / var(--z, 1)); background: transparent; color: #a7b0bf; font-size: calc(11px / var(--z, 1)); line-height: calc(15px / var(--z, 1)); font-weight: 600; white-space: nowrap; }
.gh-tabs[data-more] { mask-image: linear-gradient(270deg, transparent 0, #000 34px); }
.gh-tabs[data-less] { mask-image: linear-gradient(90deg, transparent 0, #000 34px); }
.gh-tabs[data-less][data-more] { mask-image: linear-gradient(90deg, transparent 0, #000 34px, #000 calc(100% - 34px), transparent); }
.gh-tight .gh-tab { padding: 0 calc(5px / var(--z, 1)); font-size: calc(10.5px / var(--z, 1)); }
.gh-tight .gh-tabs { gap: 0; padding: 3px 2px; }
.gh-tab-on { background: #ffffff33; color: #fff; }
.gh-frame .gh-tab.gh-tab:is(.gh-on, .gpfocus) { box-shadow: 0 0 0 2px #fff; color: #fff; }
.gh-frame .gh-button { background: #ffffff29; border-color: transparent; }
.gh-frame .gh-list { gap: 7px !important; }
.gh-frame .gh-press:is(.gh-on, .gpfocus):not(.gh-main):not(.gh-foot-one), .gh-frame .gh-row:is(.gh-on, .gpfocus) { outline: 0; box-shadow: 0 0 0 2px #fff, 0 0 12px 3px color-mix(in srgb, var(--gh-accent) 55%, transparent); }
.gh-frame .gh-main:is(.gh-on, .gpfocus) { outline: 2px solid #fff; outline-offset: 2px; box-shadow: 0 0 14px 5px color-mix(in srgb, var(--gh-accent) 50%, transparent); }
.gh-frame .gh-row, .gh-frame .gh-press { scroll-margin-block: 8px; }
.gh-press { transition: transform .12s, filter .12s; }
.gh-press.gh-hit { transform: scale(.95); filter: brightness(1.35); }
.gh-press.gh-busy { pointer-events: none; position: relative; }
.gh-press.gh-busy > :not(.gh-busy-sign) { opacity: .08; }
.gh-busy-sign { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; border-radius: inherit; }
.gh-frame .gh-stick .gh-press { scroll-margin-block: 0; }
.gh-stick { position: sticky; top: 0; z-index: 4; margin: -4px -12px 0; padding: 4px 12px 5px; background: #0a0b12; background: linear-gradient(180deg, var(--gh-ground) 88%, transparent); }
.gh-n .gh-pill { display: flex; align-items: center; justify-content: center; gap: 7px; height: 32px; box-sizing: border-box; padding: 0 14px; border-radius: 16px; font-size: 12.5px; line-height: 16px; font-weight: 600; white-space: nowrap; min-width: 0; }
.gh-n .gh-box { box-sizing: border-box; padding: 8px 9px; border-radius: 11px; border: 1px solid #2b3043; background: var(--gh-card); display: flex; flex-direction: column; gap: 6px; }
.gh-n .gh-line1 { display: flex; align-items: center; gap: 9px; box-sizing: border-box; min-height: 42px; padding: 0 9px; border-radius: 10px; }
.gh-n .gh-act { height: 45px; padding: 0; border-radius: 10px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; font-size: 10.5px; line-height: 14px; font-weight: 600; white-space: nowrap; }
.gh-n .gh-cover { position: relative; padding: 0; overflow: hidden; border: 0; border-radius: 7px; }
.gh-n .gh-tag { display: inline-flex; align-items: center; gap: 4px; height: 21px; box-sizing: border-box; padding: 0 8px; border-radius: 11px; border: 1px solid #2b3043; background: #10121cb8; font-size: 11px; line-height: 15px; font-weight: 600; white-space: nowrap; flex: none; }
.gh-n .gh-seg { flex: 1; min-width: 0; height: 31px; padding: 0 2px; border-radius: 9px; display: flex; align-items: center; justify-content: center; font-size: 11.5px; line-height: 15px; font-weight: 600; white-space: nowrap; background: #ffffff12; border-color: transparent; }
.gh-n .gh-seg.gh-seg-on { background: #fff; color: #000; font-weight: 700; }
.gh-frame .gh-main, .gh-frame .gh-main * { color: #000 !important; font-weight: 700 !important; }
.gh-back { position: absolute; left: 0; right: 0; top: 0; overflow: hidden; pointer-events: none; }
.gh-back::after { content: ""; position: absolute; inset: 0; background: linear-gradient(180deg, transparent 30%, var(--gh-ground) 98%), linear-gradient(90deg, #0a0b12c4 0, #0a0b1280 45%, transparent 88%); }
.gh-n > :not(.gh-back):not(.gh-stick) { position: relative; }
.gh-said-here { position: fixed; z-index: 99999; pointer-events: none; animation: gh-drop 180ms ease-out; }
@keyframes gh-drop { from { opacity: 0; transform: translateY(-10px); } }
`;
