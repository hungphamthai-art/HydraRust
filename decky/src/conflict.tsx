import { showModal } from "@decky/ui";
import { useState } from "react";
import { LuCheck, LuCloud, LuHistory, LuMonitor, LuRefreshCw } from "react-icons/lu";

import { loadSaves, state } from "./data";
import type { Whole } from "./data";
import { ACCENT, Empty, Press } from "./kit";
import { Behind, DIM, FINE, Icon, PadRow, Pill, Row, T, WARN } from "./panel";
import { GameModal } from "./places";
import { choose, explain, say, size } from "./shared";

/** Two saves of one game, side by side. Nothing is chosen for the user, and
 * the one that isn't taken stays on Drive as a version of its own. */
export function ConflictPage({ game, back }: { game: Whole; back: () => void }) {
  const save = game.save;
  const [mine, setMine] = useState(true);
  const [working, setWorking] = useState(false);
  const other = save?.versions.find((one) => one.newest) ?? save?.versions[0];
  if (!save || !other || save.status !== "conflict") return <Empty>Game này không còn xung đột save.</Empty>;
  const all = () => showModal(<GameModal game={save} done={loadSaves} />);
  const take = async () => {
    setWorking(true);
    const answer = await choose(save.game, save.system, mine ? "" : other.id).catch((error) => ({ error: String(error) }));
    setWorking(false);
    if (answer?.error) return say(game.title, explain(answer.error));
    say(game.title, mine ? "Đã giữ bản trên máy này." : `Đã lấy bản từ ${other.device}.`);
    await loadSaves();
    back();
  };
  const newer = save.localModifiedMs >= other.createdMs;
  const side = (here: boolean) => {
    const on = here === mine;
    const at = new Date(here ? save.localModifiedMs : other.createdMs);
    const rows: [string, string, string?][] = [
      ["Ngày", at.toLocaleDateString("vi-VN", { day: "2-digit", month: "2-digit" })],
      ["Giờ", at.toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" }), here === newer ? FINE : undefined],
      ["Nặng", size(here ? save.localSize : other.size)],
    ];
    return (
      <Press key={String(here)} open={() => setMine(here)} className="gh-press gh-box" name="Chọn bản này" style={{ flex: "1 1 0", minWidth: 0, gap: "4px", ...(on ? { borderColor: ACCENT, background: "var(--gh-soft)" } : {}) }}>
        <Row gap={6}>
          <Icon color={on ? ACCENT : "#8fc7ff"}>{here ? <LuMonitor /> : <LuCloud />}</Icon>
          <T size={12.5} bold={700} style={{ flex: 1 }}>
            {here ? "Máy này" : "Trên Drive"}
          </T>
          <span style={{ width: "16px", height: "16px", boxSizing: "border-box", borderRadius: "8px", border: on ? "5px solid #fff" : "2px solid #6b7486", flex: "none" }} />
        </Row>
        <T size={10.5} color={DIM}>
          {here ? (state.about?.device ?? "Bazzite") : other.device}
        </T>
        {rows.map(([name, value, color]) => (
          <Row key={name} gap={4}>
            <T size={10.5} color={DIM} style={{ flex: 1 }}>
              {name}
            </T>
            <T size={11} bold color={color} style={{ flex: "none" }}>
              {value}
            </T>
          </Row>
        ))}
      </Press>
    );
  };
  return (
    <>
      <Behind title={game.title} steam={game.steam} high={96} />
      <div>
        <T size={17} bold={700}>
          {game.title}
        </T>
        <T size={11.5} color="#ffb3b3">
          Hai bản khác nhau, chọn bản muốn giữ
        </T>
      </div>
      <PadRow style={{ alignItems: "stretch", padding: 0, margin: 0 }}>
        {side(true)}
        {side(false)}
      </PadRow>
      <Row gap={6}>
        <Icon size={14} color={WARN}>
          <LuRefreshCw />
        </Icon>
        <T size={11} bold color={WARN}>
          Bản không chọn vẫn còn trên Drive
        </T>
      </Row>
      <Pill main off={working} icon={<LuCheck />} open={take}>
        {working ? "Đang chuyển" : mine ? "Giữ bản trên máy này" : "Lấy bản trên Drive"}
      </Pill>
      <PadRow>
        <Pill wide icon={<LuHistory />} open={all}>
          Xem mọi bản
        </Pill>
        <Pill wide open={back}>
          Để sau
        </Pill>
      </PadRow>
    </>
  );
}
