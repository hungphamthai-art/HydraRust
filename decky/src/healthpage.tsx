import { useEffect, useReducer } from "react";
import { LuAlertTriangle, LuCheck, LuCircleDashed, LuCopy, LuFileText, LuPause, LuPlay, LuRefreshCw, LuSquare, LuWrench, LuX } from "react-icons/lu";

import { callable } from "./calls";
import { runAll, runOne, report, sorted, sum } from "./health";
import type { Check, Done, Run, State } from "./health";
import { again as fresh, checks, quick, versionOf } from "./healthchecks";
import { Empty, Tabs } from "./kit";
import { Box, DIM, FINE, Icon, Item, Line, PadRow, Pill, Row, T, WARN } from "./panel";
import type { Go, Page } from "./parts";
import { note, recentFaults } from "./recorder";
import { ago, say } from "./shared";
import { checkedCups } from "./track";

/** All that can be looked at without changing anything, in one place. A look
 * goes on when the page is left, and is there when it is opened again. */

const KEEP = "gamehub-health";
const saveReport = callable<[text: string, keep?: boolean], { file?: string; text?: string; error?: string }>("health_save");
const read = (): Run | undefined => {
  try {
    return JSON.parse(localStorage.getItem(KEEP) ?? "") as Run;
  } catch {
    return undefined;
  }
};
const store: { run?: Run; hold: { stop: boolean; pause: boolean }; opened: string; tab: "bad" | "open" | "all"; wide: boolean } = { hold: { stop: false, pause: false }, opened: "", tab: "bad", wide: false };
const pages = new Set<() => void>();
const tell = () => pages.forEach((run) => run());
const keep = () => {
  try {
    localStorage.setItem(KEEP, JSON.stringify(store.run));
  } catch {
    // for this time only
  }
};

async function look(whole: boolean) {
  if (store.run?.on) return;
  const before = store.run?.done ?? {};
  store.hold = { stop: false, pause: false };
  store.wide = whole;
  if (whole) await fresh().catch(() => undefined);
  const list = whole ? checks() : quick();
  const run = await runAll(list, before, (now) => {
    store.run = now;
    tell();
  }, store.hold);
  // what the short look left out is still known from before
  if (!whole) run.done = { ...Object.fromEntries(Object.entries(before).filter(([id]) => !run.done[id])), ...run.done };
  store.run = run;
  keep();
  note("health", { whole, ...sum(checks(), run.done), bad: Object.values(run.done).filter((one) => one.state === "fail").map((one) => [one.id, one.text]) });
  tell();
}
async function once(check: Check, fixed?: boolean): Promise<Done> {
  const run = (store.run ??= { on: false, startedMs: Date.now(), total: 0, done: {} });
  const done = await runOne(check, {}, Object.fromEntries(Object.entries(run.done).filter(([id]) => id !== check.id)));
  run.done = { ...run.done, [check.id]: { ...done, fixed } };
  // what waited for it can be told now
  if (done.state === "pass") for (const one of checks().filter((other) => other.needs?.includes(check.id) && run.done[other.id]?.state === "skip")) run.done = { ...run.done, [one.id]: await runOne(one, {}, run.done) };
  keep();
  tell();
  return done;
}

const SIGNS: Record<State | "none", [string, typeof LuCheck]> = { pass: [FINE, LuCheck], fail: ["#ff8a8a", LuX], warn: [WARN, LuAlertTriangle], skip: ["#8b93a3", LuCircleDashed], none: ["#8b93a3", LuCircleDashed] };

/** Steam's page has no clipboard permission: the old way works there. */
function copied(text: string): boolean {
  const page = (window as unknown as { SteamUIStore?: { WindowStore?: { GamepadUIMainWindowInstance?: { BrowserWindow?: Window } } } }).SteamUIStore?.WindowStore?.GamepadUIMainWindowInstance?.BrowserWindow?.document ?? document;
  const field = page.createElement("textarea");
  field.value = text;
  field.style.cssText = "position:fixed;opacity:0;top:0;left:0";
  page.body.appendChild(field);
  const before = page.activeElement as HTMLElement | null;
  field.select();
  let good = false;
  try {
    good = page.execCommand("copy");
  } catch {
    good = false;
  }
  field.remove();
  before?.focus?.();
  return good;
}

