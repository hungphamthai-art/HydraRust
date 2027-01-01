import type { GameTrophies, Trophy } from "./trophies";

/** Game Hub's own challenges over the whole collection. Each is a ladder of
 * seven steps, counted again from the achievements that were proved: nobody
 * can tick one off, and none is counted among a game's own. */

export type Tier = "bronze" | "silver" | "gold" | "platinum" | "diamond" | "master" | "legend";
export const TIERS: Tier[] = ["bronze", "silver", "gold", "platinum", "diamond", "master", "legend"];
export const TIER_NAMES: Record<Tier, string> = {
  bronze: "Đồng",
  silver: "Bạc",
  gold: "Vàng",
  platinum: "Bạch kim",
  diamond: "Kim cương",
  master: "Bậc thầy",
  legend: "Huyền thoại",
};

export type Sign = "crown" | "gem" | "spark" | "flame" | "sword" | "books" | "bolt" | "mountain" | "road" | "target";

export interface Rung {
  tier: Tier;
  need: number;
  /** When it was reached; 0: nobody knows, null: not yet. */
  atMs: number | null;
}
export interface Ladder {
  id: string;
  sign: Sign;
  title: string;
  /** What the next step asks for. */
  text: string;
  have: number;
  /** Written after the number. */
  unit: string;
  rungs: Rung[];
  /** What counted, the newest first. */
  proof: string[];
}

/** One that counts: found by Game Hub, on the game's own list. */
const proved = (one: Trophy) => !!one.unlock && one.unlock.how === "detected" && !one.own && !one.hub && one.trust !== "manual" && one.way !== "hand" && one.way !== "hours";
const at = (one: Trophy) => one.unlock?.atMs ?? 0;
const own = (game: GameTrophies) => game.trophies.filter((one) => !one.own && !one.hub);
export const isWhole = (game: GameTrophies) => {
  const list = own(game);
  return game.complete && list.length > 0 && list.length === game.total && list.every(proved);
};
const DAY = 86_400_000;
const dayOf = (ms: number) => {
  const date = new Date(ms);
  return Math.floor((ms - date.getTimezoneOffset() * 60_000) / DAY);
};

