import { ConfirmModal, showModal } from "@decky/ui";
import { useEffect, useReducer, useState } from "react";
import { LuBellRing, LuCheck, LuPower, LuRefreshCw, LuSearch, LuX } from "react-icons/lu";

import { callable } from "./calls";
import { games, loadFiled, loadSupport, loadTrophies, playedMs, state } from "./data";
import type { Whole } from "./data";
import { ask } from "./install";
import { Box, DIM, FINE, Icon, PadRow, Pill, Row, T, WARN } from "./panel";
import { toast as show } from "./popup";
import { fault, note } from "./recorder";
import { ago, explain, say } from "./shared";
import { plain } from "./steamtime";
import { learnTrophies } from "./trophies";
import { MARKS, trackOf } from "./support";
import { easiest, judge } from "./verdict";
import type { Ground, Verdict } from "./verdict";

/** Whether a game's achievements will reach the user, shown step by step, and
 * the two things that can be done for it: turning it on, and trying it. */

interface Rehearsal {
  seen?: boolean;
  once?: boolean;
  replaced?: boolean;
  ms?: number;
  trophy?: { title: string; icon: string };
  error?: string;
}
const rehearse = callable<[title: string, steam: number, writer: string], Rehearsal>("rehearse_trophy");
const seek = callable<[shortcut: number, steam: number, since?: number], { fresh?: { path: string; modified: number }[]; error?: string }>("seek_sources");
const choose = callable<[shortcut: number, steam: number, player: string], { error?: string }>("choose_source");
/** What was found when it was looked for anew, by game. */
const sought: Record<string, { path: string; modified: number }[]> = {};
/** When a game closed whose achievements aren't read yet: what it wrote while
 * it was played. Only the names are read, and nothing is counted as reached. */
export async function seekAfter(title: string, sinceMs: number): Promise<void> {
  const game = games().find((one) => one.title === title);
  const steam = game?.steam ?? game?.trophies?.steam;
  if (!game?.shortcut || !steam || game.steams) return;
  await loadSupport();
  if (["proven", "none"].includes(trackFor(game)?.mark ?? "")) return;
  const answer = await seek(game.shortcut, steam, Math.floor(sinceMs / 1000)).catch(() => undefined);
  if (answer?.fresh) sought[game.key] = answer.fresh;
  note("sources after play", { title, files: answer?.fresh?.map((one) => one.path) });
}
const facts = callable<[], { watching: boolean }>("health_facts");
type Step = [name: string, good: boolean | undefined, text: string];
interface Tried {
  atMs: number;
  steps: Step[];
  /** What the user said of the popup. */
  saw?: boolean;
  /** For which copy and reader it counts. */
  of: string;
}
const KEEP = "gamehub-cup-checks";
let tried: Record<string, Tried> | undefined;
const all = () => {
  if (!tried) {
    try {
      tried = JSON.parse(localStorage.getItem(KEEP) ?? "{}") as Record<string, Tried>;
    } catch {
      tried = {};
    }
  }
  return tried;
};
const keep = () => {
  try {
    localStorage.setItem(KEEP, JSON.stringify(all()));
  } catch {
    // for this time only
  }
};

export const trackFor = (game: Whole, app?: number) => trackOf(game, state.support, state.filed[String(game.shortcut ?? app ?? "")]);

/** Gives the game's stand-in the list it lacks. */
export async function turnOn(game: Whole) {
  const answer = await ask("record", { skip: (state.settings.cupsOff ?? []).filter((one) => one !== (game.steam ?? game.trophies?.steam)) }).catch((error) => ({ error: String(error) }));
  await loadSupport();
  if (answer?.error) return say(game.title, explain(answer.error));
  const one = (answer?.games ?? []).find((other: { title: string }) => plain(other.title) === plain(game.title));
  say(game.title, one?.step === "on" || one?.step === "was" ? "Đã bật ghi cúp. Có hiệu lực từ lần mở game tới." : one?.step === "failed" ? one.why === "no numbers" ? "Danh sách cúp của Steam không có số để ghép với bộ Ubisoft." : "Chưa tải được danh sách cúp. Kiểm tra mạng rồi thử lại." : "Không tìm thấy chỗ để bật trong bản này.");
}

