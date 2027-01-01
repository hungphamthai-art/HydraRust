import type { ReactNode } from "react";
import { LuAlertCircle, LuBan, LuCheckCircle2, LuCircleDashed } from "react-icons/lu";

import type { Filed, Support, Whole } from "./data";
import { AMBER, GREEN, SUB } from "./kit";

/** Whether a game's achievements reach Game Hub, in words. */
interface Words {
  /** A few words: in lists and popups. */
  short: string;
  long: string;
  color: string;
}
export function supportWords(one?: Support): Words | undefined {
  switch (one?.step) {
    case "works":
      return { short: "Thành tựu: đang ghi", long: "Chỉ báo khi nhận được dữ liệu mở khóa.", color: GREEN };
    case "ready":
      return {
        short: "Thành tựu: sẵn sàng, chưa có lần ghi nào",
        long: "Đã thấy bộ ghi. Cần kiểm tra sau khi chơi.",
        color: GREEN,
      };
    case "live":
      return { short: "Thành tựu: nhận lúc đang chơi", long: "Chỉ báo khi nhận được dữ liệu mở khóa.", color: GREEN };
    case "on-windows":
      return {
        short: "Thành tựu: chỉ nhận trên PC",
        long: "Game này nhận được thành tựu khi chơi trên PC.",
        color: AMBER,
      };
    case "off":
      return {
        short: "Thành tựu: chưa bật ghi",
        long: "Còn một bước để nhận thành tựu của game này.",
        color: AMBER,
      };
    case "none":
      return {
        short: "Thành tựu: chưa nhận được",
        long: "Chưa nhận được thành tựu của game này. Có vài cách bên dưới.",
        color: AMBER,
      };
    case "without":
      return { short: "Game không có thành tựu", long: "Trên Steam, game này không có thành tựu.", color: SUB };
    default:
      return undefined;
  }
}

const SAVE: Words = {
  short: "Thành tựu: đọc từ save",
  long: "Chỉ tính những điều kiện đọc được từ save.",
  color: GREEN,
};

/** Steam's own are Steam's to count. */
export function supportOf(game: Whole, all: Record<number, Support>): Words | undefined {
  if (game.steams) return { short: "Steam tự ghi", long: "Game mua trên Steam. Steam mở khóa, app lấy về đây.", color: GREEN };
  const source = game.trophies?.source;
  if (source && source !== "Steam") {
    return { short: "Thành tựu: tự nhận", long: `${source} ghi, app lấy về đây.`, color: GREEN };
  }
  const steam = game.steam ?? game.trophies?.steam;
  const step = steam ? all[steam]?.step : undefined;
  // some were read already: whatever else is known, it does work
  if (game.trophies?.trophies.some((one) => one.unlock?.how === "detected" && one.way !== "save" && one.way !== "hours" && !one.hub && !one.own)) {
    return { short: "Thành tựu: đang ghi", long: "Đã đọc được thành tựu của game này.", color: GREEN };
  }
  const works = step === "works" || step === "ready" || step === "live";
  if (!works && game.trophies?.trophies.some((one) => one.way === "save")) return SAVE;
  if (!steam) {
    return { short: "Chưa biết là game nào", long: "App chưa biết đây là game nào trên Steam. Chọn đúng game ở cuối trang.", color: AMBER };
  }
  return supportWords(all[steam]);
}

/** How far a game's achievements are known to work:
 * `proven`: one was received already; `ready`: all is there, none came yet;
 * `step`: the user has one thing to do; `no`: this copy has nothing to read;
 * `none`: the game has no achievements. */
