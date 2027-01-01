import type { Page } from "./parts";

/** The six places at the foot of the panel, each with its own way back. */

export type Place = "home" | "library" | "discover" | "saves" | "trophies" | "tools";
export const ORDER: Place[] = ["home", "library", "discover", "saves", "trophies", "tools"];
const isPlace = (name: string): name is Place => (ORDER as string[]).includes(name);

/** Where the user is, kept while the menu is closed. Pure, so that it can be
 * checked. */
export interface Ways {
  now: Place;
  trails: Record<Place, Page[]>;
}
export const begin = (): Ways => ({
  now: "home",
  trails: Object.fromEntries(ORDER.map((name) => [name, [{ name }]])) as unknown as Record<Place, Page[]>,
});
export const pageOf = (ways: Ways): Page => ways.trails[ways.now][ways.trails[ways.now].length - 1];
export function goTo(ways: Ways, page: Page): Ways {
  // one of the six is a place, not a step
  if (isPlace(page.name)) return { now: page.name, trails: { ...ways.trails, [page.name]: [page] } };
  return { ...ways, trails: { ...ways.trails, [ways.now]: [...ways.trails[ways.now], page] } };
}
export const turnTo = (ways: Ways, now: Place): Ways =>
  // pressed again: to its beginning
  now === ways.now ? { ...ways, trails: { ...ways.trails, [now]: ways.trails[now].slice(0, 1) } } : { ...ways, now };
export const beside = (ways: Ways, by: 1 | -1): Ways => {
  const at = ORDER.indexOf(ways.now);
  return { ...ways, now: ORDER[(at + by + ORDER.length) % ORDER.length] };
};
/** undefined: there is nothing before it, B is Decky's. */
export function goBack(ways: Ways): Ways | undefined {
  const trail = ways.trails[ways.now];
  if (trail.length > 1) return { ...ways, trails: { ...ways.trails, [ways.now]: trail.slice(0, -1) } };
  return ways.now === "home" ? undefined : { ...ways, now: "home" };
}
/** The last page becomes another one: B goes to what was before it. */
export const instead = (ways: Ways, page: Page): Ways => ({ ...ways, trails: { ...ways.trails, [ways.now]: [...ways.trails[ways.now].slice(0, -1), page] } });
