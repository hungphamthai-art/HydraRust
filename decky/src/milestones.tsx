import { LuMedal, LuTrophy } from "react-icons/lu";

import type { Milestone, Whole } from "./data";
import { Card, Head, Meter, SUB, Text, line } from "./kit";
import type { Trophy } from "./trophies";

/** Cups as on a console: how rare an achievement is says which one. */
export type Cup = "platinum" | "gold" | "silver" | "bronze";
export const CUPS: Record<Cup, string> = { platinum: "#a9d8ff", gold: "#ffcf4a", silver: "#c9d3de", bronze: "#d08a53" };
export const cupOf = (trophy: Trophy): Cup | undefined =>
  trophy.percent === undefined || trophy.percent === null
    ? trophy.rarity && trophy.rarity in CUPS
      ? (trophy.rarity as Cup)
      : undefined
    : trophy.percent < 10
      ? "gold"
      : trophy.percent < 30
        ? "silver"
        : "bronze";

/** How many of each were reached. The platinum one is for all of them. */
export function Cups({ trophies, complete }: { trophies: Trophy[]; complete: boolean }) {
  const count = (cup: Cup) => {
    const all = trophies.filter((one) => cupOf(one) === cup);
    return [all.filter((one) => one.unlock).length, all.length];
  };
  const real = trophies.filter((one) => cupOf(one) === "platinum");
  const done = complete && trophies.length > 0 && trophies.every((one) => one.unlock);
  if (!trophies.some(cupOf)) return null;
  return (
    <div style={{ ...line, justifyContent: "space-between" }}>
      {(["platinum", "gold", "silver", "bronze"] as Cup[]).map((cup) => {
        const [have, all] = cup === "platinum" ? (real.length ? count(cup) : [Number(done), 1]) : count(cup);
        return (
          <div key={cup} style={{ ...line, gap: "5px", opacity: have ? 1 : 0.55 }}>
            <LuTrophy color={CUPS[cup]} size={17} />
            <span style={{ fontSize: "12px", fontWeight: 700 }}>
              {have}
              <span style={{ color: SUB, fontWeight: 400 }}>/{all}</span>
            </span>
          </div>
        );
      })}
    </div>
  );
}

const cupOfMark = (one: Milestone): Cup =>
  one.name === "hub-all" ? "platinum" : /-(100|50|7)$/.test(one.name) ? "gold" : /-(25|10)$/.test(one.name) ? "silver" : "bronze";

/** Every game has these, whatever its copy writes down. */
export function Milestones({ game, all }: { game: Whole; all: Record<string, Milestone[]> }) {
  const list = all[game.key];
  if (!list?.length) {
    return game.steams ? null : (
      <>
        <Head>Cột mốc Game Hub</Head>
        <Card>
          <Text size={12} color={SUB} wrap>
            Chơi game này một phiên là cột mốc bắt đầu tính. Game nào cũng có, kể cả game không có thành tựu.
          </Text>
        </Card>
      </>
    );
  }
  const done = list.filter((one) => one.atMs !== null);
  return (
    <>
      <Head right={`${done.length} trên ${list.length}`}>Cột mốc Game Hub</Head>
      <Card style={{ display: "flex", flexDirection: "column", gap: "11px" }}>
        {[...list]
          .sort((a, b) => Number(b.atMs !== null) - Number(a.atMs !== null) || b.have / b.need - a.have / a.need)
          .map((one) => (
            <div key={one.name} style={{ ...line, opacity: one.atMs !== null ? 1 : 0.75 }}>
              <LuMedal color={one.atMs !== null ? CUPS[cupOfMark(one)] : SUB} size={24} style={{ flex: "none" }} />
              <div style={{ flex: 1, minWidth: 0 }}>
                <Text size={13} bold>
                  {one.title}
                </Text>
                <Text size={11} color={SUB}>
                  {one.description}
                  {one.atMs ? `, ${new Date(one.atMs).toLocaleDateString("vi-VN")}` : ""}
                </Text>
                {one.atMs === null && (
                  <div style={{ marginTop: "4px" }}>
                    <Meter part={one.have / Math.max(1, one.need)} />
                  </div>
                )}
              </div>
              {one.atMs === null && (
                <span style={{ flex: "none", fontSize: "11px", color: SUB }}>
                  {one.have}/{one.need}
                </span>
              )}
            </div>
          ))}
      </Card>
    </>
  );
}