/** What stands behind a number in a title: "God of War Ragnarök", "Hades II". */
export function seriesOf(title: string): string {
  const words = title
    .toLowerCase()
    .replace(/['’™®]/g, "")
    .replace(/[:–—-].*$/, "")
    .replace(/\b(remastered|remake|definitive|edition|complete|directors cut|part|episode|chapter|ragnarök|ragnarok|goty|the)\b/g, " ")
    .replace(/\b([ivx]+|\d+)\b/g, " ")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();
  return words.length >= 3 ? words : "";
}

/** `times`: one for each thing that counts, 0 where nobody knows when. */
function climb(needs: number[], times: number[], tiers = TIERS): Rung[] {
  // what has no day came at some time before: it counts first
  const sorted = [...times].sort((a, b) => a - b);
  return needs.map((need, n) => ({
    tier: tiers[n],
    need,
    atMs: sorted.length >= need ? sorted[need - 1] : null,
  }));
}
/** For a number that isn't a count of things. */
const reach = (needs: number[], have: number, when: (need: number) => number, tiers = TIERS): Rung[] =>
  needs.map((need, n) => ({ tier: tiers[n], need, atMs: have >= need ? when(need) : null }));

export function ladders(games: GameTrophies[]): Ladder[] {
  const all = games.flatMap((game) => own(game).filter(proved).map((one) => ({ game, one })));
  const newest = (list: { game: GameTrophies; one: Trophy }[]) => [...list].sort((a, b) => at(b.one) - at(a.one)).map(({ game, one }) => `${one.title}, ${game.title}`);
  const whole = games.filter(isWhole).map((game) => ({ game, atMs: own(game).every(at) ? Math.max(...own(game).map(at)) : 0 }));
  const wholeNames = [...whole].sort((a, b) => b.atMs - a.atMs).map((one) => one.game.title);
  const share = (most: number) => all.filter(({ one }) => typeof one.percent === "number" && one.percent > 0 && one.percent <= most);
  const rare = share(5);
  const rarest = share(1);

  const days = new Map<number, number[]>();
  for (const { one } of all) if (at(one)) days.set(dayOf(at(one)), [...(days.get(dayOf(at(one))) ?? []), at(one)]);
  // the longest run of days, and when each length was first reached
  const runs: number[] = [];
  let length = 0;
  let before = NaN;
  for (const [day, times] of [...days].sort((a, b) => a[0] - b[0])) {
    length = day === before + 1 ? length + 1 : 1;
    before = day;
    if (length > runs.length) runs.push(Math.min(...times));
  }
  const busiest = [...days.values()].sort((a, b) => b.length - a.length)[0] ?? [];
  const busy = [...busiest].sort((a, b) => a - b);

  const series = new Map<string, { title: string; atMs: number }[]>();
  for (const { game, atMs } of whole) {
    const name = seriesOf(game.title);
    if (name) series.set(name, [...(series.get(name) ?? []), { title: game.title, atMs }]);
  }
  const best = [...series.values()].sort((a, b) => b.length - a.length)[0] ?? [];

  const half = games
    .filter((game) => game.complete && game.total >= 5)
    .flatMap((game) => {
      const times = own(game).filter(proved).map(at).sort((x, y) => x - y);
      const need = Math.ceil(game.total / 2);
      return times.length >= need ? [times[need - 1]] : [];
    });

  // the hardest of a game that was finished to the last
  const hard = whole
    .map(({ game, atMs }) => ({ title: game.title, atMs, percent: Math.min(...own(game).map((one) => (one.percent && one.percent > 0 ? one.percent : 100))) }))
    .filter((one) => one.percent < 100)
    .sort((a, b) => a.percent - b.percent);
  const hardest = hard[0]?.percent;
  const HARD = [15, 10, 5, 3, 2, 1, 0.5];

  const long = whole
    .map(({ game, atMs }) => ({ title: game.title, atMs, days: own(game).every(at) ? Math.floor((atMs - Math.min(...own(game).map(at))) / DAY) : 0 }))
    .sort((a, b) => b.days - a.days);

  return [
    { id: "whole", sign: "crown", title: "Trọn vẹn", text: "Đạt toàn bộ thành tựu gốc của game", unit: "game", have: whole.length, rungs: climb([1, 2, 4, 7, 12, 20, 30], whole.map((one) => one.atMs)), proof: wholeNames },
    {
      id: "hard",
      sign: "mountain",
      title: "Đỉnh núi",
      text: "Đạt trọn bộ một game có thành tựu rất ít người đạt được",
      unit: "%",
      have: hardest ?? 100,
      rungs: HARD.map((need, n) => ({ tier: TIERS[n], need, atMs: hardest !== undefined && hardest <= need ? Math.min(...hard.filter((one) => one.percent <= need).map((one) => one.atMs)) : null })),
      proof: hard.map((one) => `${one.title}, khó nhất ${one.percent.toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%`),
    },
    { id: "rare", sign: "gem", title: "Hiếm có", text: "Thành tựu có tối đa 5% người chơi đạt", unit: "cái", have: rare.length, rungs: climb([1, 5, 15, 40, 80, 150, 300], rare.map(({ one }) => at(one))), proof: newest(rare) },
    { id: "rarest", sign: "spark", title: "Một phần trăm", text: "Thành tựu có tối đa 1% người chơi đạt", unit: "cái", have: rarest.length, rungs: climb([1, 3, 8, 15, 30, 60, 100], rarest.map(({ one }) => at(one))), proof: newest(rarest) },
    { id: "series", sign: "books", title: "Trọn dòng game", text: "Đạt trọn bộ nhiều game trong cùng một series", unit: "game", have: best.length, rungs: climb([2, 3, 4, 5, 6], best.map((one) => one.atMs), ["gold", "platinum", "diamond", "master", "legend"]), proof: best.map((one) => one.title) },
    { id: "streak", sign: "flame", title: "Chuỗi lửa", text: "Mỗi ngày đạt ít nhất một thành tựu, liên tiếp", unit: "ngày", have: runs.length, rungs: reach([2, 3, 5, 7, 10, 14, 21], runs.length, (need) => runs[need - 1]), proof: [] },
    { id: "day", sign: "bolt", title: "Ngày bùng nổ", text: "Số thành tựu nhiều nhất trong một ngày", unit: "cái", have: busy.length, rungs: reach([5, 10, 15, 20, 30, 40, 60], busy.length, (need) => busy[need - 1]), proof: busy.length ? [new Date(busy[0]).toLocaleDateString("vi-VN")] : [] },
    { id: "half", sign: "target", title: "Đa tài", text: "Đạt ít nhất một nửa thành tựu của nhiều game", unit: "game", have: half.length, rungs: climb([2, 5, 10, 15, 25, 40, 60], half), proof: [] },
    { id: "long", sign: "road", title: "Không bỏ cuộc", text: "Quay lại và đạt trọn bộ sau nhiều ngày", unit: "ngày", have: long[0]?.days ?? 0, rungs: reach([14, 30, 60, 90, 180, 365, 730], long[0]?.days ?? 0, (need) => Math.min(...long.filter((one) => one.days >= need).map((one) => one.atMs))), proof: long.filter((one) => one.days > 0).map((one) => `${one.title}, ${one.days} ngày`) },
  ];
}

export const reachedOf = (ladder: Ladder) => ladder.rungs.filter((one) => one.atMs !== null);
export const tierOf = (ladder: Ladder): Tier | undefined => reachedOf(ladder).pop()?.tier;
export const nextOf = (ladder: Ladder) => ladder.rungs.find((one) => one.atMs === null);
/** From the step before to the next one. */
export function partOf(ladder: Ladder): number {
  const next = nextOf(ladder);
  if (!next) return 1;
  // less is more there
  if (ladder.id === "hard") return ladder.have >= 100 ? 0 : Math.min(1, next.need / ladder.have);
  return Math.min(1, ladder.have / next.need);
}

/** The challenges of one game, as hard as its players found it. */
export interface Trial {
  id: string;
  sign: Sign;
  title: string;
  text: string;
  tier: Tier;
  have: number;
  need: number;
  atMs: number | null;
}
const tierFor = (percent: number): Tier => (percent <= 0.5 ? "legend" : percent <= 1 ? "master" : percent <= 3 ? "diamond" : percent <= 8 ? "platinum" : percent <= 20 ? "gold" : percent <= 40 ? "silver" : "bronze");

export function trials(game: GameTrophies | undefined): Trial[] {
  if (!game?.complete || game.total < 1) return [];
  const list = own(game);
  // two of one name, or some that are missing: nothing can be said of all
  if (list.length !== game.total || new Set(list.map((one) => one.name)).size !== list.length) return [];
  const last = (some: Trophy[]) => (some.every(proved) ? (some.every(at) ? Math.max(...some.map(at)) : 0) : null);
  const known = list.filter((one) => typeof one.percent === "number" && one.percent > 0);
  const least = known.length ? Math.min(...known.map((one) => one.percent!)) : 50;
  const out: Trial[] = [];
  const add = (id: string, sign: Sign, title: string, text: string, tier: Tier, some: Trophy[]) =>
    out.push({ id, sign, title, text, tier, have: some.filter(proved).length, need: some.length, atMs: last(some) });
  add("all", "crown", "Trọn bộ", "Đạt toàn bộ thành tựu gốc của game này", tierFor(least), list);
  for (const [most, id, title, tier] of [
    [10, "ten", "Vượt số đông", "gold"],
    [3, "three", "Nhóm ba phần trăm", "diamond"],
    [1, "one", "Nhóm một phần trăm", "master"],
  ] as const) {
    const some = known.filter((one) => one.percent! <= most);
    if (some.length >= (most === 10 ? 3 : 1) && some.length < list.length) add(id, most === 1 ? "spark" : "gem", title, `Đạt mọi thành tựu có tối đa ${most}% người chơi`, tier, some);
  }
  const hidden = list.filter((one) => one.hidden);
  if (hidden.length >= 3 && hidden.length < list.length) add("hidden", "target", "Không còn bí mật", "Đạt mọi thành tựu ẩn", "platinum", hidden);
  return out;
}
