import { callable } from "./calls";

export interface Trophy {
  name: string;
  title: string;
  description: string;
  icon: string;
  hidden: boolean;
  points?: number;
  percent?: number;
  unlock: { atMs: number; how: "detected" | "manual"; proof?: string } | null;
  device: string;
  own: boolean;
  /** Game Hub's own, not of the game's list. */
  hub?: boolean;
  /** `platinum`, `gold`, `silver`, `bronze`: as its maker said. */
  rarity?: string;
  have?: number;
  need?: number;
  /** Who unlocks it: the list's keeper, a save, the hours, or the user. */
  /** How sure it is, once it is unlocked. */
  trust?: "verified" | "detected" | "reconstructed" | "manual";
  way?: "keeper" | "save" | "hours" | "hand";
}
export interface GameTrophies {
  key: string;
  title: string;
  steam: number | null;
  /** Of the game's own list, or of Game Hub's where it has none. */
  unlocked: number;
  total: number;
  points: number;
  /** The whole list is known, not only what was reached. */
  complete: boolean;
  /** `Steam`, `RPCS3`, …; empty: files of the game. */
  source?: string;
  ways?: { title: string; text: string; url?: string }[];
  trophies: Trophy[];
}

export const scanTrophies = callable<[], { news?: { trophies: unknown[] }[]; error?: string }>("scan_trophies");
export const learnTrophies = callable<[title: string, steam: number], { count?: number; error?: string }>(
  "learn_trophies",
);
