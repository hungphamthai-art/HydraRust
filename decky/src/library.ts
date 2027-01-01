import type { Whole } from "./data";

/** What the library shows, and in which order. Without pictures or the
 * Steam client, so that it can be checked. */

export const fold = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/đ/g, "d")
    .replace(/Đ/g, "D")
    .toLowerCase()
    .replace(/['’™®]/g, "")
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

const ROMAN: Record<string, string> = { ii: "2", iii: "3", iv: "4", v: "5", vi: "6", vii: "7", viii: "8", ix: "9" };
const words = (text: string) => fold(text).split(" ").filter(Boolean).map((word) => ROMAN[word] ?? word);

/** "rdr2", "gta5", "tlou": the first letters, numbers whole. */
const letters = (list: string[]) => list.map((word) => (/^\d+$/.test(word) ? word : word[0])).join("");

/** Whether two words differ by one letter: missing, added, other, or two
 * that changed places. */
export function near(a: string, b: string): boolean {
  if (a === b) return true;
  if (Math.min(a.length, b.length) < 4 || Math.abs(a.length - b.length) > 1) return false;
  let at = 0;
  while (at < a.length && at < b.length && a[at] === b[at]) at++;
  const [restA, restB] = [a.slice(at), b.slice(at)];
  if (restA.slice(1) === restB.slice(1) || restA.slice(1) === restB || restA === restB.slice(1)) return true;
  return restA.length > 1 && restA[0] === restB[1] && restA[1] === restB[0] && restA.slice(2) === restB.slice(2);
}

/** How well a title answers; 0: not at all. */
export function score(title: string, asked: string): number {
  const [own, wanted] = [words(title), words(asked)];
  if (!wanted.length) return 1;
  const [whole, text] = [own.join(" "), wanted.join(" ")];
  if (whole === text) return 100;
  if (whole.startsWith(text)) return 80;
  if (whole.replace(/ /g, "").includes(text.replace(/ /g, "")) && text.length > 1) return 60;
  if (wanted.length === 1 && text.length > 1 && letters(own).startsWith(text)) return 50;
  const starts = (list: string[], among: string[]) => list.every((word) => among.some((one) => one.startsWith(word)));
  if (starts(wanted, own)) return 40;
  // "ac shadows": the first letters of its first words, then the rest
  const count = wanted[0].length;
  if (count > 1 && letters(own.slice(0, count)) === wanted[0] && starts(wanted.slice(1), own.slice(count))) return 35;
  return wanted.every((word) => own.some((one) => one.startsWith(word) || near(one, word) || near(one.slice(0, word.length), word))) ? 20 : 0;
}

export interface Lists {
  pinned?: string[];
  hidden?: string[];
  /** The user's own collections: a name, and the keys of its games. */
  sets?: Record<string, string[]>;
}
/** The groups there are, the user's own right after the favourites. */
export const groupsOf = (lists: Lists): [Group, string][] => [
  ...GROUPS.slice(0, 2),
  ...Object.keys(lists.sets ?? {}).map((name): [Group, string] => [`set:${name}`, name]),
  ...GROUPS.slice(2),
];
export const isPinned = (lists: Lists, game: Whole) => !!lists.pinned?.includes(game.key);

const played = (game: Whole) => (game.steams?.minutes ? game.steams.minutes * 60000 : (game.play?.totalMs ?? 0));
const lastMs = (game: Whole) => Math.max(game.play?.lastMs ?? 0, game.steams?.lastMs ?? 0);
/** Of its own achievements, when all of them are known. */
export function part(game: Whole): number | undefined {
  const own = game.trophies;
  return own?.complete && own.total > 0 ? own.unlocked / own.total : undefined;
}

export type Group = "all" | "here" | "look" | "pinned" | "now" | "new" | "almost" | "whole" | "noexe" | "noread" | "nosave" | "noart" | "gone" | "cloud" | "get" | `set:${string}`;
export const GROUPS: [Group, string][] = [
  ["all", "Tất cả"],
  ["pinned", "Yêu thích"],
  ["here", "Đã cài"],
  ["cloud", "Cloud"],
  ["get", "Chưa cài"],
  ["now", "Chơi trong 2 tuần"],
  ["new", "Chưa chơi"],
  ["almost", "Gần đủ thành tựu"],
  ["whole", "Đã đủ thành tựu"],
  ["look", "Save cần xác nhận"],
  ["nosave", "Chưa nhận diện save"],
  ["noread", "Chưa đọc được thành tựu"],
  ["noexe", "Chưa chọn EXE"],
  ["noart", "Chưa khớp với Steam"],
  ["gone", "Từ thiết bị khác"],
];
const TWO_WEEKS = 14 * 86_400_000;

export interface Knows {
  /** Its save waits for the user. */
  look: (game: Whole) => boolean;
  /** Nothing of it tells its achievements. */
  unread: (game: Whole) => boolean;
  nowMs: number;
}
export function belongs(group: Group, game: Whole, lists: Lists, knows: Knows): boolean {
  const done = part(game);
  if (group.startsWith("set:")) return !!lists.sets?.[group.slice(4)]?.includes(game.key);
  switch (group) {
    case "noart":
      return !game.steam;
    case "pinned":
      return isPinned(lists, game);
    case "here":
      return game.installed;
    case "cloud":
      return !!game.save?.versions?.length;
    case "get":
      return !!game.owned && !game.installed && !game.download;
    case "gone":
      return !game.installed && !game.download && !game.owned;
    case "now":
      return knows.nowMs - lastMs(game) < TWO_WEEKS;
    case "new":
      return game.installed && !played(game) && !lastMs(game);
    case "almost":
      return done !== undefined && done >= 0.7 && done < 1;
    case "whole":
      return done === 1;
    case "look":
      return knows.look(game);
    case "nosave":
      return game.installed && !game.steams && !game.save?.localFiles;
    case "noread":
      return game.installed && knows.unread(game);
    case "noexe":
      return !!game.download && ["done", "ready"].includes(game.download.step) && !game.shortcut;
    default:
      return true;
  }
}

export type Order = "usual" | "recent" | "name" | "hours" | "part" | "rare" | "save";
export const ORDERS: [Order, string][] = [
  ["usual", "Mặc định"],
  ["recent", "Mới chơi"],
  ["name", "Tên A–Z"],
  ["hours", "Giờ chơi"],
  ["part", "Tiến độ thành tựu"],
  ["rare", "Thành tựu hiếm nhất"],
  ["save", "Save cần xác nhận trước"],
];

/** The fewest players that have one of those reached. */
const rarest = (game: Whole) =>
  Math.min(101, ...(game.trophies?.trophies ?? []).filter((one) => one.unlock && one.percent).map((one) => one.percent!));
const WAITS = ["conflict", "needs-confirmation", "local-newer"];
const waits = (game: Whole) => (game.save ? (WAITS.indexOf(game.save.status) + 4) % 4 : game.missing ? 3 : 4);

export function sorted(list: Whole[], order: Order, lists: Lists): Whole[] {
  const by: Record<string, (a: Whole, b: Whole) => number> = {
    recent: (a, b) => lastMs(b) - lastMs(a),
    name: (a, b) => a.title.localeCompare(b.title, "vi", { numeric: true }),
    hours: (a, b) => played(b) - played(a),
    rare: (a, b) => rarest(a) - rarest(b),
    save: (a, b) => waits(a) - waits(b),
    part: (a, b) => (part(b) ?? -1) - (part(a) ?? -1),
  };
  const out = by[order] ? [...list].sort(by[order]) : [...list];
  // the user's favourites first, whatever the order: sort keeps the rest
  return out.sort((a, b) => Number(isPinned(lists, b)) - Number(isPinned(lists, a)));
}

export function choose(list: Whole[], asked: string, group: Group, order: Order, lists: Lists, knows: Knows): Whole[] {
  const text = asked.trim();
  const inside = list.filter((game) => belongs(group, game, lists, knows));
  if (!text) return sorted(inside, order, lists);
  return inside
    .map((game) => [game, score(game.title, text)] as const)
    .filter(([, points]) => points > 0)
    .sort((a, b) => b[1] - a[1])
    .map(([game]) => game);
}