export function TrackBox({ game }: { game: Whole }) {
  const [, again] = useReducer((count: number) => count + 1, 0);
  const track = trackFor(game);
  const steam = game.steam ?? game.trophies?.steam;
  if (!track) return null;
  const { color, icon } = MARKS[track.mark];
  const of = `${game.shortcut ?? ""}/${track.writer ?? ""}`;
  const last = all()[game.key]?.of === of ? all()[game.key] : undefined;
  const good = last && last.steps.every((one) => one[1] !== false) && last.saw !== false;
  const go = async () => {
    const counted = () => state.trophies.reduce((sum, one) => sum + one.unlocked, 0);
    await loadSupport();
    await loadTrophies();
    const before = counted();
    const now = trackFor(game);
    const file = state.filed[String(game.shortcut ?? "")]?.records.find((one) => one.state !== "folder");
    const total = game.trophies?.complete ? game.trophies.total : 0;
    const alive = await facts().catch(() => ({ watching: false }));
    const one = steam ? await rehearse(game.title, steam, track.writer ?? "").catch((error): Rehearsal => ({ error: String(error) })) : { error: "no list" };
    await loadTrophies();
    const same = counted() === before;
    const steps: Step[] = [
      ["Danh sách cúp", total > 0 ? true : undefined, total ? `${total} cúp` : "Chưa có"],
      ["File của game", now?.mark === "no" ? false : file ? !["binary", "unknown", "large", "several"].includes(file.state) : undefined, file ? (file.state === "empty" ? "0 cúp" : file.state === "several" ? "Nhiều hồ sơ" : file.state === "signals" ? "Có cúp" : "Không đọc được") : now?.short === "Lúc chơi" ? "Không cần file" : now?.mark === "no" ? "Không có" : "Chưa tạo"],
      ["Bộ theo dõi", alive.watching, alive.watching ? "Đang chạy" : "Mất theo dõi"],
      ["Đọc file mẫu", one.error?.includes("no list") ? undefined : !!one.seen, one.seen ? `${one.ms} ms` : one.error?.includes("no list") ? "Chưa thử" : "Không thấy"],
      ["Chống báo trùng", one.seen ? !!one.once && !!one.replaced : undefined, one.seen ? (one.once && one.replaced ? "Đạt" : "Báo lặp") : "Chưa thử"],
      ["Cúp thật giữ nguyên", same, same ? "Không đổi" : "Bị đổi"],
    ];
    all()[game.key] = { atMs: Date.now(), steps, of };
    keep();
    note("cup check", { title: game.title, steps });
    if (one.seen) show({ kind: "trophy", title: one.trophy?.title ?? "Cúp thử", text: "Thử thông báo · Không tính cúp", more: game.title, icon: one.trophy?.icon, steam: steam ?? undefined });
    again();
  };
  const reload = async () => {
    const answer = await learnTrophies(game.title, steam ?? 0).catch((error) => ({ error: String(error), count: 0 }));
    await loadTrophies();
    const count = (answer as { count?: number }).count ?? 0;
    say(game.title, answer.error ? "Chưa tải được danh sách. Danh sách cũ vẫn giữ nguyên." : count ? `Đã có danh sách ${count} cúp.` : "Steam chưa trả về danh sách cho game này.");
    again();
  };
  const shortcut = game.shortcut ?? 0;
  const look = async () => {
    const answer = await seek(shortcut, steam ?? 0).catch((error) => ({ error: String(error), fresh: undefined }));
    await loadSupport();
    if (answer.fresh) sought[game.key] = answer.fresh;
    say(game.title, answer.error ? "Chưa dò được. Thử lại sau." : answer.fresh?.length ? `Có ${answer.fresh.length} file vừa được ghi` : "Không thấy file cúp nào mới trong 6 giờ qua.");
    again();
  };
  const pick = async (id: string) => {
    const answer = await choose(shortcut, steam ?? 0, id).catch((error) => ({ error: String(error) }));
    await loadFiled();
    say(game.title, answer.error ? "File đó không còn ở đó. Dò lại nguồn." : "Đã chọn hồ sơ này để đọc cúp.");
    again();
  };
  const players = state.filed[String(shortcut)]?.records.find((one) => one.players?.length)?.players;
  const saw = (yes: boolean) => {
    if (last) last.saw = yes;
    keep();
    if (!yes) fault("popup-unseen", "Người dùng không thấy thông báo thử", { title: game.title });
    again();
  };
  const popup = last?.steps.find((one) => one[0] === "Đọc file mẫu")?.[1] === true;
  const word = track.mark === "ready" && good && popup ? "Sẵn sàng" : track.short;
  return (
    <div className="gh-n" style={{ padding: 0, margin: 0, minHeight: 0, flex: "none" }}>
      <Box style={{ gap: "7px" }}>
        <Row gap={8}>
          <Icon size={18} color={color}>{icon}</Icon>
          <T size={13} bold={700} color={color} style={{ flex: 1 }}>{word}</T>
          {last && <T size={10} color={DIM} style={{ flex: "none" }}>{ago(last.atMs)}</T>}
        </Row>
        {!last && <T size={11.5} color={DIM} lines={2}>{track.long}</T>}
        {last && popup && last.saw === undefined && (
          <PadRow gap={6} style={{ padding: 0, margin: 0 }}>
            <Pill wide open={() => saw(true)}>Đã thấy</Pill>
            <Pill wide open={() => saw(false)}>Không thấy</Pill>
          </PadRow>
        )}
        {players && <T size={11} color={DIM}>Chọn nguồn: hồ sơ nào là của bạn?</T>}
        {players?.map((one) => (
          <PadRow key={one.id} gap={6} style={{ padding: 0, margin: 0 }}>
            <Pill wide icon={one.chosen ? <LuCheck /> : undefined} open={() => pick(one.id)}>{`Hồ sơ ${one.name} · ${ago(one.modified)}`}</Pill>
          </PadRow>
        ))}
        {sought[game.key]?.map((one) => <T key={one.path} size={10} color={DIM} lines={2}>{`${one.path} · ${ago(one.modified)}`}</T>)}
        {steam && !game.steams && (
          <PadRow gap={6} style={{ padding: 0, margin: 0 }}>
            {shortcut > 0 && track.mark !== "proven" && <Pill wide icon={<LuSearch />} open={look}>Dò lại nguồn</Pill>}
            {!game.trophies?.complete && <Pill wide icon={<LuRefreshCw />} open={reload}>Tải danh sách</Pill>}
          </PadRow>
        )}
        <PadRow gap={6} style={{ padding: 0, margin: 0 }}>
          {track.mark === "step" && state.support[steam ?? 0]?.step === "off" && <Pill main wide icon={<LuPower />} open={() => turnOn(game)}>Bật ngay</Pill>}
          {!game.steams && track.mark !== "none" && <Pill wide icon={<LuBellRing />} open={go}>{last ? "Kiểm tra lại" : "Kiểm tra cúp"}</Pill>}
        </PadRow>
        {last && (
          <div style={{ display: "flex", flexDirection: "column", gap: "2px" }}>
            {[...last.steps, ["Thông báo", last.saw, last.saw === undefined ? (popup ? "Bạn có thấy không?" : "Chưa thử") : last.saw ? "Đã thấy" : "Không thấy"] as Step, ["Cúp thật", track.mark === "proven" ? true : undefined, track.mark === "proven" ? "Đã nhận" : "Đang chờ"] as Step].map(([name, fine, text]) => (
              <Row key={name} gap={7} style={{ height: "17px" }}>
                <Icon size={13} color={fine ? FINE : fine === false ? "#ff8a8a" : "#6b7486"}>
                  {fine ? <LuCheck /> : fine === false ? <LuX /> : <span style={{ width: "7px", height: "7px", borderRadius: "4px", border: "1.5px solid currentColor" }} />}
                </Icon>
                <T size={11.5} style={{ flex: 1 }}>{name}</T>
                <T size={11} color={fine === false ? "#ff8a8a" : DIM} style={{ flex: "none" }}>{text}</T>
              </Row>
            ))}
          </div>
        )}
      </Box>
    </div>
  );
}

