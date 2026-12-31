import { addEventListener, callable, removeEventListener } from "@decky/api";
import { useEffect, useReducer } from "react";
import { LuCheck, LuScanLine } from "react-icons/lu";

import { loadPlay, loadSaves, loadSupport, loadTrophies, notify, state } from "./data";
import { AMBER, Button, Card, GREEN, Head, Meter, SUB, Text, grow, line } from "./kit";
import { ago, explain } from "./shared";
import { steamTrophies } from "./steamtrophies";

/** One button that looks at everything again, on every device, and makes the
 * report Claude writes achievements from. */

type Step = "games" | "packs" | "lists" | "reading" | "saves" | "sending" | "done";
export interface Scan {
  step: Step;
  title: string;
  done: number;
  total: number;
  atMs: number;
  games: number;
  saves: number;
  reached: number;
  fresh: number;
  unread: number;
  sent: boolean;
  error: string | null;
}
const STEPS: [Step, string][] = [
  ["games", "Tìm game và save"],
  ["packs", "Lấy bộ thành tựu mới"],
  ["lists", "Lấy danh sách của Steam"],
  ["reading", "Đọc thành tựu đã đạt"],
  ["saves", "Xem save từng game"],
  ["sending", "Gửi báo cáo lên Drive"],
];

const start = callable<[], { error?: string }>("scan_all");
const getScan = callable<[], { running?: boolean; scan?: Scan | null }>("scan_state");

let now: Scan | undefined;
let running = false;
const pages = new Set<() => void>();
const tell = () => pages.forEach((page) => page());

export function startScans(): () => void {
  getScan()
    .then((answer) => {
      now = answer?.scan ?? undefined;
      running = !!answer?.running;
      tell();
    })
    .catch(() => undefined);
  const heard = addEventListener<[Scan | { error: string; step?: undefined }]>("scan", async (one) => {
    if (one.step === undefined) {
      running = false;
      now = now && { ...now, error: one.error ?? "?" };
      return tell();
    }
    running = one.step !== "done";
    now = one;
    tell();
    if (running) return;
    await Promise.all([loadSaves(), loadPlay(), loadTrophies(), loadSupport()]);
    notify("done", "Đã quét xong", `${one.games} game, ${one.reached} thành tựu.`, undefined, false);
  });
  return () => removeEventListener("scan", heard);
}

export async function scanAll(): Promise<void> {
  if (running) return;
  running = true;
  now = { step: "games", title: "", done: 0, total: 0, atMs: 0, games: 0, saves: 0, reached: 0, fresh: 0, unread: 0, sent: false, error: null };
  tell();
  // what Steam itself knows, first: only this page can ask it
  await Promise.race([steamTrophies(undefined, true), new Promise((done) => setTimeout(done, 20000))]);
  const answer = await start().catch((error) => ({ error: String(error) }));
  if (answer?.error) {
    running = false;
    now = { ...now, error: answer.error };
    tell();
  }
}

export function ScanCard() {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    pages.add(again);
    return () => {
      pages.delete(again);
    };
  }, []);
  const at = STEPS.findIndex(([step]) => step === now?.step);
  return (
    <>
      <Button main disabled={running} icon={<LuScanLine />} open={scanAll}>
        {running ? "Đang quét" : "Quét toàn bộ"}
      </Button>
      {running && now && (
        <Card style={{ display: "flex", flexDirection: "column", gap: "7px" }}>
          {STEPS.map(([step, name], i) => (
            <div key={step} style={{ ...line, gap: "8px", opacity: i > at ? 0.45 : 1 }}>
              <div style={{ width: "14px", flex: "none", color: GREEN }}>{i < at && <LuCheck size={14} />}</div>
              <div style={grow}>
                <Text size={12} bold={i === at}>
                  {name}
                </Text>
                {i === at && now?.step === "saves" && now.total > 0 && (
                  <>
                    <Text size={11} color={SUB}>
                      {now.done + 1} trên {now.total}, {now.title}
                    </Text>
                    <div style={{ marginTop: "4px" }}>
                      <Meter part={now.done / now.total} />
                    </div>
                  </>
                )}
              </div>
            </div>
          ))}
        </Card>
      )}
      {!running && now?.error && (
        <Text size={12} color={AMBER} wrap>
          {explain(now.error)}
        </Text>
      )}
      {!running && !!now?.atMs && (
        <>
          <Head right={ago(now.atMs)}>Lần quét gần nhất</Head>
          <Card>
            <Text size={13} bold wrap>
              {now.games} game, {now.reached} thành tựu đã đạt{now.fresh ? `, ${now.fresh} mới` : ""}
            </Text>
            <Text size={12} color={now.unread ? AMBER : SUB} wrap>
              {now.unread ? `${now.unread} game chưa đọc được thành tựu` : "Game nào có thành tựu cũng đọc được"}
            </Text>
            <Text size={12} color={SUB} wrap>
              {now.sent
                ? "Báo cáo đã lên Drive. Mở Game Hub trên PC rồi nhắn Claude “quét xong” để soạn thành tựu cho game còn thiếu."
                : state.about?.connected
                  ? "Báo cáo chưa gửi được lên Drive, app gửi lại khi có mạng."
                  : "Chưa kết nối Google Drive nên báo cáo còn trên máy này."}
            </Text>
          </Card>
        </>
      )}
      {!running && !now?.atMs && (
        <Text size={11} color={SUB} wrap>
          Tìm lại game, save, giờ chơi và thành tựu của Steam, Hydra và mọi nguồn khác trên cả hai máy.
        </Text>
      )}
    </>
  );
}
