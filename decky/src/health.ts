/** The self-check, apart from what it looks at: runs one check after the other,
 * each for a limited time, so that one that hangs holds up no other. Pure, so
 * that it can be tried without the app. */

export type State = "pass" | "fail" | "warn" | "skip";
export interface Result {
  state: State;
  /** One short line. */
  text: string;
  /** What was seen, for who opens it and for the report. */
  proof?: string;
}
export interface Check {
  id: string;
  group: string;
  name: string;
  run: () => Promise<Result> | Result;
  /** Without these it can't be told: it is left out, not failed. */
  needs?: string[];
  seconds?: number;
  /** Can be done again and again without harm. */
  fix?: { name: string; run: () => Promise<unknown> };
  /** What the user can do. */
  way?: string;
  /** Loses data when it is wrong: told first. */
  grave?: boolean;
  /** Only in the long one. */
  long?: boolean;
  /** The page it is about. */
  page?: string;
}
export interface Done extends Result {
  id: string;
  ms: number;
  atMs: number;
  /** Against the time before. */
  change?: "new" | "still" | "gone";
  fixed?: boolean;
}
export interface Run {
  on: boolean;
  startedMs: number;
  endedMs?: number;
  now?: string;
  total: number;
  done: Record<string, Done>;
  stopped?: boolean;
}

const late = (ms: number) => new Promise<Result>((over) => setTimeout(() => over({ state: "fail", text: "Không trả lời trong thời hạn", proof: `Chờ ${Math.round(ms / 1000)} giây` }), ms));
export async function runOne(check: Check, before: Record<string, Done>, done: Record<string, Done>): Promise<Done> {
  const began = Date.now();
  const lacks = (check.needs ?? []).filter((id) => done[id] && done[id].state !== "pass" && done[id].state !== "warn");
  let result: Result;
  if (lacks.length) result = { state: "skip", text: "Chờ mục khác", proof: `Phụ thuộc ${lacks.join(", ")}` };
  else {
    const limit = (check.seconds ?? 12) * 1000;
    result = await Promise.race([
      Promise.resolve()
        .then(check.run)
        .catch((error): Result => ({ state: "fail", text: "Bị lỗi khi kiểm tra", proof: String(error).slice(0, 200) })),
      late(limit),
    ]);
  }
  const was = before[check.id]?.state;
  const bad = (state?: State) => state === "fail" || state === "warn";
  const change = bad(result.state) ? (bad(was) ? "still" : was ? "new" : undefined) : result.state === "pass" && bad(was) ? "gone" : undefined;
  return { ...result, id: check.id, ms: Date.now() - began, atMs: Date.now(), change };
}

export async function runAll(checks: Check[], before: Record<string, Done>, tell: (run: Run) => void, hold: { stop: boolean; pause: boolean }): Promise<Run> {
  const run: Run = { on: true, startedMs: Date.now(), total: checks.length, done: {} };
  for (const check of checks) {
    while (hold.pause && !hold.stop) await new Promise((over) => setTimeout(over, 200));
    if (hold.stop) break;
    run.now = check.id;
    tell({ ...run });
    run.done = { ...run.done, [check.id]: await runOne(check, before, run.done) };
  }
  run.on = false;
  run.now = undefined;
  run.stopped = hold.stop;
  run.endedMs = Date.now();
  tell({ ...run });
  return run;
}

/** What needs the user first: what may lose data, then the rest. */
export function sorted(checks: Check[], done: Record<string, Done>): Check[] {
  const weight = (one: Check) => {
    const state = done[one.id]?.state;
    return state === "fail" ? (one.grave ? 0 : 1) : state === "warn" ? 2 : state === "skip" || !state ? 3 : 4;
  };
  return [...checks].sort((a, b) => weight(a) - weight(b));
}
export function sum(checks: Check[], done: Record<string, Done>) {
  const count = (...states: (State | undefined)[]) => checks.filter((one) => states.includes(done[one.id]?.state)).length;
  return { bad: count("fail"), warn: count("warn"), open: count("skip", undefined), good: count("pass"), all: checks.length };
}

const MARK: Record<State, string> = { pass: "PASS", fail: "FAIL", warn: "PARTIAL", skip: "UNTESTED" };
/** To hand on: every line is one thing that was looked at, also what wasn't. */
export function report(checks: Check[], run: Run, about: Record<string, unknown>, faults: { code: string; text: string; page?: string; times: number }[]): string {
  const s = sum(checks, run.done);
  const lines = ["# Game Hub, báo cáo kiểm tra", "", ...Object.entries(about).map(([name, value]) => `- ${name}: ${value ?? "—"}`), `- Kết quả: ${s.bad} lỗi, ${s.warn} cần xem, ${s.open} chưa kiểm tra, ${s.good} đạt, trên ${s.all} mục${run.stopped ? " (đã dừng giữa chừng)" : ""}`, `- Thời gian quét: ${Math.round(((run.endedMs ?? Date.now()) - run.startedMs) / 1000)} giây`, ""];
  const wrong = sorted(checks, run.done).filter((one) => ["fail", "warn"].includes(run.done[one.id]?.state ?? ""));
  if (wrong.length) lines.push("## Cần xử lý", "");
  for (const one of wrong) {
    const d = run.done[one.id];
    lines.push(`### ${one.id} · ${one.name}: ${d.text}`, "", `- Trạng thái: ${MARK[d.state]}${d.change === "new" ? ", mới xuất hiện" : d.change === "still" ? ", còn từ lần trước" : ""}`, `- Nhóm: ${one.group}`, `- Bằng chứng: ${d.proof ?? "—"}`, `- Cách xử lý: ${one.way ?? one.fix?.name ?? "—"}`, `- Đã thử tự sửa: ${d.fixed === undefined ? "chưa" : d.fixed ? "có, đã hết" : "có, chưa hết"}`, "");
  }
  if (faults.length) lines.push("## Lỗi app đã ghi gần đây", "", ...faults.map((one) => `- ${one.code} · ${one.text}${one.page ? ` (${one.page})` : ""}, ${one.times} lần`), "");
  lines.push("## Mọi mục", "", "| Mã | Mục | Kết quả | Chi tiết | ms |", "|---|---|---|---|---|");
  for (const one of checks) {
    const d = run.done[one.id];
    lines.push(`| ${one.id} | ${one.name} | ${d ? MARK[d.state] : "UNTESTED"} | ${[d?.text, d?.proof].filter(Boolean).join(". ").replace(/\|/g, "/") || "—"} | ${d?.ms ?? "—"} |`);
  }
  return `${lines.join("\n")}\n`;
}
