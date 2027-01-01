import { turnAllOn } from "./autocups";
import { callable } from "./calls";
import { freshen, games, loadDownloads, loadSaves, loadSupport, state } from "./data";
import type { Check, Result } from "./health";
import { recentFaults, recording } from "./recorder";
import { NEEDS_USER, ago, size, sync } from "./shared";
import { frontOf } from "./steamtime";
import { trackFor } from "./track";
import { UI_VERSION } from "./version";
import { pagesWindow } from "./popup";
import { WAY, check as checkPc, loadRemote, remote } from "./remote";

const UI = UI_VERSION;
interface Tasked { task: string; title: string; step: string; part: number | null; speed?: number | null; note?: string | null; error?: string | null }
let heap: number | undefined;
/** Two seconds of the page as it is drawn. */
async function frames(): Promise<{ rate: number; late: number; count: number; worst: number } | undefined> {
  const page = pagesWindow() ?? window;
  const times: number[] = [];
  const end = performance.now() + 4000;
  await new Promise<void>((done) => {
    const stop = setTimeout(done, 4200);
    const look = () => {
      times.push(performance.now());
      if (times.length > 400 || times[times.length - 1] - times[0] > 2000 || performance.now() > end) {
        clearTimeout(stop);
        return done();
      }
      page.requestAnimationFrame(look);
    };
    page.requestAnimationFrame(look);
  });
  if (times.length < 20) return undefined;
  const gaps = times.slice(1).map((one, at) => one - times[at]).sort((a, b) => a - b);
  const usual = gaps[Math.floor(gaps.length / 2)];
  return { rate: Math.round(1000 / usual), late: gaps.filter((one) => one > usual * 1.8).length, count: gaps.length, worst: Math.round(gaps[gaps.length - 1]) };
}

interface Facts {
  version: string;
  lacks: string[];
  programs: { name: string; pid: number; ramBytes: number; cpuSeconds: number; what: string }[];
  files: number;
  broken: string[];
  unfinished: number;
  state: boolean;
  writable: boolean | null;
  free: number;
  dim: boolean;
  panel: Record<string, string>;
  gamescopectl: boolean;
  inputs: number;
  watching: boolean;
  watchSeconds: number;
  store: boolean;
}
const getFacts = callable<[], Facts>("health_facts");
const ping = callable<[part: string], { error?: string; ms: number }>("health_ping");
const restartWatch = callable<[], { on?: boolean }>("health_restart_watch");

let facts: Facts | undefined;
const pass = (text: string, proof?: string): Result => ({ state: "pass", text, proof });
const fail = (text: string, proof?: string): Result => ({ state: "fail", text, proof });
const warn = (text: string, proof?: string): Result => ({ state: "warn", text, proof });
const skip = (text: string, proof?: string): Result => ({ state: "skip", text, proof });
const known = (look: (one: Facts) => Result) => () => (facts ? look(facts) : skip("Chưa có dữ liệu"));
const names = (list: string[]) => (list.length > 3 ? `${list.slice(0, 3).join(", ")} và ${list.length - 3} game khác` : list.join(", "));
const some = (list: string[], good: string, bad: (n: number) => string, how: (text: string, proof?: string) => Result = fail) => (list.length ? how(bad(list.length), names(list)) : pass(good));
export const versionOf = () => facts?.version ?? UI;

/** Every check there is. What none of them can tell is a check too, that says
 * so: nothing counts as good because nobody looked. */
