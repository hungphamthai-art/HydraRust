import {
  ButtonItem,
  DialogButton,
  Focusable,
  ModalRoot,
  PanelSection,
  PanelSectionRow,
  Spinner,
  showModal,
  staticClasses,
} from "@decky/ui";
import { addEventListener, callable, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import { FaCheck, FaLock, FaTrophy } from "react-icons/fa";

import { AMBER, BLUE, Bar, Cover, GREEN, GREY, explain, minor, oneLine, row, say } from "./shared";

interface Trophy {
  name: string;
  title: string;
  description: string;
  icon: string;
  hidden: boolean;
  points?: number;
  percent?: number;
  unlock: { atMs: number; how: "detected" | "manual"; proof?: string } | null;
  device: string;
  own: boolean;
}
interface GameTrophies {
  key: string;
  title: string;
  steam: number | null;
  unlocked: number;
  points: number;
  /** The whole list is known, not only what was reached. */
  complete: boolean;
  trophies: Trophy[];
}

const getTrophies = callable<[], { games?: GameTrophies[]; error?: string }>("trophies");
const scanTrophies = callable<[], { news?: { trophies: unknown[] }[]; error?: string }>("scan_trophies");
const markTrophy = callable<
  [title: string, steam: number, name: string, done: boolean],
  { error?: string }
>("mark_trophy");

function useTrophies() {
  const [games, setGames] = useState<GameTrophies[]>();
  const load = useCallback(async () => {
    const answer = await getTrophies().catch(() => undefined);
    setGames(answer?.games ?? []);
  }, []);
  useEffect(() => {
    load();
    const listener = addEventListener("reached", load);
    return () => removeEventListener("reached", listener);
  }, [load]);
  return { games, load };
}

export function TrophySection() {
  const { games, load } = useTrophies();
  const [working, setWorking] = useState(false);
  const scan = async () => {
    setWorking(true);
    const answer = await scanTrophies().catch((error) => ({ error: String(error), news: undefined }));
    setWorking(false);
    const found = (answer.news ?? []).reduce((sum, one) => sum + one.trophies.length, 0);
    say("Thành tựu", answer.error ? explain(answer.error) : found ? `Tìm thấy thêm ${found}.` : "Không có gì mới.");
    load();
  };
  const reached = (games ?? []).reduce((sum, game) => sum + game.unlocked, 0);
  return (
    <PanelSection title={reached ? `Thành tựu (${reached})` : "Thành tựu"}>
      {!games && <Spinner style={{ height: "1.5em" }} />}
      {games && !games.length && (
        <div style={minor}>Chưa có. App đọc thành tựu từ file của game ngoài Steam, kể cả cái bạn đạt từ trước.</div>
      )}
      {(games ?? []).slice(0, 5).map((game) => (
        <GameLine key={game.key} game={game} done={load} />
      ))}
      <PanelSectionRow>
        <ButtonItem layout="below" disabled={working} onClick={scan}>
          <span style={{ ...row, justifyContent: "center", gap: "8px" }}>
            <FaTrophy /> {working ? "Đang tìm…" : "Tìm thành tựu đã đạt"}
          </span>
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}

function GameLine({ game, done }: { game: GameTrophies; done: () => void }) {
  const [focused, setFocused] = useState(false);
  const open = () => showModal(<TrophyModal game={game} done={done} />);
  const total = game.trophies.length;
  return (
    <Focusable
      onActivate={open}
      onClick={open}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{
        ...row,
        padding: "7px",
        marginBottom: "6px",
        borderRadius: "10px",
        background: focused ? "#ffffff2e" : "#ffffff0d",
      }}
    >
      <Cover game={{ steamId: game.steam }} />
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ ...oneLine, fontSize: "13px", lineHeight: "17px", fontWeight: 600, color: "#fff" }}>
          {game.title}
        </div>
        <div style={{ ...minor, marginBottom: "3px" }}>
          {game.complete ? `${game.unlocked}/${total}` : `Đã đạt ${game.unlocked}`}
          {game.points ? `, ${game.points} điểm` : ""}
        </div>
        {game.complete && <Bar part={game.unlocked / Math.max(1, total)} color={game.unlocked === total ? AMBER : GREEN} />}
      </div>
    </Focusable>
  );
}