export type Mark = "proven" | "ready" | "step" | "no" | "none";
export interface Track {
  mark: Mark;
  /** Two words at most, beside the sign. */
  short: string;
  /** One sentence, for who presses it. */
  long: string;
  /** What writes them down: as the copy calls it. */
  writer?: string;
}
export const MARKS: Record<Mark, { color: string; icon: ReactNode; name: string }> = {
  proven: { color: "#7ee2a8", icon: <LuCheckCircle2 />, name: "Đã ghi cúp" },
  ready: { color: "#8fc7ff", icon: <LuCircleDashed />, name: "Đọc được" },
  step: { color: AMBER, icon: <LuAlertCircle />, name: "Đang chờ bật" },
  no: { color: "#8b93a3", icon: <LuBan />, name: "Không đọc được" },
  none: { color: "#8b93a3", icon: <LuBan />, name: "Không có cúp" },
};
export function trackOf(game: Whole, all: Record<number, Support>, filed?: Filed): Track | undefined {
  const track = (mark: Mark, long: string, short = MARKS[mark].name, writer?: string): Track => ({ mark, short, long, writer });
  if (game.steams) return track("proven", "Game mua trên Steam. Steam mở cúp, app lấy về.", "Steam");
  const steam = game.steam ?? game.trophies?.steam;
  if (!steam) return track("step", "App chưa biết đây là game nào nên chưa có danh sách cúp.", "Chọn game");
  const step = all[steam]?.step;
  if (step === "without") return track("none", "Trên Steam, game này không có cúp.");
  const reached = game.trophies?.trophies.filter((one) => one.unlock?.how === "detected" && !one.hub && !one.own) ?? [];
  const record = filed?.records.filter((one) => one.state !== "folder").sort((a, b) => b.modified - a.modified)[0];
  const keeper = filed?.keepers.find((one) => one.read);
  const writer = record?.engine ?? keeper?.name.split(",").pop()?.trim();
  if (reached.length) return track("proven", `Đã nhận ${reached.length} cúp thật từ game này.`, undefined, writer);
  if (record?.state === "several") return track("step", "Nhiều hồ sơ cùng có file cúp. Chọn hồ sơ của bạn để app đọc.", "Chọn hồ sơ", writer);
  if (record && ["binary", "unknown", "large"].includes(record.state)) return track("no", "Có file cúp nhưng ở dạng app chưa đọc được.", "Lỗi đọc", writer);
  if (step === "off") return track("step", "Thiếu danh sách cúp. App tự tải khi có mạng, hoặc bấm Bật ngay.", undefined, writer);
  if (record?.state === "signals") return track("ready", "File có cúp đã đạt nhưng chưa ghép được với danh sách. App giữ lại và tự ghép khi có danh sách.", "Chờ ghép cúp", writer);
  if (record) return track("ready", "File cúp đọc được, đang là 0 cúp. Chờ cúp thật đầu tiên.", undefined, writer);
  if (step === "live") return track("ready", "App nhận cúp ngay lúc chơi. Mở game từ Steam để nhận được.", "Lúc chơi");
  if ((step === "works" || step === "ready") && (writer || !filed)) return track("ready", "Bộ ghi cúp đã có. File hiện ra khi bạn mở cúp đầu tiên.", "Đang dò", writer);
  if (game.trophies?.trophies.some((one) => one.way === "save")) return track("ready", "App tính cúp từ file save.", "Theo save");
  if (filed && !filed.program) return track("step", "Steam đang trỏ tới file chạy không còn ở đó.", "Sửa EXE");
  if (step === "on-windows") return track("no", "Game này chỉ nhận được cúp khi chơi trên PC.", "Chỉ trên PC");
  if (filed?.keepers.some((one) => !one.read || one.name === "Uplay")) return track("no", "Đã tìm ở bốn chỗ của Ubisoft, chưa có file cúp nào. App sẽ xem lại sau mỗi lần chơi.", "Chưa có nguồn");
  if (step || (filed && Object.keys(all).length)) return track("no", "Bản này không kèm bộ ghi cúp nên không có gì để đọc.");
  return undefined;
}
/** How many, as far as it is known: a list alone doesn't say that none was
 * reached. */
export function cupsOf(game: Whole, track?: Track, filed?: Filed): string {
  const own = game.trophies;
  if (!own) return "Chưa có";
  if (!own.complete) return `${own.unlocked}`;
  const read = own.unlocked > 0 || track?.mark === "proven" || filed?.records.some((one) => one.state === "empty" || one.state === "signals");
  return `${read ? own.unlocked : "—"}/${own.total}`;
}
/** The sign alone, or with its word. */
export function MarkSign({ track, word, size = 14 }: { track?: Track; word?: boolean; size?: number }) {
  const mark = track && MARKS[track.mark];
  return (
    <span style={{ display: "inline-flex", alignItems: "center", gap: "5px", flex: "none", color: mark?.color ?? "#8b93a3", fontSize: `${size}px`, lineHeight: "16px" }}>
      {mark?.icon ?? <LuCircleDashed />}
      {word && <span style={{ fontSize: "11.5px", fontWeight: 600, whiteSpace: "nowrap" }}>{track?.short ?? "Đang xem"}</span>}
    </span>
  );
}

/** `yes`: read; `no`: not yet; `none`: it has none; nothing: not looked at. */
export function reads(game: Whole, all: Record<number, Support>): "yes" | "no" | "none" | undefined {
  const color = supportOf(game, all)?.color;
  return color === GREEN ? "yes" : color === AMBER ? "no" : color ? "none" : undefined;
}
