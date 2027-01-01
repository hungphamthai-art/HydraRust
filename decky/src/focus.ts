import type { FocusSnapshot } from "./contracts";

/** Coming back to a page: the same row under the pad, at the same height. */

/** What a row is called: its own key, else its words. */
export const keyOf = (row: Element): string =>
  row.querySelector("[data-k]")?.getAttribute("data-k") ?? (row.textContent ?? "").replace(/\d+([.,:]\d+)*/g, "#").slice(0, 80);

export function take(routeKey: string, rows: Element[], at: number, scrollTop: number): FocusSnapshot {
  return { routeKey, at, itemKey: rows[at] ? keyOf(rows[at]) : "", scrollTop };
}

/** The row to stand on again: the one of that key next to where it was, else
 * the nearest place; -1: there is nothing yet. Pure, so that it can be
 * checked. */
export function find(keys: string[], was: Pick<FocusSnapshot, "itemKey" | "at">): number {
  if (!keys.length) return -1;
  let best = -1;
  keys.forEach((key, at) => {
    if (key === was.itemKey && (best < 0 || Math.abs(at - was.at) < Math.abs(best - was.at))) best = at;
  });
  return best >= 0 ? best : Math.max(0, Math.min(keys.length - 1, was.at));
}

/** After "Xem thêm": the first one that wasn't there before; undefined when
 * the page brought nothing new. */
export const firstNew = (before: string[], after: string[]): string | undefined => {
  const known = new Set(before);
  return after.find((one) => !known.has(one));
};
