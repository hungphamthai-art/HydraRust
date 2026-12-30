import { Focusable } from "@decky/ui";
import { callable } from "@decky/api";
import { useState } from "react";
import { FaCheck, FaLock } from "react-icons/fa";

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
}
export interface GameTrophies {
  key: string;
  title: string;
  steam: number | null;
  unlocked: number;
  points: number;
  /** The whole list is known, not only what was reached. */
  complete: boolean;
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

const when = (trophy: Trophy) => {
  if (!trophy.unlock) return "";
  const date = trophy.unlock.atMs ? new Date(trophy.unlock.atMs).toLocaleDateString("vi-VN") : "không rõ ngày";
  const how = trophy.unlock.how === "manual" ? "bạn tự đánh dấu" : `đọc từ ${trophy.unlock.proof || "file của game"}`;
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
      {tag && (
        <div style={{ flex: "none", textAlign: "right", fontSize: "10px", lineHeight: "14px", color: tag.color }}>
          <div style={{ fontWeight: 700 }}>{tag.name}</div>
          {trophy.percent?.toFixed(1)}%
        </div>
      )}
    </Focusable>
  );
}
