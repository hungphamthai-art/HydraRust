import { ConfirmModal, DialogButton, Focusable, ModalRoot, showModal, staticClasses } from "@decky/ui";
import { useEffect, useState } from "react";

import { callable } from "./calls";
import { AMBER, Empty, GREEN, Head, SUB, Text } from "./kit";
import { clock, day, long, setPlayedPage } from "./play";
import type { Entry } from "./play";
import { explain, say, time } from "./shared";
import { Styles } from "./theme";

/** One time a game was played: what it did to the device, and what broke. */

interface Look {
  startedMs?: number;
  over?: boolean;
  keys?: string[];
  points?: (number | null)[][];
  stats?: Record<string, { low: number; mean: number; high: number }>;
  signs?: { what: "dump" | "gpu" | "memory" | "report"; text: string; signal?: number; atMs: number }[];
}
const look = callable<[title: string, started: number, ended: number], Look>("session_look");

const NAMES: Record<string, [string, string, string]> = {
  apuWatts: ["Công suất APU", " W", "#f0c25a"],
  gpuC: ["Nhiệt độ GPU", "°C", "#ff8a8a"],
  cpuC: ["Nhiệt độ CPU", "°C", "#ffb37a"],
  gpuBusy: ["GPU bận", "%", "#94b8fb"],
  cpuBusy: ["CPU bận", "%", "#7fe3b0"],
  battery: ["Pin", "%", "#c3c9d6"],
};
const SIGNS = { dump: "Chương trình bị hệ thống dừng vì lỗi", gpu: "Driver đồ họa báo treo", memory: "Hết RAM, hệ thống phải tắt chương trình", report: "Game tự ghi báo cáo lỗi" };

function Curve({ points, at, color }: { points: (number | null)[][]; at: number; color: string }) {
  const known = points.filter((one) => one[at] !== null && one[at] !== undefined) as number[][];
  if (known.length < 2) return null;
  const last = known[known.length - 1][0] || 1;
  const values = known.map((one) => one[at]);
  const low = Math.min(...values), span = Math.max(1, Math.max(...values) - low);
  return (
    <svg viewBox="0 0 300 34" preserveAspectRatio="none" style={{ width: "100%", height: "34px", display: "block" }}>
      <polyline fill="none" stroke={color} strokeWidth="1.5" vectorEffect="non-scaling-stroke" points={known.map((one) => `${((one[0] / last) * 300).toFixed(1)},${(31 - ((one[at] - low) / span) * 28).toFixed(1)}`).join(" ")} />
    </svg>
  );
}

export function SessionModal({ entry, remove, closeModal }: { entry: Entry; remove: () => void; closeModal?: () => void }) {
  const [found, setFound] = useState<Look>();
  useEffect(() => {
    look(entry.title, entry.startedMs, entry.endedMs).then(setFound, () => setFound({}));
  }, []);
  const signs = found?.signs ?? [];
  const short = entry.playedMs < 90_000;
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>{entry.title}</div>
      <div className="gh" style={{ padding: 0, marginTop: "6px" }}>
        <Text color={SUB} wrap>{`${day(entry.startedMs)}, ${clock(entry.startedMs)} đến ${clock(entry.endedMs)} · chơi ${long(entry.playedMs)} · ${entry.device}`}</Text>
        <Head>Game kết thúc thế nào</Head>
        <Focusable className="gh-card" onActivate={() => undefined} style={{ padding: "10px 12px", display: "flex", flexDirection: "column", gap: "6px", flex: "none" }}>
          {!found ? <Text color={SUB}>Đang đọc</Text> : signs.length ? (
            <>
              <Text bold color={AMBER}>Có dấu hiệu bị lỗi</Text>
              {signs.map((one, at) => <Text key={at} size={12} wrap>{`${SIGNS[one.what]}: ${one.text}${one.signal ? ` (tín hiệu ${one.signal})` : ""}${one.atMs ? `, lúc ${time(one.atMs)}` : ""}`}</Text>)}
              <Text size={11} color={SUB} wrap>Đây là bằng chứng ghi được, chưa phải nguyên nhân chắc chắn.</Text>
            </>
          ) : entry.end === "interrupted" ? <Text color={AMBER} wrap>Máy hoặc app tắt giữa chừng, không rõ game có lỗi không.</Text>
            : found.over ? <Text color={short ? AMBER : GREEN} wrap>{short ? "Game thoát rất sớm, nhưng không thấy log lỗi nào." : "Không thấy dấu hiệu lỗi."}</Text>
            : <Text color={SUB} wrap>Lần chơi này không có ghi chép trên máy.</Text>}
        </Focusable>
        {found && Object.keys(found.stats ?? {}).length > 0 && (
          <>
            <Head>Máy chạy thế nào</Head>
            {(found.keys ?? []).map((key, at) => {
              const one = found.stats?.[key];
              const [name, unit, color] = NAMES[key] ?? [key, "", SUB];
              return one ? (
                <Focusable key={key} className="gh-card" onActivate={() => undefined} style={{ padding: "8px 12px", flex: "none" }}>
                  <div style={{ display: "flex", justifyContent: "space-between", gap: "8px", fontSize: "12px", lineHeight: "18px" }}>
                    <span>{name}</span>
                    <span style={{ color: SUB }}>{`trung bình ${one.mean}${unit}, cao nhất ${one.high}${unit}`}</span>
                  </div>
                  <Curve points={found.points ?? []} at={at + 1} color={color} />
                </Focusable>
              ) : null;
            })}
            <Text size={11} color={SUB} wrap>Số từ cảm biến của máy. FPS: — vì app chưa có nguồn đo.</Text>
          </>
        )}
        {found && !Object.keys(found.stats ?? {}).length && <Empty>Chưa có số liệu hiệu năng cho lần chơi này. App ghi từ bản 1.6.0, chỉ trên máy này.</Empty>}
        <DialogButton onClick={() => { closeModal?.(); remove(); }}>Xóa mục này khỏi lịch sử</DialogButton>
      </div>
    </ModalRoot>
  );
}