export function HealthPage({ go }: { go: Go }) {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    pages.add(again);
    store.run ??= read();
    if (store.run?.on) store.run.on = pages.size > 1;
    again();
    return () => void pages.delete(again);
  }, []);
  const run = store.run;
  const list = checks();
  const done = run?.done ?? {};
  const s = sum(list, done);
  const now = list.find((one) => one.id === run?.now);
  const tone = !run ? undefined : run.on ? "#8fc7ff" : s.bad ? "#ff8a8a" : s.warn ? WARN : FINE;
  const wanted = sorted(list, done).filter((one) => {
    const state = done[one.id]?.state;
    return store.tab === "all" || (store.tab === "bad" ? state === "fail" || state === "warn" : !state || state === "skip");
  });
  const hand = async (copy = false) => {
    if (!run) return;
    const cups = checkedCups();
    const text = `${report(list, run, { "Phiên bản": versionOf(), "Trình duyệt Steam": /Chrome\/([\d.]+)/.exec(navigator.userAgent)?.[1], "Loại quét": store.wide ? "Toàn bộ" : "Nhanh" }, recentFaults())}${cups.length ? `\n## Kiểm tra cúp từng game\n\n${cups.map((one) => `- ${one.game} (${one.reader || "không rõ bộ ghi"}): ${one.steps.map(([name, good, words]) => `${name} ${good ? "PASS" : good === false ? "FAIL" : "UNTESTED"} ${words}`).join("; ")}; thấy popup: ${one.saw === undefined ? "chưa trả lời" : one.saw ? "có" : "không"}`).join("\n")}\n` : ""}`;
    if (copy) {
      const clean = (await saveReport(text, false).catch(() => undefined))?.text;
      return say("Game Hub", clean && copied(clean) ? "Đã sao chép báo cáo. Dán cho Claude." : "Steam không cho sao chép. Hãy dùng Lưu báo cáo.");
    }
    const answer = await saveReport(text).catch((error) => ({ error: String(error), file: undefined }));
    say("Game Hub", answer.error ? "Chưa ghi được vào Downloads." : "Đã lưu báo cáo vào Downloads");
  };
  const row = (one: Check) => {
    const d = done[one.id];
    const [color, Sign] = SIGNS[d?.state ?? "none"];
    const open = store.opened === one.id;
    return (
      <div key={one.id} style={{ display: "flex", flexDirection: "column", gap: "5px", flex: "none" }}>
        <Item
          high={38}
          open={() => {
            store.opened = open ? "" : one.id;
            again();
          }}
          left={<Icon size={16} color={color}><Sign /></Icon>}
          title={one.name}
          text={d ? `${d.text}${d.change === "new" ? " · mới" : d.change === "gone" ? " · đã hết" : ""}` : "Chưa kiểm tra"}
          color={d && d.state !== "pass" && d.state !== "skip" ? color : undefined}
          right={<T size={10} color={DIM} style={{ flex: "none" }}>{one.id}</T>}
        />
        {open && (
          <Box style={{ gap: "7px" }}>
            {d?.proof && <T size={11} lines={8}>{d.proof}</T>}
            {one.way && d?.state !== "pass" && <T size={11} color={DIM} lines={3}>{one.way}</T>}
            <T size={10} color={DIM}>{d ? `${ago(d.atMs)}, mất ${d.ms} ms` : "Chưa chạy"}{d?.fixed !== undefined ? (d.fixed ? ", đã tự sửa" : ", tự sửa chưa hết") : ""}</T>
            <PadRow gap={6} style={{ padding: 0, margin: 0 }}>
              <Pill wide icon={<LuRefreshCw />} open={() => once(one)}>Chạy lại</Pill>
              {one.fix && d && d.state !== "pass" && (
                <Pill main wide icon={<LuWrench />} open={async () => {
                  await one.fix!.run().catch(() => undefined);
                  // only what the same check says afterwards counts as mended
                  const after = await once(one);
                  await once(one, after.state === "pass");
                }}>{one.fix.name}</Pill>
              )}
              {one.page && d?.state !== "pass" && <Pill wide open={() => go({ name: one.page } as Page)}>Mở trang</Pill>}
            </PadRow>
          </Box>
        )}
      </div>
    );
  };
  return (
    <>
      <Box style={{ height: "72px", justifyContent: "center", borderColor: tone }}>
        <T size={13.5} bold={700} color={tone}>
          {run?.on ? `Đang quét ${Object.keys(done).length}/${run.total}` : !run ? "Chưa quét lần nào" : s.bad ? `${s.bad} lỗi cần xử lý` : s.warn ? `${s.warn} mục cần xem` : "Không thấy lỗi"}
        </T>
        <T size={11} color={DIM}>{run?.on ? `${now?.group ?? ""}: ${now?.name ?? ""}` : !run ? "Chỉ đọc, không đổi gì trên máy" : `${s.good} đạt, ${s.warn} cần xem, ${s.open} chưa kiểm tra · ${run.endedMs ? ago(run.endedMs) : ""}`}</T>
        <Line part={run?.on ? Object.keys(done).length / Math.max(1, run.total) : run ? 1 : 0} color={tone} />
      </Box>
      {run?.on ? (
        <PadRow style={{ padding: 0, margin: 0 }}>
          <Pill wide icon={store.hold.pause ? <LuPlay /> : <LuPause />} open={() => { store.hold.pause = !store.hold.pause; again(); }}>{store.hold.pause ? "Tiếp tục" : "Tạm dừng"}</Pill>
          <Pill wide icon={<LuSquare />} open={() => { store.hold.stop = true; store.hold.pause = false; }}>Dừng</Pill>
        </PadRow>
      ) : (
        <PadRow style={{ padding: 0, margin: 0 }}>
          <Pill main wide first open={() => void look(true)}>Toàn bộ</Pill>
          <Pill wide open={() => void look(false)}>Nhanh</Pill>
          {run && <Pill open={() => hand()} style={{ width: "40px", padding: 0 }}><Icon size={16}><LuFileText /></Icon></Pill>}
          {run && <Pill open={() => hand(true)} style={{ width: "40px", padding: 0 }}><Icon size={16}><LuCopy /></Icon></Pill>}
        </PadRow>
      )}
      {run && (
        <>
          <Tabs value={store.tab} change={(tab) => { store.tab = tab; again(); }} options={[["bad", `Cần xem ${s.bad + s.warn}`], ["open", `Chưa rõ ${s.open}`], ["all", `Tất cả ${s.all}`]]} />
          {!wanted.length && !run.on && <Empty>{store.tab === "bad" ? "Không có mục nào cần xem." : "Mọi mục đều đã kiểm tra."}</Empty>}
          {wanted.map(row)}
          <Row><T size={10.5} color={DIM} lines={3}>Tờ giấy: lưu báo cáo TXT vào Downloads. Hai ô vuông: sao chép để dán cho Claude. Báo cáo đã ẩn đường dẫn cá nhân và không tự gửi đi đâu.</T></Row>
        </>
      )}
    </>
  );
}
/** After an update, or a start that followed a fault: once, when all is calm. */
export function startHealth(): () => void {
  const timer = setTimeout(() => {
    try {
      const last = localStorage.getItem(`${KEEP}-for`);
      if (last === versionOf()) return;
      localStorage.setItem(`${KEEP}-for`, versionOf());
    } catch {
      return;
    }
    store.run ??= read();
    void look(false);
  }, 60_000);
  return () => {
    clearTimeout(timer);
    store.hold.stop = true;
  };
}