// ---- does this very copy write them: to keep it, or to look for another

interface Trial {
  startMs: number;
  /** Real ones there were when it began. */
  before: number;
  reachedMs?: number;
  ground: Ground;
  seen?: Verdict["sure"];
  atMs: number;
  /** The program it was: another copy begins anew. */
  of: string;
  changed?: boolean;
  /** How long it had been played when it began. */
  hadMs: number;
}
const ground = callable<[shortcut: number, steam: number], Ground & { error?: string }>("cup_ground");
const TRIALS = "gamehub-cup-trials";
const COLORS: Record<Verdict["sure"], string> = { yes: FINE, no: "#ff8a8a", likely: "#8fc7ff", unlikely: WARN, waiting: WARN };
let trials: Record<string, Trial> | undefined;
const allTrials = () => {
  if (!trials) {
    try {
      trials = JSON.parse(localStorage.getItem(TRIALS) ?? "{}") as Record<string, Trial>;
    } catch {
      trials = {};
    }
  }
  return trials;
};
const keepTrials = () => {
  try {
    localStorage.setItem(TRIALS, JSON.stringify(allTrials()));
  } catch {
    // for this time only
  }
};
const real = (game: Whole) => game.trophies?.trophies.filter((one) => one.unlock?.how === "detected" && !one.hub && !one.own && one.way !== "save" && one.way !== "hours").length ?? 0;

