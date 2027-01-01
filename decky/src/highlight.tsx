import { useEffect, useState } from "react";
import { LuShuffle } from "react-icons/lu";

import { Picture, openTrophy } from "./achieve";
import { CUPS, NAMES, cupOf } from "./cups";
import { state } from "./data";
import { Head, Press, SUB, Text, grow, line } from "./kit";
import { pickOne, remember, shownBefore } from "./spotlight";
import type { Pick } from "./spotlight";

const share = (percent?: number) => (typeof percent === "number" ? `${percent.toLocaleString("vi-VN", { maximumFractionDigits: 1 })}% người chơi` : "");

export function Spotlight() {
  const all: Pick[] = state.trophies.flatMap((game) => game.trophies.filter((one) => one.unlock && !one.own && !one.hub).map((trophy) => ({ game, trophy })));
  const [chosen, choose] = useState<Pick>();
  const other = () => {
    const one = pickOne(all, shownBefore());
    if (one) remember(one);
    choose(one);
  };
  useEffect(() => {
    if (!chosen && all.length) other();
  }, [all.length]);
  if (!chosen) return null;
  const { game, trophy } = chosen;
  const cup = cupOf(trophy);
  const color = cup ? CUPS[cup] : "#c3c9d6";
  return (
    <>
      <Head>Thành tựu nổi bật</Head>
      <div className="gh-card" style={{ background: "var(--gh-light)" }}>
        <Press className="gh-row" open={() => openTrophy(trophy, game)} style={{ ...line, gap: "13px", alignItems: "flex-start", padding: "13px 14px" }}>
          <Picture trophy={trophy} game={game} size={50} />
          <div style={grow}>
            <Text size={15.5} bold wrap>
              {trophy.title}
            </Text>
            <Text size={12.5} color={SUB}>
              {game.title}
            </Text>
            <div style={{ fontSize: "13.5px", lineHeight: "18px", margin: "3px 0", display: "-webkit-box", WebkitLineClamp: 3, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{trophy.description}</div>
            <Text size={12.5} color={color}>
              {[cup && NAMES[cup], share(trophy.percent)].filter(Boolean).join(" · ")}
            </Text>
          </div>
        </Press>
        {all.length > 1 && (
          <Press className="gh-row" open={other} style={{ ...line, justifyContent: "center", minHeight: "42px", fontSize: "13.5px", fontWeight: 500 }}>
            <LuShuffle size={17} /> Khám phá thành tựu khác
          </Press>
        )}
      </div>
    </>
  );
}
