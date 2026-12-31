import { useState } from "react";

import { loadSupport } from "./data";
import type { Support, Whole } from "./data";
import { ask } from "./install";
import { AMBER, Button, Card, GREEN, SUB, Text } from "./kit";
import { explain, say } from "./shared";
import { plain } from "./steamtime";

/** Whether a game's achievements reach Game Hub, in words. */
interface Words {
  /** A few words: in lists and popups. */
  short: string;
  long: string;
  color: string;
}
export function supportWords(one?: Support): Words | undefined {
  switch (one?.step) {
    case "works":
      return { short: "Thành tựu: tự nhận", long: "Có hỗ trợ. Đạt thành tựu nào là app báo ngay.", color: GREEN };
    case "ready":
      return {
        short: "Thành tựu: tự nhận",
        long: "Có hỗ trợ. Bản này có ghi thành tựu, bạn chưa đạt cái nào từ lúc cài.",
        color: GREEN,
      };
    case "live":
      return { short: "Thành tựu: tự nhận", long: "Có hỗ trợ khi Game Hub đang mở.", color: GREEN };
    case "on-windows":
      return {
        short: "Thành tựu: chỉ nhận trên PC",
        long: "Bản này không ghi thành tựu ra file. Trên PC thì Game Hub vẫn nhận được.",
        color: AMBER,
      };
    case "off":
      return {
        short: "Thành tựu: chưa bật ghi",
        long: "Bản này ghi được thành tựu nhưng đang thiếu danh sách. Bấm Bật để app thêm vào.",
        color: AMBER,
      };
    case "none":
      return {
        short: "Thành tựu: bản này không ghi",
        long: "Bản này không ghi thành tựu ra file. Xem cách thử ở cuối trang.",
        color: AMBER,
      };
    case "without":
      return { short: "Game không có thành tựu", long: "Trên Steam, game này không có thành tựu.", color: SUB };
    default:
      return undefined;
  }
}

const SAVE: Words = {
  short: "Thành tựu: đọc từ save",
  long: "Có hỗ trợ. App đọc save của game, đủ điều kiện là mở khóa.",
  color: GREEN,
};

/** Steam's own are Steam's to count. */
export function supportOf(game: Whole, all: Record<number, Support>): Words | undefined {
  if (game.steams) return { short: "Steam tự ghi", long: "Game mua trên Steam. Steam mở khóa, app lấy về đây.", color: GREEN };
  const source = game.trophies?.source;
  if (source && source !== "Steam") {
    return { short: "Thành tựu: tự nhận", long: `${source} ghi, app lấy về đây.`, color: GREEN };
  }
  const steam = game.steam ?? game.trophies?.steam;
  const step = steam ? all[steam]?.step : undefined;
  const works = step === "works" || step === "ready" || step === "live";
  if (!works && game.trophies?.trophies.some((one) => one.way === "save")) return SAVE;
  if (!steam) {
    return { short: "Chưa biết là game nào", long: "App chưa biết đây là game nào trên Steam. Chọn đúng game ở cuối trang.", color: AMBER };
  }
  return supportWords(all[steam]);
}

/** `yes`: read; `no`: not yet; `none`: it has none; nothing: not looked at. */
export function reads(game: Whole, all: Record<number, Support>): "yes" | "no" | "none" | undefined {
  const color = supportOf(game, all)?.color;
  return color === GREEN ? "yes" : color === AMBER ? "no" : color ? "none" : undefined;
}

/** On top of a game's achievements: whether playing it will bring any. */
export function SupportCard({ game, all }: { game: Whole; all: Record<number, Support> }) {
  const [working, setWorking] = useState(false);
  const words = supportOf(game, all);
  const steam = game.steam ?? game.trophies?.steam;
  const step = steam ? all[steam]?.step : undefined;
  if (!words) return null;
  const turnOn = async () => {
    setWorking(true);
    try {
      const answer = await ask("record", {});
      if (answer?.error) throw new Error(answer.error);
      const one = (answer?.games ?? []).find((other: { title: string }) => plain(other.title) === plain(game.title));
      await loadSupport();
      say(game.title, one?.step === "on" || one?.step === "was" ? "Đã bật ghi thành tựu" : "Chưa bật được, thử lại sau");
    } catch (error) {
      say(game.title, explain(error instanceof Error ? error.message : String(error)));
    }
    setWorking(false);
  };
  return (
    <Card style={{ borderColor: words.color }}>
      <Text size={14} bold color={words.color}>
        {words.short}
      </Text>
      <Text size={12} color={SUB} wrap>
        {words.long}
      </Text>
      {step === "off" && !game.steams && (
        <>
          <div style={{ height: "8px" }} />
          <Button main disabled={working} open={turnOn}>
            {working ? "Đang bật" : "Bật ghi thành tựu"}
          </Button>
        </>
      )}
    </Card>
  );
}