/** The verdict of a game's copy, out of what is known now. */
export function verdictOf(game: Whole): Verdict | undefined {
  const track = trackFor(game);
  if (!track || game.steams || track.mark === "none") return undefined;
  const filed = state.filed[String(game.shortcut ?? "")];
  const steam = game.steam ?? game.trophies?.steam;
  const step = steam ? state.support[steam]?.step : undefined;
  const files = (filed?.records ?? []).filter((one) => one.state !== "folder").sort((a, b) => b.modified - a.modified);
  const trial = allTrials()[game.key];
  const live = step === "live";
  return judge({
    received: real(game),
    before: trial?.before,
    keeper: track.writer ?? (live ? "nhận lúc chơi" : undefined),
    readable: live || !!files.find((one) => ["empty", "signals"].includes(one.state)) || (!files.length && !!filed?.keepers.some((one) => one.read)),
    list: step !== "off",
    fileMs: files[0]?.modified,
    fileHas: files.some((one) => one.state === "signals"),
    ground: trial?.ground ?? {},
    startMs: trial?.startMs,
    playedMs: trial ? playedMs(game) - trial.hadMs : 0,
    changed: trial?.changed,
    reachedMs: trial?.reachedMs,
  });
}

function begin(game: Whole, there: Ground): Trial {
  const last = allTrials()[game.key];
  const now = Date.now();
  const other = !!last?.of && !!there.copy && last.of !== there.copy;
  const next = last && !other ? { ...last, of: last.of || there.copy || "", ground: there, atMs: now } : { startMs: now, before: real(game), ground: there, atMs: now, of: there.copy ?? "", changed: other || undefined, hadMs: playedMs(game) };
  allTrials()[game.key] = next;
  keepTrials();
  return next;
}

