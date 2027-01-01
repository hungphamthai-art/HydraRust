import { callable } from "./calls";
import { pcOf, play, remote, setBefore, tellRemote } from "./remote";
import type { Pc } from "./remote";

/** The Game Hub app on the PC, for what Moonlight and Sunshine can't do. */

export interface PcGame {
  id: string;
  title: string;
  steam: number | null;
  lastMs: number;
  running: boolean;
  lost: boolean;
}
export interface PcState {
  error?: string;
  locked?: boolean;
  games?: { id: string; title: string }[];
  stats?: { cpu: number | null; ramUsed: number; ramTotal: number; gpu: number | null; gpuC: number | null; gpuWatts: number | null; vramUsed: number | null };
  sound?: { level: number; mute: boolean } | null;
  held?: { before: { width: number; height: number }; during: { width: number; height: number } } | null;
  rights?: Record<string, boolean>;
  holds?: string[];
  atMs?: number;
}
const isKnown = callable<[uuid: string], { known: boolean }>("pc_known");
const meet = callable<[uuid: string], { code?: string; paired?: boolean; error?: string }>("pc_meet");
const met = callable<[], { stage: "waiting" | "accepted" | "refused" | "over"; error?: string }>("pc_met");
export const part = callable<[uuid: string], { error?: string }>("pc_part");
const asks = callable<[uuid: string, what: string, body: object | null], any>("pc_ask");
export const move = callable<[uuid: string, folder: string, path: string, here: string, up: boolean], { done?: boolean; path?: string; error?: string }>("pc_move");
export const stopMove = callable<[], void>("pc_move_stop");

const WHY: Record<string, string> = {
  silent: "Chưa nhận phản hồi từ Game Hub trên PC. Xem app có đang mở không.",
  "no-app": "Chưa thấy Game Hub trên PC. Mở app bản 1.8.0 trở lên, vào Điều khiển từ xa.",
  "pair-closed": "Trên PC mở Game Hub, vào Điều khiển từ xa và để trang đó mở.",
  "pair-later": "Nhập sai nhiều lần. Chờ 1 phút rồi thử lại.",
  "pair-busy": "PC đang ghép với thiết bị khác.",
  "not-paired": "PC đã hủy ghép thiết bị này. Ghép lại.",
  "other-pc": "Máy trả lời không phải PC đã ghép. Nếu vừa cài lại Game Hub thì ghép lại.",
  paused: "PC đang tạm ngừng điều khiển từ xa.",
  "no-right": "PC chưa cấp quyền này cho GPD. Bật trong Game Hub trên PC.",
  locked: "Windows đang chờ đăng nhập. Mở Desktop để đăng nhập.",
  "program-gone": "File chạy trên PC không còn ở chỗ cũ.",
  "no-size": "Màn hình PC không có chế độ 1080p.",
  "no-window": "Game chưa có cửa sổ để đóng. Thử lại sau ít giây.",
  "not-running": "Game không còn chạy.",
  "line-broke": "Mất kết nối giữa chừng. Kiểm tra lại trước khi bấm tiếp.",
  "file-there": "Chỗ đó đã có file cùng tên.",
  "read-only": "PC chỉ cho xem thư mục này.",
  "disk-full": "Không đủ chỗ trống.",
  damaged: "File chép sang bị hỏng nên đã bỏ. Thử lại.",
  "windows-refused": "Windows không cho làm việc này.",
  "already-moving": "Đang chép file khác, chờ xong đã.",
  stopped: "Đã dừng. Lần sau chép tiếp từ chỗ cũ.",
  already: "Lệnh vừa được gửi rồi.",
};
export const pcWhy = (code?: string) => WHY[code ?? ""] ?? `Chưa làm được (${code})`;

export const hub: { known: Record<string, boolean>; states: Record<string, PcState>; games: Record<string, PcGame[]>; code?: string } = { known: {}, states: {}, games: {} };
const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
export const ask = (uuid: string, what: string, body: object | null = null): Promise<any> => asks(uuid, what, body).catch((error) => ({ error: String(error) }));

