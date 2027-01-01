import { Focusable, ModalRoot, showModal } from "@decky/ui";
import { useId, useState } from "react";
import { LuBookMarked, LuCrown, LuFlame, LuGem, LuMountain, LuMilestone, LuSparkles, LuSwords, LuTarget, LuZap } from "react-icons/lu";

import { dayOf } from "./cups";
import { state } from "./data";
import { Empty, Head, List, ListRow, Meter, Press, SUB, Tabs, Text, grow, line } from "./kit";
import { TIERS, TIER_NAMES, ladders, nextOf, partOf, reachedOf, tierOf } from "./marks";
import type { Ladder, Rung, Sign, Tier, Trial } from "./marks";
import { Styles } from "./theme";

/** Game Hub's marks as medals: seven metals, each with a shape of its own, so
 * that a harder one is seen from afar. */

const METALS: Record<Tier, [light: string, middle: string, dark: string]> = {
  bronze: ["#ffd9b5", "#c67c42", "#6b3a17"],
  silver: ["#ffffff", "#bcc7d3", "#66727f"],
  gold: ["#fff3c0", "#f5bd35", "#9a6410"],
  platinum: ["#f4fbff", "#9fd0f5", "#4b7fb0"],
  diamond: ["#ffffff", "#6fe6f2", "#1c7f9c"],
  master: ["#ffe0ff", "#c46bff", "#5a1f9c"],
  legend: ["#fff0c9", "#ff7a3d", "#a31234"],
};
export const colorOf = (tier: Tier) => METALS[tier][1];
const SIGNS: Record<Sign, any> = {
  crown: LuCrown,
  gem: LuGem,
  spark: LuSparkles,
  flame: LuFlame,
  sword: LuSwords,
  books: LuBookMarked,
  bolt: LuZap,
  mountain: LuMountain,
  road: LuMilestone,
  target: LuTarget,
};

const hex = (r: number) => Array.from({ length: 6 }, (_, n) => [50 + r * Math.sin((n * Math.PI) / 3), 50 - r * Math.cos((n * Math.PI) / 3)]).map((p) => p.map((x) => x.toFixed(1)).join(" ")).join("L");
/** `points` spikes between two circles. */
const star = (points: number, outer: number, inner: number) =>
  Array.from({ length: points * 2 }, (_, n) => {
    const r = n % 2 ? inner : outer;
    return [50 + r * Math.sin((n * Math.PI) / points), 50 - r * Math.cos((n * Math.PI) / points)].map((x) => x.toFixed(1)).join(" ");
  }).join("L");
const WING = "M20 38C8 34 4 26 4 18c7 2 13 5 18 11M18 50C7 49 1 42 0 34c8 2 14 5 20 9M20 62C10 64 4 60 1 53c8 0 14 1 21 3";

export function Medal({ sign, tier, size = 54 }: { sign: Sign; tier?: Tier; size?: number }) {
  const id = useId();
  const off = !tier;
  const at = tier ? TIERS.indexOf(tier) : -1;
  const [light, middle, dark] = tier ? METALS[tier] : ["#59616d", "#3b424d", "#242a33"];
  const Icon = SIGNS[sign];
  const fill = `url(#${id})`;
  return (
    <div style={{ position: "relative", width: size, height: size, flex: "none", filter: off ? undefined : `drop-shadow(0 2px ${4 + at}px ${middle}77)` }}>
      <svg width={size} height={size} viewBox="0 0 100 100" style={{ display: "block", overflow: "visible" }}>
        <defs>
          <linearGradient id={id} x1="18" y1="6" x2="82" y2="96" gradientUnits="userSpaceOnUse">
            <stop stopColor={light} />
            <stop offset=".48" stopColor={middle} />
            <stop offset="1" stopColor={dark} />
          </linearGradient>
        </defs>
        {at >= 6 && <path d={`M${star(16, 50, 40)}Z`} fill={fill} opacity=".55" />}
        {at >= 5 && (
          <g fill="none" stroke={fill} strokeWidth="5" strokeLinecap="round">
            <path d={WING} />
            <path d={WING} transform="translate(100 0) scale(-1 1)" />
          </g>
        )}
        {at === 4 && <path d={`M${star(8, 49, 41)}Z`} fill={fill} opacity=".7" />}
        {at === 3 && <circle cx="50" cy="50" r="47" fill="none" stroke={fill} strokeWidth="3" strokeDasharray="10 5" />}
        <path d={`M${hex(at >= 3 ? 38 : 46)}Z`} fill={fill} />
        <path d={`M${hex(at >= 3 ? 31.500 : 38.500)}Z`} fill="#11151c" />
        <path d={`M${hex(at >= 3 ? 31.500 : 38.500)}Z`} fill={fill} opacity={off ? 0.12 : 0.26} />
      </svg>
      <div style={{ position: "absolute", inset: 0, display: "flex", alignItems: "center", justifyContent: "center", color: off ? "#7b8594" : light }}>
        <Icon size={Math.round(size * (at >= 3 ? 0.3 : 0.36))} strokeWidth={2.2} />
      </div>
    </div>
  );
}