export function CopyBox({ game }: { game: Whole }) {
  const [busy, setBusy] = useState("");
  const [, again] = useReducer((count: number) => count + 1, 0);
  const shortcut = game.shortcut ?? 0;
  const steam = game.steam ?? game.trophies?.steam ?? 0;
  useEffect(() => {
    if (!shortcut) return;
    void ground(shortcut, steam).then((there) => { if (!there.error) { begin(game, there); again(); } }, () => undefined);
  }, [shortcut]);
  const verdict = verdictOf(game);
  if (!verdict) return null;
  const mine = allTrials()[game.key];
  const target = easiest(game.trophies?.trophies ?? []);
  const look = async (reached: boolean) => {
    setBusy(reached ? "Đang chờ game ghi" : "Đang xem");
    const now = Date.now();
    const there = await ground(shortcut, steam).catch(() => ({}) as Ground);
    const trial = begin(game, there);
    // some write only after a while: a minute is given before it is a no
    for (let round = 0; round < (reached ? 12 : 1); round++) {
      await loadTrophies();
      await loadFiled();
      const fresh = games().find((one) => one.key === game.key) ?? game;
      if (real(fresh) > trial.before || verdictOf(fresh)?.sure === "yes") break;
      if (reached) await new Promise((done) => setTimeout(done, 5000));
    }
    await loadSupport();
    if (reached) trial.reachedMs = now;
    const fresh = games().find((one) => one.key === game.key) ?? game;
    const end = verdictOf(fresh);
    trial.seen = end?.sure;
    keepTrials();
    note("cup trial", { title: game.title, sure: end?.sure, said: end?.title, reached });
    setBusy("");
  };
  const color = COLORS[verdict.sure];
  return (
    <div className="gh-n" style={{ padding: 0, margin: 0, minHeight: 0, flex: "none" }}>
    <Box style={{ gap: "6px", borderColor: verdict.sure === "yes" || verdict.sure === "no" ? color : undefined }}>
      <Row gap={8}>
        <T size={11} color={DIM} style={{ flex: 1 }}>Bản này có ghi cúp không?</T>
        {mine && <T size={10} color={DIM} style={{ flex: "none" }}>{ago(mine.atMs)}</T>}
      </Row>
      <T size={14} bold={700} color={color}>{busy || verdict.title}</T>
      <T size={11.5} lines={3}>{verdict.text}</T>
      <T size={11.5} bold lines={2}>{verdict.advice}</T>
      {verdict.sure !== "yes" && target && (
        <T size={11} color={DIM} lines={3}>{`Cúp dễ nhất để thử: ${target.title}${target.description ? `. ${target.description}` : ""} (${Math.round(target.percent!)}% người chơi có)`}</T>
      )}
      {verdict.sure !== "yes" && (
        <PadRow gap={6} style={{ padding: 0, margin: 0 }}>
          <Pill wide off={!!busy} icon={<LuRefreshCw />} open={() => void look(false)}>{mine ? "Kiểm tra lại" : "Kiểm tra bản này"}</Pill>
          <Pill wide off={!!busy} icon={<LuCheck />} open={() => ask1(() => void look(true))}>Tôi vừa đạt cúp</Pill>
        </PadRow>
      )}
      {mine?.reachedMs && verdict.sure === "no" && <Pill off={!!busy} open={() => { delete allTrials()[game.key]; keepTrials(); setBusy(""); void look(false); }}>Bấm nhầm, thử lại từ đầu</Pill>}
    </Box>
    </div>
  );
}
const ask1 = (run: () => void) => showModal(<ConfirmModal strTitle="Game đã báo bạn đạt cúp?" strDescription="Chỉ bấm khi bạn vừa làm xong điều kiện của một cúp trong game. App chờ tối đa một phút xem game có ghi không rồi kết luận." strOKButtonText="Đã đạt" strCancelButtonText="Hủy" onOK={run} />);

/** What was found out of every game that was checked, for the report. */
export const checkedCups = () => Object.entries(all()).map(([key, one]) => ({ game: key, atMs: one.atMs, saw: one.saw, reader: one.of.split("/")[1] || "", steps: one.steps }));
