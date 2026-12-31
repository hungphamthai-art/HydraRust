import { callable } from "@decky/api";
import { useState } from "react";
import { LuCheck, LuInfo, LuX } from "react-icons/lu";

import { state } from "./data";
import type { Whole } from "./data";
import { AMBER, Button, Card, GREEN, SUB, Text, grow, line } from "./kit";
import { explain } from "./shared";

/** Why a game's achievements show or don't, one thing after another. */
interface Check {
  sign: "good" | "bad" | "plain";
  title: string;
  text: string;
}
const ask = callable<[title: string, steam: number], { checks?: Check[]; error?: string }>("why_trophies");

/** What the user turned off here. */
function popups(game: Whole): Check {
  const { tellTrophy, onlyRare, quiet, muted } = state.settings;
  const off = tellTrophy === false || muted?.includes(game.key) || quiet;
  return {
    sign: off ? "bad" : "good",
    title: "Popup",
    text:
      tellTrophy === false
        ? "Đang tắt popup thành tựu trong Cài đặt."
        : muted?.includes(game.key)
          ? "Đang tắt thông báo của riêng game này."
          : quiet
            ? "Đang bật Im lặng khi đang chơi trong Cài đặt."
            : onlyRare
              ? "Đang bật, nhưng chỉ hiện thành tựu hiếm."
              : "Đang bật.",
  };
}

const SIGNS = { good: [GREEN, LuCheck], bad: [AMBER, LuX], plain: [SUB, LuInfo] } as const;

export function Why({ game }: { game: Whole }) {
  const [working, setWorking] = useState(false);
  const [checks, setChecks] = useState<Check[]>();
  const [problem, setProblem] = useState("");
  const look = async () => {
    if (checks) return setChecks(undefined);
    setWorking(true);
    const answer = await ask(game.trophies?.title ?? game.title, game.steam ?? 0).catch((error) => ({
      error: String(error),
      checks: undefined,
    }));
    setWorking(false);
    setProblem(answer.error ? explain(answer.error) : "");
    if (answer.checks) setChecks([...answer.checks, popups(game)]);
  };
  return (
    <>
      <Button disabled={working} open={look}>
        {working ? "Đang kiểm tra" : checks ? "Ẩn chi tiết" : "Vì sao hiện hoặc không hiện?"}
      </Button>
      {problem && (
        <Text size={12} color={AMBER} wrap>
          {problem}
        </Text>
      )}
      {checks && (
        <Card style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
          {checks.map((check, at) => {
            const [color, Icon] = SIGNS[check.sign];
            return (
              <div key={at} style={{ ...line, gap: "9px", alignItems: "flex-start" }}>
                <Icon color={color} size={16} style={{ flex: "none", marginTop: "2px" }} />
                <div style={grow}>
                  <Text size={13} bold>
                    {check.title}
                  </Text>
                  <div style={{ fontSize: "12px", lineHeight: "17px", color: SUB, overflowWrap: "anywhere" }}>{check.text}</div>
                </div>
              </div>
            );
          })}
        </Card>
      )}
    </>
  );
}
