import { Navigation } from "@decky/ui";

import type { Support, Whole } from "./data";
import { ACCENT, Head, LINE, List, Press, SUB, Text } from "./kit";

/** What can be tried so that a game's achievements are read. */
export interface Way {
  title: string;
  text: string;
  url?: string;
}

const PC: Way = {
  title: "Chơi trên PC khi Game Hub đang mở",
  text: "Trên PC app nhận được thành tựu của game này, rồi đưa sang đây.",
};
const OWN: Way = {
  title: "Nhờ Claude soạn từ save",
  text: "Bấm Quét toàn bộ ở mục Thành tựu, rồi nhắn Claude “quét xong”. Save nào đọc được thì thành tựu tự mở khóa từ đó.",
};
const OTHER: Way = {
  title: "Dùng bản game khác",
  text: "Bản có file steam_emu.ini hoặc thư mục steam_settings thường ghi thành tựu ra file. Mua trên Steam thì Steam ghi hết.",
};

export function waysOf(game: Whole, support?: Support): Way[] {
  if (game.steams) return [];
  const step = support?.step;
  const own = game.trophies?.ways ?? [];
  const reads = game.trophies?.trophies.some((one) => one.way === "save");
  if (step === "works" || step === "ready" || step === "live") return own;
  const out = [...own];
  if (step === "on-windows") out.unshift(PC);
  if (!reads) out.push(OWN);
  if (step === "none" || step === "on-windows") out.push(OTHER);
  return out;
}

export function Ways({ game, support }: { game: Whole; support?: Support }) {
  const list = waysOf(game, support);
  if (!list.length) return null;
  return (
    <>
      <Head>Cách để đọc được</Head>
      <List>
        {list.map((way) => (
          <Press
            key={way.title}
            className="gh-row"
            open={() => {
              if (!way.url) return;
              Navigation.CloseSideMenus();
              Navigation.NavigateToExternalWeb(way.url);
            }}
            style={{ padding: "10px 12px", borderBottom: `1px solid ${LINE}` }}
          >
            <Text size={13} bold wrap>
              {way.title}
            </Text>
            <Text size={12} color={SUB} wrap>
              {way.text}
            </Text>
            {way.url && (
              <Text size={12} color={ACCENT}>
                Bấm để mở trang mod
              </Text>
            )}
          </Press>
        ))}
      </List>
    </>
  );
}
