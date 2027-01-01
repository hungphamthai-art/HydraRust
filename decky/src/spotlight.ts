import type { GameTrophies, Trophy } from "./trophies";

/** One achievement to remember, another each time. What is rare or was
 * reached lately comes more often, what was shown before doesn't come back
 * soon. */

export interface Pick {
  game: GameTrophies;
  trophy: Trophy;
}
export const idOf = ({ game, trophy }: Pick) => `${game.key}/${trophy.name}`;
const MOST_SHOWN = 60;

export function pickOne(all: Pick[], shown: string[], chance = Math.random, nowMs = Date.now()): Pick | undefined {
  if (!all.length) return undefined;
  // never more than what leaves a choice
  const recent = new Set(shown.slice(0, Math.min(MOST_SHOWN, Math.floor(all.length * 0.7))));
  const fresh = all.filter((one) => !recent.has(idOf(one)));
  const list = fresh.length ? fresh : all;
  // a game with hundreds of them doesn't push the others out
  const count = new Map<string, number>();
  for (const one of list) count.set(one.game.key, (count.get(one.game.key) ?? 0) + 1);
  const weight = ({ game, trophy }: Pick) => {
    const { percent } = trophy;
    const rare = typeof percent !== "number" ? 1 : percent < 5 ? 3 : percent < 15 ? 2 : percent < 40 ? 1.3 : 1;
    const days = trophy.unlock?.atMs ? (nowMs - trophy.unlock.atMs) / 86_400_000 : 999;
    return ((rare * (days < 14 ? 1.6 : 1)) / Math.sqrt(count.get(game.key) ?? 1)) * (trophy.icon ? 1 : 0.4);
  };
  let at = chance() * list.reduce((sum, one) => sum + weight(one), 0);
  for (const one of list) {
    at -= weight(one);
    if (at <= 0) return one;
  }
  return list[list.length - 1];
}

const SHOWN = "gh-spotlight";
export function shownBefore(): string[] {
  try {
    const list = JSON.parse(localStorage.getItem(SHOWN) ?? "[]");
    return Array.isArray(list) ? list : [];
  } catch {
    return [];
  }
}
export function remember(one: Pick): void {
  try {
    localStorage.setItem(SHOWN, JSON.stringify([idOf(one), ...shownBefore().filter((other) => other !== idOf(one))].slice(0, MOST_SHOWN)));
  } catch {
    // for this time only
  }
}
