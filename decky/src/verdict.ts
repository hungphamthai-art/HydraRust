/** Whether this very copy of a game writes its achievements down. Only what
 * was seen counts as sure: one that came (yes), or one the user reached in the
 * game and nothing was written for (no). All else is likely, and says so. */

export interface Ground {
  prefix?: boolean;
  writable?: boolean;
  free?: number;
  /** Which copy of the game it is. */
  copy?: string;
}
export interface Facts {
  /** Real ones of this copy that were received. */
  received: number;
  /** The same, when the trial began. */
  before?: number;
  /** Another copy was here before: what came until then says nothing of this. */
  changed?: boolean;
  /** What keeps them in this copy, as its files say. */
  keeper?: string;
  /** Game Hub can read what that one writes. */
  readable: boolean;
  /** It has its list: without it nothing is written. */
  list: boolean;
  /** A file of it, when it was written last. */
  fileMs?: number;
  /** In the file are some that were reached. */
  fileHas?: boolean;
  ground: Ground;
  /** When the trial began, how long the game ran since. */
  startMs?: number;
  playedMs?: number;
  /** The user says: I got that one in the game, just now. */
  reachedMs?: number;
}
export type Sure = "yes" | "no" | "likely" | "unlikely" | "waiting";
export interface Verdict {
  sure: Sure;
  title: string;
  text: string;
  /** What to do with this copy. */
  advice: string;
}

const MINUTES = 60_000;

export function judge(one: Facts): Verdict {
  if (one.received > (one.before ?? 0) || (one.before === undefined && one.received > 0)) {
    return { sure: "yes", title: "Chắc chắn ghi được", text: `Đã nhận ${one.received} cúp thật từ bản này.`, advice: "Giữ bản này." };
  }
  if (one.received > 0 && !one.changed) {
    return { sure: "yes", title: "Chắc chắn ghi được", text: `Bản này từng ghi ${one.received} cúp thật.`, advice: "Giữ bản này." };
  }
  // the file was written by the game itself, and holds one
  if (one.fileHas && one.readable && (!one.changed || (one.fileMs ?? 0) > (one.startMs ?? 0))) {
    return { sure: "yes", title: "Chắc chắn ghi được", text: "Trong file của game đã có cúp thật.", advice: "Giữ bản này. Nếu chưa hiện ra, bấm Tải danh sách." };
  }
  if (one.ground.prefix && one.ground.writable === false) {
    return { sure: "waiting", title: "Đang bị chặn ghi", text: "Thư mục lưu cúp bị khóa, game không ghi được.", advice: "Chưa cần đổi bản. Mở khóa thư mục rồi thử lại." };
  }
  if (one.ground.prefix && one.ground.free !== undefined && one.ground.free < 50 << 20) {
    return { sure: "waiting", title: "Ổ đĩa đầy", text: "Không còn chỗ để ghi cúp.", advice: "Chưa cần đổi bản. Dọn ổ rồi thử lại." };
  }
  // reached in the game, a minute went by, and nothing came
  if (one.reachedMs) {
    const written = !!one.fileMs && one.fileMs >= one.reachedMs && one.fileMs <= one.reachedMs + 2 * MINUTES;
    if (written && !one.readable) return { sure: "waiting", title: "File thay đổi, chưa đọc được cúp", text: "File cúp đổi đúng lúc bạn đạt cúp, nhưng ở dạng app chưa hiểu.", advice: "Giữ bản này. Gửi file ghi lỗi để thêm cách đọc." };
    if (written) return { sure: "likely", title: "Game vừa ghi file", text: "File cúp đổi đúng lúc bạn đạt cúp, app đang đọc.", advice: "Chờ một phút rồi bấm Kiểm tra lại." };
    return { sure: "waiting", title: "Chưa thấy cúp mới", text: "Có thể game chỉ ghi khi thoát hoặc đang dùng hồ sơ khác.", advice: one.keeper && !one.list ? "Bật ghi cúp rồi thử lại." : "Thoát game, kiểm tra đúng tài khoản rồi quét lại." };

  }
  if (!one.keeper) {
    return (one.playedMs ?? 0) >= 10 * MINUTES
      ? { sure: "unlikely", title: "Gần như không ghi", text: "Bản này không có bộ ghi cúp, chơi rồi cũng không thấy file nào.", advice: "Nên đổi bản khác, hoặc đạt thử cúp bên dưới cho chắc." }
      : { sure: "unlikely", title: "Khó ghi được", text: "Không thấy bộ ghi cúp nào đi kèm bản này.", advice: "Nên đổi bản khác nếu bạn cần cúp." };
  }
  if (!one.readable) return { sure: "unlikely", title: "App chưa đọc được", text: `Bản này dùng ${one.keeper}, app chưa đọc được loại này.`, advice: "Muốn có cúp trong app thì đổi bản khác." };
  if (!one.list) return { sure: "waiting", title: "Thiếu danh sách cúp", text: `Có bộ ghi ${one.keeper} nhưng thiếu danh sách nên chưa ghi.`, advice: "Chưa cần đổi bản. Bấm Bật ngay." };
  return { sure: "likely", title: "Nhiều khả năng ghi được", text: `Có đủ bộ ghi ${one.keeper} và danh sách cúp.`, advice: "Đạt một cúp dễ để chắc chắn." };
}

interface One {
  name: string;
  title: string;
  description: string;
  hidden: boolean;
  percent?: number;
  unlock: unknown;
  hub?: boolean;
  own?: boolean;
  way?: string;
}
/** The one most players have and this one hasn't: the quickest proof. */
export const easiest = <T extends One>(list: T[]): T | undefined =>
  list.filter((one) => !one.unlock && !one.hidden && !one.hub && !one.own && one.percent !== undefined).sort((a, b) => b.percent! - a.percent!)[0];
