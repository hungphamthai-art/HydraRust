/** What the parts of Game Hub say to each other about one game, one time it
 * ran, and one piece of work. */

/** How one time a game ran ended for its save; from companion.rs. */
export interface Finished {
  session: string;
  job: string;
  game: string | null;
  title: string;
  steam: number | null;
  shortcut: number | null;
  status: "synced" | "unchanged" | "conflict" | "offline" | "failed" | "no-save" | "not-ours";
  revision: string | null;
  /** The newest version on Drive is what is on this device. */
  verifiedRemote: boolean;
  message: string | null;
}
export interface Job {
  session: string;
  job: string;
  game: string | null;
  title: string;
}

/** Where the pad stood on a page that was left. */
export interface FocusSnapshot {
  routeKey: string;
  itemKey: string;
  /** Its place among the rows, when the row itself is gone. */
  at: number;
  scrollTop: number;
}

export type Backend = "off" | "mako" | "xefg" | "xemfg-mod";
export type Upscale = "native" | "fsr4" | "fsr3" | "xess";
/** What OptiScaler is told besides; without a number it decides itself. */
/** Where the frames to go on from are taken in the game. */
export type Source = "dlss" | "fsr" | "upscaler";
/** As `TUNES` in gamehub_graphics.py; what is missing OptiScaler decides. */
export interface Tuning {
  source?: Source;
  sharp?: number;
  shader?: string;
  motion?: number;
  contrast?: number;
  ratio?: number;
  model?: number;
  preset?: number;
  velocity?: number;
  over?: number;
  mip?: number;
  aniso?: number;
  exposure?: boolean;
  dynamic?: number;
  stillUi?: boolean;
  noHudless?: boolean;
  hudfix?: number;
  ahead?: number;
  borderless?: boolean;
  showFg?: boolean;
  fps?: number;
  reflex?: number;
  vsync?: boolean;
  hdr?: boolean;
  hdr10?: boolean;
  meter?: number;
  meterAt?: number;
  menu?: number;
  spoof?: string;
  vram?: number;
}
export interface GraphicsProfile {
  extra?: Tuning;
  source?: Source;
  status: "off" | "pending" | "moved" | "installed-unverified" | "active-verified";
  fg: Backend;
  sr: Upscale;
  multiplier: number;
  receiptId?: string;
  installId?: string;
  /** The most frames for one that the last start said it can make. */
  most?: number;
  model?: string;
  /** Changed in OptiScaler's own menu, in the game. */
  inGame?: boolean;
  atMs?: number;
  oldOptions?: string;
  newOptions?: string;
  proxy?: string;
  evidence?: string[];
  verifiedAtMs?: number;
}