export function checks(): Check[] {
  const here = () => games().filter((one) => one.installed);
  const saves = () => state.outcome.games ?? [];
  const faults = (wanted: (code: string) => boolean) => recentFaults().filter((one) => wanted(one.code));
  const ui = (code: string) => /^(moved|foot-gone|focus|not-at-top|title-cut|icon-gone|picture-gone|empty-page|popup)/.test(code);
  return [
    { id: "K01", group: "Khởi động", name: "Phần nền trả lời", run: async () => { facts = await getFacts(); return pass("Có trả lời", `Phiên bản ${facts.version}`); }, way: "Khởi động lại Decky, hoặc cài lại bản mới nhất." },
    { id: "K02", group: "Khởi động", name: "Giao diện và phần nền cùng bản", needs: ["K01"], run: known((one) => (!UI ? skip("Không biết bản giao diện") : one.version === UI ? pass(UI) : fail("Khác phiên bản", `Giao diện ${UI}, phần nền ${one.version}`))), way: "Tắt mở lại Decky để nạp giao diện mới." },
    { id: "K03", group: "Khởi động", name: "Đủ file chạy", needs: ["K01"], run: known((one) => (one.lacks.length ? fail(`Thiếu ${one.lacks.length} file`, one.lacks.join(", ")) : pass("Đủ"))), way: "Cài lại Game Hub." },
    { id: "N01", group: "Phần nền", name: "Bộ đồng bộ save", needs: ["K01"], seconds: 14, run: async () => { const one = await ping("sync"); return one.error ? fail("Bị lỗi", one.error) : one.ms > 5000 ? warn("Trả lời chậm", `${one.ms} ms`) : pass("Tốt", `${one.ms} ms`); } },
    { id: "N02", group: "Phần nền", name: "Bộ tải game", needs: ["K01"], seconds: 18, run: async () => { const one = await ping("store"); return one.error ? fail("Bị lỗi", one.error) : pass("Tốt", `${one.ms} ms`); } },
    { id: "N03", group: "Phần nền", name: "Theo dõi game", needs: ["K01"], run: async () => { facts = await getFacts(); return facts.watching ? pass("Đang chạy", `${Math.floor(facts.watchSeconds / 60)} phút`) : fail("Đã dừng", "Giờ chơi, save và cúp không được ghi"); }, fix: { name: "Sửa", run: restartWatch }, grave: true },
    { id: "N04", group: "Phần nền", name: "Không chạy trùng", needs: ["K01"], run: known((one) => { const list = one.programs.filter((p) => p.name === "gamehub-sync" && ["watch", "track"].includes(p.what)); return list.length > 1 ? fail(`${list.length} bộ theo dõi cùng chạy`, list.map((p) => p.pid).join(", ")) : pass("Đúng một bộ"); }), way: "Khởi động lại máy." },
    { id: "N05", group: "Phần nền", name: "Bộ nhớ đang dùng", needs: ["K01"], run: known((one) => { const all = one.programs.reduce((sum, p) => sum + p.ramBytes, 0); return (all > 600e6 ? warn : pass)(size(all), one.programs.map((p) => `${p.name} ${size(p.ramBytes)}, ${p.cpuSeconds} giây CPU`).join("; ") || "Không có tiến trình nào"); }) },
    { id: "D01", group: "Dữ liệu", name: "File dữ liệu của Game Hub", needs: ["K01"], grave: true, run: known((one) => (one.broken.length ? fail(`${one.broken.length} file hỏng`, one.broken.join(", ")) : !one.state ? warn("Chưa có dữ liệu") : one.writable === false ? fail("Không ghi được") : pass("Đọc được", `${one.files} file`))), way: "Gửi báo cáo này. Không tự xóa file." },
    { id: "D02", group: "Dữ liệu", name: "Dung lượng trống", needs: ["K01"], run: known((one) => (one.free < 2e9 ? fail(size(one.free)) : one.free < 10e9 ? warn(size(one.free)) : pass(size(one.free)))), way: "Mở Công cụ, Dọn dung lượng.", page: "clean" },
    { id: "D03", group: "Dữ liệu", name: "Game trong thư viện", run: () => (games().length ? pass(`${games().length} game`, `${here().length} đã cài`) : warn("Trống")) },
    { id: "D04", group: "Dữ liệu", name: "Game trùng tên", run: () => { const seen = new Map<number, string[]>(); for (const one of here()) if (one.steam) seen.set(one.steam, [...(seen.get(one.steam) ?? []), one.title]); return some([...seen.values()].filter((l) => l.length > 1).map((l) => l.join(" = ")), "Không trùng", (n) => `${n} cặp`, warn); } },
    { id: "D05", group: "Dữ liệu", name: "Nhận ra game", run: () => some(here().filter((one) => !one.steam && !one.steams && !one.trophies).map((one) => one.title), "Nhận đủ", (n) => `${n} game chưa nhận ra`, warn), way: "Mở trang game, bấm ba chấm, Sửa nhận diện và hình ảnh." },
    { id: "V01", group: "Save và Drive", name: "Google Drive", run: () => (state.about?.connected ? pass("Đã nối") : state.about ? fail("Chưa đăng nhập") : skip("Chưa biết")), way: "Mở Save và đăng nhập.", page: "saves" },
    { id: "V02", group: "Save và Drive", name: "Lần đồng bộ cuối", needs: ["V01"], run: () => { const o = state.outcome; return o.error ? fail("Bị lỗi", String(o.error)) : o.offline ? warn("Đang ngoại tuyến", String(o.offline)) : !o.lastSyncMs ? warn("Chưa lần nào") : Date.now() - o.lastSyncMs > 864e5 ? warn(ago(o.lastSyncMs)) : pass(ago(o.lastSyncMs)); }, fix: { name: "Đồng bộ", run: async () => { await sync(); await loadSaves(); } } },
    { id: "V03", group: "Save và Drive", name: "Save bị xung đột", grave: true, run: () => some(saves().filter((one) => one.status === "conflict").map((one) => one.title), "Không có", (n) => `${n} game`), way: "Mở Save, chọn bản muốn giữ.", page: "saves" },
    { id: "V04", group: "Save và Drive", name: "Có trên Drive, chưa có trên máy", run: () => some(saves().filter((one) => one.status === "local-missing").map((one) => one.title), "Không có", (n) => `${n} game`, warn), way: "Mở Save, chọn game, bấm Khôi phục.", page: "saves" },
    { id: "V05", group: "Save và Drive", name: "Save chờ xác nhận", run: () => some(saves().filter((one) => NEEDS_USER.includes(one.status) && !["conflict", "local-missing"].includes(one.status)).map((one) => one.title), "Không có", (n) => `${n} game`, warn), way: "Mở Save, tab Cần xem.", page: "saves" },
    { id: "V06", group: "Save và Drive", name: "Chép save dở dang", needs: ["K01"], grave: true, run: known((one) => (one.unfinished ? fail(`${one.unfinished} lần chưa xong`) : pass("Không có"))), way: "Bấm Đồng bộ: app tự trả save cũ về trước." },
    { id: "V07", group: "Save và Drive", name: "Game chưa thấy chỗ lưu", run: () => some((state.outcome.withoutSaves ?? []).filter((one) => !one.inRegistry).map((one) => one.title), "Thấy đủ", (n) => `${n} game`, warn), way: "Chơi và lưu một lần để app tự thấy.", page: "saves" },
    { id: "C01", group: "Cúp", name: "Nguồn cúp từng game", seconds: 40, run: async () => { await loadSupport(); const list = here().map((one) => [one.title, trackFor(one)?.mark] as const); const of = (mark?: string) => list.filter((one) => one[1] === mark).map((one) => one[0]); return pass(`${of("proven").length} đã ghi, ${of("ready").length} đọc được`, `Đã ghi: ${of("proven").join(", ") || "—"}. Đọc được: ${of("ready").join(", ") || "—"}. Không có nguồn: ${of("no").join(", ") || "—"}`); }, page: "reads" },
    { id: "C02", group: "Cúp", name: "Game chưa bật ghi", needs: ["C01"], run: () => some(here().filter((one) => state.support[one.steam ?? 0]?.step === "off").map((one) => one.title), "Đã bật hết", (n) => `${n} game`, warn), fix: { name: "Bật hết", run: () => turnAllOn(true) }, seconds: 60 },
    { id: "C03", group: "Cúp", name: "Theo dõi cúp khi chơi", needs: ["N03"], run: known((one) => (one.watching ? pass("Đang nghe") : fail("Mất theo dõi"))) },
    { id: "G01", group: "Game", name: "File chạy của game", needs: ["C01"], run: () => some(here().filter((one) => state.filed[String(one.shortcut ?? "")]?.program === false).map((one) => one.title), "Đủ", (n) => `${n} game mất file chạy`), way: "Mở trang game, bấm Đổi EXE.", page: "library" },
    { id: "G02", group: "Game", name: "Đồ họa đang cài dở", run: () => some(Object.entries(state.graphics).filter(([, one]) => one.status === "pending").map(([app]) => games().find((one) => String(one.shortcut) === app)?.title ?? app), "Không có", (n) => `${n} game`), way: "Mở trang Đồ họa của game, bấm Tắt và hoàn tác.", page: "graphics" },
    { id: "T01", group: "Tải xuống", name: "Danh sách tải", run: async () => { await loadDownloads(); const bad = state.downloads.filter((one) => one && (one as { error?: string }).error); return some(bad.map((one) => one.title), state.downloads.length ? `${state.downloads.length} mục, không lỗi` : "Trống", (n) => `${n} mục lỗi`); }, page: "downloads" },
    { id: "T02", group: "Tải xuống", name: "Mỗi lượt tải riêng biệt", needs: ["T01"], run: () => { const list = state.downloads as unknown as Tasked[]; const twice = list.filter((one, at) => !!one.task && list.findIndex((other) => other.task === one.task) !== at); const odd = list.filter((one) => (one.part !== null && !(one.part >= 0 && one.part <= 1)) || (one.step !== "loading" && !!one.speed)); return twice.length || odd.length ? fail(`${twice.length + odd.length} lượt sai`, [...twice, ...odd].map((one) => `${one.title}: ${one.step}, ${one.part}, ${one.speed}`).join("; ")) : pass(list.length ? "Không lẫn" : "Chưa có lượt nào"); }, page: "downloads" },
    { id: "T03", group: "Tải xuống", name: "Game chờ chọn EXE", needs: ["T01"], run: () => some((state.downloads as unknown as Tasked[]).filter((one) => one.step === "done" && !one.error).map((one) => one.title), "Không có", (n) => `${n} game`, warn), way: "Mở Tải xuống, mục Xong, bấm Dùng EXE này.", page: "downloads" },
    { id: "T04", group: "Tải xuống", name: "Tải bị đứng", needs: ["T01"], run: () => some((state.downloads as unknown as Tasked[]).filter((one) => one.note === "stalled").map((one) => one.title), "Không có", (n) => `${n} game`, warn), way: "Bấm Tạm dừng rồi Tải tiếp để nối lại máy chủ.", page: "downloads" },
    { id: "S01", group: "Steam", name: "Đọc được thư viện Steam", run: () => ((window as any).appStore?.allApps?.length ? pass(`${(window as any).appStore.allApps.length} mục`) : fail("Steam không cho đọc")), way: "Có thể Steam vừa cập nhật. Gửi báo cáo này." },
    { id: "S02", group: "Steam", name: "Thứ tự game ở Home", needs: ["S01"], run: () => { const one = frontOf(); return one.drawn.length ? pass("Theo trang chính Steam", ago(one.at * 1000)) : warn("Theo giờ chơi gần nhất", "Chưa đọc được trang chính của Steam. Mở trang chính Steam rồi mở lại Game Hub"); } },
    { id: "U01", group: "Giao diện", name: "Lỗi bố cục đã gặp", run: () => { const list = faults(ui); return list.length ? warn(`${list.length} chỗ`, list.map((one) => `${one.text} (${one.page || "?"}, ${one.times} lần)`).join("; ")) : pass("Chưa gặp"); }, way: "Bấm Test từng trang để có bằng chứng." },
    { id: "U02", group: "Giao diện", name: "Test từng trang", run: () => { const last = recording.end; const list = recording.checks.filter((one) => ["Mở từng trang", "RB và LB", "Khung đứng yên", "Nút và chữ không bị che", "Ảnh và icon", "Thông báo"].includes(one.name)); if (!last || !list.length) return skip("Chưa chạy lần nào", "Mục này tự lật từng trang nên chỉ chạy khi bạn bấm"); const bad = list.filter((one) => !one.good); return bad.length ? fail(`${bad.length} mục chưa đạt`, bad.map((one) => `${one.name}: ${one.text}`).join("; ")) : pass(`${list.length} mục đạt`); }, way: "Công cụ, Ghi lỗi và gửi, Test toàn bộ app.", page: "record" },
    { id: "U03", group: "Giao diện", name: "Lệnh bị lỗi", run: () => { const list = faults((code) => /^(call|slow|error|save|graphics)/.test(code)); return list.length ? warn(`${list.length} loại`, list.map((one) => `${one.text}, ${one.times} lần`).join("; ")) : pass("Chưa gặp"); } },
    { id: "F01", group: "Độ mượt", name: "Khung hình giao diện", seconds: 8, run: async () => { const one = await frames(); if (!one) return skip("Không đo được", "Steam đang ẩn giao diện"); const text = `${one.rate} khung/giây, trễ ${one.late}/${one.count}`; return (one.late > one.count * .1 ? warn : pass)(text, `Khung lâu nhất ${one.worst} ms, đo trong 2 giây khi mở trang này`); } },
    { id: "F02", group: "Độ mượt", name: "Phản hồi của giao diện", seconds: 8, run: async () => { const list: number[] = []; for (let n = 0; n < 20; n++) { const began = performance.now(); await new Promise((done) => setTimeout(done, 20)); list.push(performance.now() - began - 20); } const worst = Math.max(...list), mean = list.reduce((a, b) => a + b, 0) / list.length; return (worst > 100 ? warn : pass)(`Trễ ${mean.toFixed(1)} ms`, `Lâu nhất ${worst.toFixed(0)} ms trong 20 lần. Từ nút bấm tới màn hình thì chưa đo được`); } },
    { id: "F03", group: "Độ mượt", name: "Bộ nhớ giao diện Steam", run: () => { const used = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory?.usedJSHeapSize; if (!used) return skip("Không đo được"); const first = heap ??= used; return (used > first * 2.5 && used > 4e8 ? warn : pass)(size(used), `Lần đầu đo ${size(first)}. Gồm cả Steam và plugin khác`); } },
    { id: "R01", group: "Remote PC", name: "Moonlight", run: async () => { await loadRemote(); const one = remote.state; return one?.error ? fail("Bị lỗi", one.error) : one?.client ? pass("Đã cài") : skip("Chưa cài", "Chỉ cần khi chơi game trên PC"); }, page: "remote" },
    { id: "R02", group: "Remote PC", name: "PC đã ghép", needs: ["R01"], run: () => { const list = (remote.state?.hosts ?? []).filter((one) => one.paired); return list.length ? pass(`${list.length} PC`) : skip("Chưa ghép PC nào"); }, way: "Mở Remote PC, làm theo các bước ghép.", page: "remote" },
    { id: "R03", group: "Remote PC", name: "PC trả lời", needs: ["R02"], seconds: 25, run: async () => { const pc = remote.state?.hosts.find((one) => one.paired); if (!pc) return skip("Chưa ghép PC nào"); const one = await checkPc(pc.uuid); return one.online ? pass(`${WAY[one.way ?? ""]}, ${one.ms} ms`) : one.tried?.some((way) => way.why === "false") ? fail("Sai chứng chỉ") : warn("Chưa nhận phản hồi", "PC có thể đang tắt, ngủ hoặc không cùng mạng"); }, page: "remote" },
    { id: "R04", group: "Remote PC", name: "Đúng PC đã ghép", needs: ["R03"], run: () => { const one = remote.looks[remote.state?.hosts.find((pc) => pc.paired)?.uuid ?? ""]; return one?.online ? (one.proven ? pass("Khớp chứng chỉ") : warn("Chưa so được", "Moonlight vẫn tự xác minh khi kết nối")) : skip("PC chưa trả lời"); } },
    { id: "R05", group: "Remote PC", name: "Bật PC từ xa", needs: ["R02"], run: () => { const pc = remote.state?.hosts.find((one) => one.paired); return !pc ? skip("Chưa ghép PC nào") : pc.woke.lan ? pass("Đã bật được thật", ago(pc.woke.lan.atMs)) : pc.canWake ? skip("Chưa thử", "Có địa chỉ card mạng. Chỉ bật được khi cùng mạng nhà") : warn("Chưa có địa chỉ card mạng"); }, page: "remote" },
    { id: "R06", group: "Remote PC", name: "Tailscale", needs: ["R02"], run: () => { const on = remote.state?.tailscale; return on ? pass("Đang nối") : on === null ? skip("Chưa cài", "Chỉ cần khi ở ngoài nhà") : warn("Đang tắt hoặc chưa đăng nhập"); } },
    { id: "R07", group: "Remote PC", name: "Lần stream gần nhất", needs: ["R01"], run: () => { const one = remote.state?.last; return !one?.atMs ? skip("Chưa stream lần nào") : one.fault ? warn("Kết thúc vì lỗi", one.fault) : one.picture ? pass("Có hình", [one.size, one.codec, one.shown && `${Math.round(one.shown)} FPS`].filter(Boolean).join(", ")) : warn("Không thấy hình"); } },
    { id: "P01", group: "Phần cứng", name: "Tắt được tấm màn hình", needs: ["K01"], run: known((one) => (one.gamescopectl && Object.keys(one.panel).length ? pass("Có hỗ trợ", "Đèn tắt thật hay không phải nhìn bằng mắt") : one.dim ? warn("Chỉ giảm sáng", one.gamescopectl ? "Không thấy màn hình trong máy" : "Không có gamescopectl") : skip("Máy không hỗ trợ"))) },
    { id: "P02", group: "Phần cứng", name: "Nút bật lại màn hình", needs: ["K01"], run: known((one) => (one.inputs ? pass("Nghe được", `${one.inputs} thiết bị`) : warn("Chỉ qua Steam", "Không đọc được nút trực tiếp"))) },
    { id: "P03", group: "Phần cứng", name: "Frame Gen ×4 trở lên", run: () => { const list = Object.values(state.graphics).filter((one) => (one.most ?? 0) > 3); return list.length ? pass(`Tới ×${Math.max(...list.map((one) => one.most ?? 0))}`, "Theo log OptiScaler lần chơi trước") : skip("Chưa có log", "Chơi một game đã cài XeMFG rồi bấm Xác minh"); }, page: "graphics" },
  ];
}
export const quick = () => checks().filter((one) => !["C01", "C02", "G01", "N02", "T01"].includes(one.id));
export const again = async () => { await freshen(0); };
