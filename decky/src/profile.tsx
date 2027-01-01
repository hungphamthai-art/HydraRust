import type { CSSProperties, ReactNode } from "react";
import { LuClock, LuGamepad2, LuTrophy } from "react-icons/lu";

import { games, level, state } from "./data";
import { Emblem, nextRank, rankOf, two } from "./emblem";
import { ACCENT, Card, Meter, Press, SUB, Text, grow, line } from "./kit";
import { oneLine } from "./shared";

/** Name of who is signed in to Steam, when Steam tells. */
function steamUser(): string {
  const all = window as any;
  try {
    const own = all.friendStore?.m_self ?? all.g_FriendsUIApp?.m_FriendStore?.m_self;
    const persona = own?.persona ?? own?.m_persona;
    const user = all.App?.m_CurrentUser;
    return persona?.m_strPlayerName || user?.strPersonaName || user?.strAccountName || "Người chơi";
  } catch {
    return "Người chơi";
  }
}
export const reachedOf = () => state.trophies.reduce((sum, game) => sum + game.trophies.filter((one) => one.unlock && !one.own && !one.hub).length, 0);

function Stat({ icon, value, name }: { icon: ReactNode; value: string; name: string }) {
  return (
    <div className="gh-card" style={{ background: "var(--gh-card)", minWidth: 0, padding: "10px 4px 11px", display: "flex", flexDirection: "column", alignItems: "center", gap: "5px" }}>
      <span style={{ display: "flex", fontSize: "18px", color: ACCENT }}>{icon}</span>
      <div style={{ fontSize: "21px", lineHeight: "27px", fontWeight: 600 }}>{value}</div>
      <Text size={12.5} color={SUB}>
        {name}
      </Text>
    </div>
  );
}

/** Who plays, how far, and what stands behind it. */
export function Profile({ open, plain }: { open?: () => void; plain?: boolean }) {
  const name = steamUser();
  const { level: at, have, need } = level();
  const rank = rankOf(at);
  const next = nextRank(at);
  const hours = Math.floor((state.timeline.summary?.totalMs ?? 0) / 3600000);
  const inside = (
    <div style={{ ...line, gap: "14px" }}>
      <Emblem level={at} size={58} />
      <div style={grow}>
        <Text size={17} bold>
          {name}
        </Text>
        <div style={{ ...oneLine, fontSize: "12.5px", lineHeight: "19px", color: rank.glow }}>
          LEVEL {two(at)} · {rank.name.toUpperCase()}
        </div>
        <div style={{ margin: "4px 0 5px" }}>
          <Meter part={have / need} color={rank.glow} />
        </div>
        <Text size={12.5} color={SUB}>
          {have.toLocaleString("vi-VN")} / {need.toLocaleString("vi-VN")} XP
        </Text>
        {plain && next && (
          <Text size={12} color={SUB}>
            Hạng {next.name} từ level {next.from}
          </Text>
        )}
      </div>
    </div>
  );
  const style: CSSProperties = { background: "var(--gh-raise)", padding: "13px 14px 13px 15px" };
  const card = open ? (
    <Press open={open} className="gh-press gh-raise" style={{ padding: style.padding }}>
      {inside}
    </Press>
  ) : (
    <Card style={style}>{inside}</Card>
  );
  if (plain) return card;
  return (
    <>
      {card}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "10px" }}>
        <Stat icon={<LuGamepad2 />} value={String(games().filter((game) => game.installed || game.play || game.steams).length)} name="Trò chơi" />
        <Stat icon={<LuTrophy />} value={reachedOf().toLocaleString("vi-VN")} name="Thành tựu" />
        <Stat icon={<LuClock />} value={`${hours.toLocaleString("vi-VN")}h`} name="Đã chơi" />
      </div>
    </>
  );
}