const when = (trophy: Trophy) => {
  if (!trophy.unlock) return "";
  const date = trophy.unlock.atMs ? new Date(trophy.unlock.atMs).toLocaleDateString("vi-VN") : "không rõ ngày";
  const how = trophy.unlock.how === "manual" ? "bạn tự đánh dấu" : `đọc từ ${trophy.unlock.proof || "file của game"}`;
  return `${date}, ${how}, ${trophy.device}`;
};

function TrophyModal({ game, done, closeModal }: { game: GameTrophies; done: () => void; closeModal?: () => void }) {
  const [list, setList] = useState(game.trophies);
  const [filter, setFilter] = useState<"all" | "done" | "left">("all");
  const mark = async (trophy: Trophy) => {
    const on = !trophy.unlock;
    const answer = await markTrophy(game.title, game.steam ?? 0, trophy.name, on).catch((error) => ({
      error: String(error),
    }));
    if (answer?.error) {
      say(game.title, explain(answer.error));
      return;
    }
    setList(
      list.map((one) =>
        one === trophy
          ? { ...one, unlock: on ? { atMs: Date.now(), how: "manual" as const } : null, device: "máy này" }
          : one,
      ),
    );
    done();
  };
  const shown = list.filter((one) => filter === "all" || (filter === "done") === !!one.unlock);
  const choice = (name: typeof filter, label: string) => (
    <DialogButton
      style={{ minWidth: 0, fontSize: "13px", background: filter === name ? BLUE : undefined }}
      onClick={() => setFilter(name)}
    >
      {label}
    </DialogButton>
  );
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{game.title}</div>
      <div style={minor}>
        {list.filter((one) => one.unlock).length} đã đạt{game.complete ? ` trên ${list.length}` : ""}. Bấm vào một thành
        tựu chưa đạt để tự đánh dấu. Cái đọc từ file của game thì không sửa được.
      </div>
      <Focusable style={{ display: "flex", gap: "6px", margin: "10px 0" }}>
        {choice("all", "Tất cả")}
        {choice("done", "Đã đạt")}
        {choice("left", "Chưa đạt")}
      </Focusable>
      <Focusable>
        {shown.map((trophy) => (
          <TrophyLine
            key={trophy.name}
            trophy={trophy}
            press={trophy.unlock?.how === "detected" ? undefined : () => mark(trophy)}
          />
        ))}
      </Focusable>
      <DialogButton style={{ marginTop: "14px" }} onClick={closeModal}>
        Đóng
      </DialogButton>
    </ModalRoot>
  );
}

function TrophyLine({ trophy, press }: { trophy: Trophy; press?: () => void }) {
  const [focused, setFocused] = useState(false);
  const secret = trophy.hidden && !trophy.unlock;
  const color = trophy.unlock ? ((trophy.percent ?? 100) < 10 ? AMBER : GREEN) : GREY;
  return (
    <Focusable
      onActivate={press ?? (() => undefined)}
      onClick={press}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{ ...row, padding: "7px 8px", borderRadius: "10px", background: focused ? "#ffffff2e" : "transparent" }}
    >
      {trophy.icon && !secret ? (
        <img
          src={trophy.icon}
          loading="lazy"
          style={{ width: "38px", height: "38px", borderRadius: "6px", filter: trophy.unlock ? undefined : "grayscale(1)" }}
        />
      ) : (
        <div
          style={{
            width: "38px",
            height: "38px",
            flex: "none",
            borderRadius: "6px",
            background: `${color}2e`,
            color,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          {trophy.unlock ? <FaCheck /> : <FaLock />}
        </div>
      )}
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ ...oneLine, fontSize: "14px", lineHeight: "18px", fontWeight: 600, color: "#fff" }}>
          {secret ? "Thành tựu ẩn" : trophy.title}
        </div>
        <div style={{ ...minor, ...oneLine }}>{secret ? "Đạt được mới biết" : trophy.description}</div>
        {trophy.unlock && <div style={{ ...minor, ...oneLine, fontSize: "10px", color }}>{when(trophy)}</div>}
      </div>
      {trophy.points ? <div style={minor}>{trophy.points}</div> : null}
    </Focusable>
  );
}
