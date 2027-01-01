import { addEventListener, removeEventListener } from "@decky/api";
import { useEffect, useReducer } from "react";
import { LuRefreshCw } from "react-icons/lu";

import { callable } from "./calls";
import { loadPlay, loadSaves, loadSupport, loadTrophies, notify } from "./data";
import { AMBER, Button, Card, Meter, SUB, Text, line } from "./kit";
import { ago, explain } from "./shared";
import { steamTrophies } from "./steamtrophies";

/** Looks at everything again, on every device, and makes the report Claude
 * writes achievements from. What it does is said all the while: some steps
 * take a minute. */

type Step = "steam" | "games" | "packs" | "lists" | "reading" | "saves" | "sending" | "done";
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
  ["steam", "Hỏi Steam"],
  ["games", "Đồng bộ save"],
  ["packs", "Tải bộ thành tựu"],
  ["lists", "Lấy danh sách và ảnh"],
  ["reading", "Đọc thành tựu"],
  ["saves", "Đọc save"],
  ["sending", "Lưu lên Drive"],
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
    notify("done", "Đã cập nhật thành tựu", `${one.games} game, ${one.reached} thành tựu.`, undefined, false);
  });
  return () => removeEventListener("scan", heard);
}

export async function scanAll(): Promise<void> {
  if (running) return;
  running = true;
  now = { step: "steam", title: "", done: 0, total: 0, atMs: 0, games: 0, saves: 0, reached: 0, fresh: 0, unread: 0, sent: false, error: null };
  tell();
  // what Steam itself knows, first: only this page can ask it
  const told = (title: string, done: number, total: number) => {
    if (now?.step !== "steam") return;
    now = { ...now, title, done, total };
    tell();
  };
  await Promise.race([steamTrophies(undefined, true, told).catch(()=>undefined), new Promise((done) => setTimeout(done, 20000))]);
  now = { ...now, step: "games", title: "", done: 0, total: 0 };
  tell();
  const answer = await start().catch((error) => ({ error: String(error) }));
  if (answer?.error) {
    running = false;
    now = { ...now, error: answer.error };
    tell();
  }
}

function useScan(): void {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    pages.add(again);
    return () => {
      pages.delete(again);
    };
  }, []);
}

/** How far the whole of it is: every step counts the same. */
const partOf = (scan: Scan) => {
  const at = Math.max(0, STEPS.findIndex(([step]) => step === scan.step));
  return (at + (scan.total > 0 ? scan.done / scan.total : 0.15)) / STEPS.length;
};
const wordsOf = (scan: Scan) =>
  [
    STEPS.find(([step]) => step === scan.step)?.[1] ?? "Đang chuẩn bị",
    scan.total > 0 ? `${Math.min(scan.done + 1, scan.total)}/${scan.total}` : "",
  ]
    .filter(Boolean)
    .join(" ");

/** One quiet line, only while it goes on. */
export function ScanLine() {
  useScan();
  if (!running || !now) return null;
  return (
    <div style={{ margin: "0 2px" }}>
      <div style={{ ...line, justifyContent: "space-between", marginBottom: "5px" }}>
        <Text size={12} color="#c3c9d6">
          {wordsOf(now)}
        </Text>
        <Text size={11} color={SUB}>
          {now.title}
        </Text>
      </div>
      <Meter part={partOf(now)} />
    </div>
  );
}

/** The button for it, wherever it is wanted. */
export function ScanButton() {
  useScan();
  return (
    <Button main disabled={running} icon={<LuRefreshCw className={running ? "gamehub-spin" : undefined} />} open={scanAll}>
      {running ? "Đang quét" : "Quét toàn bộ"}
    </Button>
  );
}

export function ScanCard() {
  useScan();
  return (
    <>
      <Button main disabled={running} icon={<LuRefreshCw className={running ? "gamehub-spin" : undefined} />} open={scanAll}>
        {running ? "Đang quét" : "Quét toàn bộ"}
      </Button>
      {running && now && (
        <Card>
          <ScanLine />
        </Card>
      )}
      {!running && now?.error && (
        <Text size={12} color={AMBER} wrap>
          {explain(now.error)}
        </Text>
      )}
      <Text size={11} color={SUB} wrap>
        {!running && now?.atMs
          ? `Lần gần nhất: ${ago(now.atMs)}, ${now.games} game, ${now.reached} thành tựu.${now.sent ? " Đã lưu lên Drive." : ""}`
          : "Xem lại mọi game, save và giờ chơi trên cả hai máy."}
      </Text>
    </>
  );
}