const number = (value: number) => value.toLocaleString("vi-VN", { maximumFractionDigits: 1 });
/** "4/7 game", or for the hardest "khó nhất 0,8%". */
const words = (ladder: Ladder) => {
  const next = nextOf(ladder);
  if (ladder.id === "hard") return ladder.have >= 100 ? "Chưa có game trọn bộ" : `Khó nhất ${number(ladder.have)}%${next ? `, cần ${number(next.need)}%` : ""}`;
  return next ? `${number(ladder.have)}/${number(next.need)} ${ladder.unit}` : `${number(ladder.have)} ${ladder.unit}`;
};
const when = (rung: Rung) => (rung.atMs === null ? "" : rung.atMs ? dayOf(rung.atMs) : "Đã đạt");

function Close({ ladder, closeModal }: { ladder: Ladder; closeModal?: () => void }) {
  const tier = tierOf(ladder);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div style={{ ...line, gap: "16px", marginBottom: "12px" }}>
        <Medal sign={ladder.sign} tier={tier} size={92} />
        <div style={grow}>
          <Text size={19} bold wrap>
            {ladder.title}
          </Text>
          <Text size={13} color={tier ? colorOf(tier) : SUB}>
            {tier ? TIER_NAMES[tier] : "Chưa đạt"}
          </Text>
          <Text size={13} color="#d5dae3" wrap>
            {ladder.text}
          </Text>
        </div>
      </div>
      <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: `repeat(${ladder.rungs.length}, minmax(0, 1fr))`, gap: "6px" }}>
        {ladder.rungs.map((rung) => (
          <Focusable key={rung.tier} className="gh-row" focusClassName="gh-on" noFocusRing onActivate={() => undefined} style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: "4px", padding: "6px 0", textAlign: "center" }}>
            <Medal sign={ladder.sign} tier={rung.atMs === null ? undefined : rung.tier} size={44} />
            <Text size={12} bold color={rung.atMs === null ? SUB : colorOf(rung.tier)}>
              {number(rung.need)}
              {ladder.unit === "%" ? "%" : ""}
            </Text>
            <Text size={11} color={SUB}>
              {when(rung) || TIER_NAMES[rung.tier]}
            </Text>
          </Focusable>
        ))}
      </Focusable>
      {ladder.proof.length > 0 && (
        <div style={{ marginTop: "12px" }}>
          <Text size={13} bold>
            Bằng chứng
          </Text>
          {ladder.proof.slice(0, 8).map((one, n) => (
            <Text key={n} size={12} color="#c3c9d6">
              {one}
            </Text>
          ))}
          {ladder.proof.length > 8 && (
            <Text size={12} color={SUB}>
              và {ladder.proof.length - 8} mục nữa
            </Text>
          )}
        </div>
      )}
    </ModalRoot>
  );
}

function LadderRow({ ladder }: { ladder: Ladder }) {
  const tier = tierOf(ladder);
  return (
    <Press open={() => showModal(<Close ladder={ladder} />)} style={{ ...line, gap: "12px", minHeight: "66px", padding: "8px 11px" }}>
      <Medal sign={ladder.sign} tier={tier} size={48} />
      <div style={grow}>
        <div style={{ ...line, justifyContent: "space-between" }}>
          <Text size={14} bold>
            {ladder.title}
          </Text>
          <span style={{ flex: "none", fontSize: "12px", fontWeight: 600, color: tier ? colorOf(tier) : SUB }}>{tier ? TIER_NAMES[tier] : "Chưa đạt"}</span>
        </div>
        <Text size={12} color={SUB}>
          {words(ladder)}
        </Text>
        <div style={{ marginTop: "5px" }}>
          <Meter part={partOf(ladder)} color={tier ? colorOf(tier) : undefined} />
        </div>
      </div>
    </Press>
  );
}