setPlayedPage((entry, remove) => showModal(<SessionModal entry={entry} remove={remove} />));

// ---- the game's files

interface Verified { basis?: boolean; good?: number; total?: number; missing?: string[]; changed?: string[]; stopped?: boolean; error?: string }
const verify = callable<[program: string, stop?: boolean], Verified>("verify_files");

function VerifyModal({ title, program, closeModal }: { title: string; program: string; closeModal?: () => void }) {
  const [found, setFound] = useState<Verified>();
  useEffect(() => {
    verify(program).then(setFound, (error) => setFound({ error: String(error) }));
    return () => void verify(program, true).catch(() => undefined);
  }, []);
  const list = (name: string, files: string[] | undefined, color: string) => files?.length ? (
    <>
      <Head right={`${files.length} file`}>{name}</Head>
      <Focusable className="gh-card" onActivate={() => undefined} style={{ padding: "10px 12px", flex: "none" }}>
        {files.slice(0, 60).map((file) => <div key={file} style={{ fontSize: "12px", lineHeight: "17px", wordBreak: "break-all", color }}>{file}</div>)}
      </Focusable>
    </>
  ) : null;
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Kiểm tra file {title}</div>
      <div className="gh" style={{ padding: 0, marginTop: "6px" }}>
        {!found && <Empty>Đang đọc từng file. Đóng cửa sổ này là dừng.</Empty>}
        {found?.error && <Empty>{found.error === "busy" ? "Đang kiểm tra một game khác." : explain(found.error)}</Empty>}
        {found && !found.error && found.basis === false && <Empty>Chưa có căn cứ: game này không kèm danh sách kiểm tra (.sfv, .md5, .sha256), nên app không biết file nào là đúng.</Empty>}
        {found?.basis && (
          <>
            <Text bold wrap color={found.missing?.length || found.changed?.length ? AMBER : GREEN}>{`${found.good}/${found.total} file đúng`}</Text>
            {list("Thiếu", found.missing, "#ff8a8a")}
            {list("Khác bản gốc", found.changed, AMBER)}
            {!!found.changed?.length && <Text size={11} color={SUB} wrap>File khác bản gốc có thể là mod, Việt hóa hoặc OptiScaler bạn đã cài. App không sửa và không xóa gì.</Text>}
          </>
        )}
      </div>
    </ModalRoot>
  );
}
export function verifyGame(title: string, program?: string | null, steams?: number): void {
  if (steams) {
    try {
      (window as any).SteamClient.Apps.VerifyApp(steams);
      say(title, "Steam đang kiểm tra file. Xem trong mục Tải xuống của Steam.");
    } catch {
      say(title, "Steam chưa nhận lệnh kiểm tra file.");
    }
    return;
  }
  if (!program) return say(title, "App chưa biết file chạy của game này.");
  showModal(<VerifyModal title={title} program={program} />);
}

// ---- the version before

const older = callable<[take?: boolean], { version?: string; file?: string; error?: string }>("older_version");
export async function goBack(): Promise<void> {
  const one = await older().catch((error) => ({ error: String(error), version: undefined }));
  if (one.error) return say("Game Hub", "Bản cũ cất trên máy bị hỏng. Cài lại từ file ZIP bạn đã tải.");
  if (!one.version) return say("Game Hub", "Chưa có bản cũ nào được cất. App cất bản đang dùng, nên từ lần cập nhật sau mới quay lại được.");
  showModal(
    <ConfirmModal
      strTitle={`Quay lại bản ${one.version}?`}
      strDescription="App chép file ZIP của bản đó vào Downloads. Bạn cài nó trong Decky, mục Developer, Install from ZIP. Save, cúp và cài đặt giữ nguyên."
      strOKButtonText="Chép vào Downloads"
      strCancelButtonText="Không"
      onOK={async () => {
        const answer = await older(true).catch(() => ({ file: undefined }));
        say("Game Hub", answer.file ? `Đã chép ${answer.file} vào Downloads.` : "Chưa chép được.");
      }}
    />,
  );
}
