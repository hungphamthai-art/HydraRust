import { Focusable } from "@decky/ui";
import { callable } from "@decky/api";
import { useState } from "react";
import { FaCheck, FaLock } from "react-icons/fa";

import { Meter } from "./kit";
import { cupOf } from "./milestones";
import { AMBER, GREEN, GREY, minor, oneLine, row } from "./shared";

export interface Trophy {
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
  /** Game Hub's own, not of the game's list. */
  hub?: boolean;
  /** `platinum`, `gold`, `silver`, `bronze`: as its maker said. */
  rarity?: string;
  have?: number;
  need?: number;
  /** Who unlocks it: the list's keeper, a save, the hours, or the user. */
  /** How sure it is, once it is unlocked. */
  trust?: "verified" | "detected" | "reconstructed" | "manual";
  way?: "keeper" | "save" | "hours" | "hand";
}
export interface GameTrophies {
  key: string;
  title: string;
  steam: number | null;
  /** Of the game's own list, or of Game Hub's where it has none. */
  unlocked: number;
  total: number;
  points: number;
  /** The whole list is known, not only what was reached. */
  complete: boolean;
  /** `Steam`, `RPCS3`, …; empty: files of the game. */
  source?: string;
  ways?: { title: string; text: string; url?: string }[];
  trophies: Trophy[];
}

export const scanTrophies = callable<[], { news?: { trophies: unknown[] }[]; error?: string }>("scan_trophies");
export const learnTrophies = callable<[title: string, steam: number], { count?: number; error?: string }>(
  "learn_trophies",
);
export const markTrophy = callable<
  [title: string, steam: number, name: string, done: boolean],
  { error?: string }
>("mark_trophy");

const short = (n: number) => (Math.floor(n * 10) / 10).toLocaleString("vi-VN");
const when = (trophy: Trophy) => {
  if (!trophy.unlock) return "";
  const date = trophy.unlock.atMs ? new Date(trophy.unlock.atMs).toLocaleDateString("vi-VN") : "không rõ ngày";
  const from = trophy.unlock.proof || "file của game";
  const how =
    trophy.unlock.how === "manual"
      ? "bạn tự đánh dấu"
      : trophy.trust === "reconstructed"
        ? `khôi phục từ ${from}`
        : `đọc từ ${from}`;
  return `${date}, ${how}, ${trophy.device}`;
};

export function TrophyLine({
  trophy,
  press,
  tag,
}: {
  trophy: Trophy;
  press?: () => void;
  /** How rare it is. */
  tag?: { name: string; color: string };
}) {
  const [focused, setFocused] = useState(false);
  const secret = trophy.hidden && !trophy.unlock;
  const color = trophy.unlock ? (cupOf(trophy) === "gold" || cupOf(trophy) === "platinum" ? AMBER : GREEN) : GREY;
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
        {!trophy.unlock && !secret && (trophy.need ?? 0) > 1 && (
          <div style={{ ...row, gap: "7px", marginTop: "4px" }}>
            <div style={{ flex: 1 }}>
              <Meter part={(trophy.have ?? 0) / (trophy.need ?? 1)} />
            </div>
            <span style={{ fontSize: "10px", color: GREY, flex: "none" }}>
              {short(trophy.have ?? 0)}/{short(trophy.need ?? 1)}
            </span>
          </div>
        )}
        {!trophy.unlock && trophy.way === "hand" && (
          <div style={{ ...minor, fontSize: "10px" }}>Chưa đọc được từ game, bạn tự đánh dấu</div>
        )}
      </div>
      {tag && (
        <div style={{ flex: "none", textAlign: "right", fontSize: "10px", lineHeight: "14px", color: tag.color }}>
          <div style={{ fontWeight: 700 }}>{tag.name}</div>
          {typeof trophy.percent === "number" ? `${trophy.percent.toFixed(1)}%` : null}
        </div>
      )}
    </Focusable>
  );
}