export async function loadPc(uuid: string, list = false): Promise<void> {
  hub.known[uuid] = (await isKnown(uuid).catch(() => ({ known: false }))).known;
  if (hub.known[uuid]) {
    const [state, games] = await Promise.all([ask(uuid, "state"), list || !hub.games[uuid] ? ask(uuid, "library") : undefined]);
    hub.states[uuid] = { ...state, atMs: Date.now() };
    if (games?.games) hub.games[uuid] = games.games;
    if (state.error === "not-paired") hub.known[uuid] = false;
  }
  tellRemote();
}

/** Six digits are shown here and typed in at the PC. The answer: what to say. */
export async function pairPc(uuid: string, gone: () => boolean): Promise<{ good: boolean; text: string }> {
  const first = await meet(uuid).catch((error) => ({ error: String(error) }) as { error?: string; code?: string; paired?: boolean });
  if (first.paired) return { good: true, text: "Đã ghép từ trước." };
  if (!first.code) return { good: false, text: pcWhy(first.error) };
  hub.code = first.code;
  tellRemote();
  try {
    while (!gone()) {
      await wait(1500);
      const { stage } = await met().catch(() => ({ stage: "waiting" as const }));
      if (stage === "accepted") {
        await loadPc(uuid, true);
        return { good: true, text: "Đã ghép với Game Hub trên PC." };
      }
      if (stage !== "waiting") return { good: false, text: stage === "refused" ? "PC đã từ chối." : "Mã đã hết hạn. Bấm Ghép lại." };
    }
    return { good: false, text: "Đã dừng ghép." };
  } finally {
    hub.code = undefined;
    tellRemote();
  }
}

const wide = (pc: Pc) => !!pc.wish.wide;
/** Before the picture: the PC's screen gets the size of this one. A PC that
 * can't do that is streamed as it is, and that is no reason to stop. */
async function shape(pc: Pc): Promise<void> {
  if (!hub.known[pc.uuid] || wide(pc)) return;
  const fps = pc.wish.fps ?? (pc.wish.profile === "fast" ? 120 : 60);
  await ask(pc.uuid, "screen/begin", { width: 1920, height: 1080, hz: fps });
}
export const prepareScreen = async (uuid: string) => {
  const pc = pcOf(uuid);
  if (pc) await shape(pc);
};

/** A game of the PC's own library, whatever Sunshine lists. It is shown over
 * Sunshine's Desktop; one that runs is gone on with. */
export async function playPc(uuid: string, game: PcGame): Promise<void> {
  const pc = pcOf(uuid);
  const desktop = pc?.apps.find((one) => one.name.toLowerCase() === "desktop");
  if (!pc || !desktop) {
    remote.end = { good: false, text: "Trong Sunshine chưa có mục Desktop. Thêm lại mục đó rồi bấm Làm mới." };
    return tellRemote();
  }
  await play(uuid, desktop, {
    title: game.title,
    first: async () => {
      await shape(pc);
      // the app starts with Windows, a little after Sunshine
      for (let n = 0; ; n++) {
        const done = await ask(uuid, "launch", { id: game.id });
        if (!done.error) return undefined;
        // the user signs in on the picture, then starts it from here again
        if (done.error === "locked") return undefined;
        if (done.error !== "silent" || n >= 15) return pcWhy(done.error);
        await wait(3000);
      }
    },
  });
  void loadPc(uuid);
}

setBefore(async (uuid) => {
  await prepareScreen(uuid);
  return undefined;
});

/** While the picture is here the PC is told so; when it ended, for good, the
 * screen goes back. The PC does it by itself when nobody tells it. */
export function startPc(): () => void {
  let on: string | undefined;
  const timer = setInterval(() => {
    const now = remote.streaming?.uuid;
    if (now && hub.known[now]) {
      on = now;
      void ask(now, "screen/beat");
    } else if (on && !now && !remote.job) {
      void ask(on, "screen/end").then(() => loadPc(on ?? ""));
      on = undefined;
    }
  }, 20_000);
  return () => clearInterval(timer);
}
export const giveBack = (uuid: string) => ask(uuid, "screen/end");