export function Honours() {
  const [tab, setTab] = useState<"all" | "history">("all");
  const list = ladders(state.trophies);
  const reached = list
    .flatMap((ladder) => reachedOf(ladder).map((rung) => ({ ladder, rung })))
    .sort((a, b) => (b.rung.atMs ?? 0) - (a.rung.atMs ?? 0) || TIERS.indexOf(b.rung.tier) - TIERS.indexOf(a.rung.tier));
  const total = list.reduce((sum, ladder) => sum + ladder.rungs.length, 0);
  const best = [...reached].sort((a, b) => TIERS.indexOf(b.rung.tier) - TIERS.indexOf(a.rung.tier))[0];
  return (
    <>
      <div className="gh-card" style={{ ...line, gap: "14px", padding: "11px 12px", background: "var(--gh-card)", border: "1px solid var(--gh-line)" }}>
        <Medal sign={best?.ladder.sign ?? "crown"} tier={best?.rung.tier} size={58} />
        <div style={grow}>
          <Text size={16} bold>
            {reached.length}/{total} bậc
          </Text>
          <Text size={12} color={SUB} wrap>
            {best ? `Cao nhất: ${TIER_NAMES[best.rung.tier]}, ${best.ladder.title}` : "Đạt trọn bộ một game để có Dấu ấn đầu tiên"}
          </Text>
        </div>
      </div>
      <Tabs value={tab} change={setTab} options={[["all", "Thử thách"], ["history", "Đã đạt"]]} />
      {tab === "all" ? (
        <Focusable style={{ display: "flex", flexDirection: "column", gap: "7px" }}>
          {list.map((ladder) => (
            <LadderRow key={ladder.id} ladder={ladder} />
          ))}
        </Focusable>
      ) : reached.length ? (
        <List>
          {reached.map(({ ladder, rung }) => (
            <ListRow
              key={ladder.id + rung.tier}
              left={<Medal sign={ladder.sign} tier={rung.tier} size={34} />}
              title={ladder.title}
              text={`${TIER_NAMES[rung.tier]}, ${number(rung.need)}${ladder.unit === "%" ? "%" : ` ${ladder.unit}`}`}
              right={<span style={{ flex: "none", fontSize: "12px", color: SUB }}>{when(rung)}</span>}
              open={() => showModal(<Close ladder={ladder} />)}
            />
          ))}
        </List>
      ) : (
        <Empty>Chưa đạt bậc nào.</Empty>
      )}
      <Text size={11} color={SUB} wrap>
        Dấu ấn tính lại từ thành tựu có bằng chứng. Không cộng vào tổng thành tựu của game.
      </Text>
    </>
  );
}

/** One game's own, on its page. */
export function Trials({ list }: { list: Trial[] }) {
  if (!list.length) return null;
  return (
    <>
      <Head right={`${list.filter((one) => one.atMs !== null).length}/${list.length}`}>Thử thách của game</Head>
      <List>
        {list.map((one) => {
          const done = one.atMs !== null;
          return (
            <ListRow
              key={one.id}
              left={<Medal sign={one.sign} tier={done ? one.tier : undefined} size={40} />}
              title={one.title}
              text={
                <>
                  {one.text}
                  {!done && <Meter part={one.have / one.need} />}
                </>
              }
              right={
                <span style={{ flex: "none", fontSize: "12px", textAlign: "right", color: done ? colorOf(one.tier) : SUB }}>
                  {done ? (one.atMs ? dayOf(one.atMs) : TIER_NAMES[one.tier]) : `${one.have}/${one.need}`}
                </span>
              }
              open={() => undefined}
            />
          );
        })}
      </List>
    </>
  );
}

// ---- the news of one

const KEY = "gamehub-honours-1";
/** Compares with what was there the last time and names the steps that are
 * new. The first look tells of nothing: all of it is from before. */
export function newHonours(before: Record<string, number> | null, now: Ladder[]): { ladder: Ladder; rung: Rung }[] {
  if (!before) return [];
  return now.flatMap((ladder) => {
    const reached = reachedOf(ladder);
    const known = before[ladder.id] ?? 0;
    // the highest only: three steps at once are one piece of news
    return reached.length > known ? [{ ladder, rung: reached[reached.length - 1] }] : [];
  });
}
export function lookForHonours(tell: (ladder: Ladder, rung: Rung) => void): void {
  try {
    if (!state.trophies.length) return;
    const now = ladders(state.trophies);
    const kept = localStorage.getItem(KEY);
    const before = kept ? (JSON.parse(kept) as Record<string, number>) : null;
    const next = Object.fromEntries(now.map((ladder) => [ladder.id, Math.max(before?.[ladder.id] ?? 0, reachedOf(ladder).length)]));
    localStorage.setItem(KEY, JSON.stringify(next));
    newHonours(before, now).forEach(({ ladder, rung }) => tell(ladder, rung));
  } catch (error) {
    console.warn("[Game Hub] marks", error);
  }
}
