import { Focusable, Spinner } from "@decky/ui";
import { addEventListener, definePlugin, removeEventListener } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { FaArrowLeft, FaCloudUploadAlt } from "react-icons/fa";

import { games, notify, setNotices, setPopup, startData, state, useData, useWatch } from "./data";
import { Press, Text, grow, line, onPad, pad } from "./kit";
import { Clean } from "./clean";
import {
  GamePage,
  GameTrophiesPage,
  Home,
  Library,
  Notices,
  Reads,
  Saves,
  SettingsPage,
  Stats,
  TITLES,
  TimelinePage,
  Trophies,
  find,
} from "./pages";
import type { Page } from "./pages";
import { cupOf } from "./milestones";
import { patchGamePage } from "./play";
import { startScans } from "./scan";
import { toast } from "./popup";
import { describePlaying, describeTrace } from "./shared";
import { supportOf, supportWords } from "./support";
import type { Finding, Playing, Synced, Trace } from "./shared";
import { startSteamTime } from "./steamtime";
import { startSteamTrophies } from "./steamtrophies";
import { startInstalls } from "./install";
import { Folders } from "./folders";
import { Store } from "./store";
import { Behind } from "./theme";
import { useUpdate } from "./update";
import { Viet, startViet } from "./viet";

const HOME: Page = { name: "home" };
/** Where the user was: closing the menu to look at something doesn't lose it. */
let trail: Page[] = [HOME];

function Content() {
  const [, setCount] = useState(0);
  const updates = useUpdate();
  const top = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const unread = useRef(new Set<number>());
  useData();
  useWatch();
  const show = (next: Page[]) => {
    trail = next;
    setCount((count) => count + 1);
  };
  const go = (page: Page) => {
    if (page.name === "notices") {
      unread.current = new Set(state.notices.filter((one) => !one.read).map((one) => one.id));
      if (unread.current.size) setNotices(state.notices.map((one) => ({ ...one, read: true })));
    }
    show([...trail, page]);
  };
  // B goes up a folder first, where there is one
  const step = () => void (pad.back?.() || back());
  const back = () => show(trail.length > 1 ? trail.slice(0, -1) : [HOME]);
  const page = trail[trail.length - 1];
  const at = trail.length + JSON.stringify(page);
  useEffect(() => {
    top.current?.scrollIntoView({ block: "end" });
  }, [at]);

  const game = "key" in page ? find(page.key) : undefined;
  const body = () => {
    if (!state.ready) return <Spinner style={{ height: "3em" }} />;
    if ("key" in page) {
      if (!game) return <Text wrap>Không còn thấy game này.</Text>;
      if (page.name === "game") return <GamePage game={game} go={go} back={back} />;
      if (page.name === "game-trophies") return <GameTrophiesPage game={game} />;
      return <TimelinePage of={game.title} />;
    }
    switch (page.name) {
      case "library":
        return <Library go={go} />;
      case "saves":
        return <Saves go={go} />;
      case "viet":
        return <Viet />;
      case "files":
        return <Folders />;
      case "store":
        return <Store />;
      case "timeline":
        return <TimelinePage />;
      case "trophies":
        return <Trophies go={go} />;
      case "reads":
        return <Reads go={go} />;
      case "stats":
        return <Stats go={go} />;
      case "clean":
        return <Clean />;
      case "notices":
        return <Notices go={go} unread={unread.current} />;
      case "settings":
        return <SettingsPage updates={updates} />;
      default:
        return <Home go={go} updates={updates} />;
    }
  };
  const inside = page.name !== "home";
  return (
    <div style={{ position: "relative" }}>
      <Behind game={game} />
      <div ref={top} />
      <Focusable
        key={at}
        ref={content}
        className="gh"
        onButtonDown={(event) => onPad(event, content)}
        {...(inside ? { onCancelButton: step } : {})}
      >
        {inside && (
          <Press first open={back} className="gh-press" style={{ ...line, padding: "8px 12px", background: "transparent" }}>
            <FaArrowLeft style={{ flex: "none" }} />
            <div style={grow}>
              <Text size={15} bold>
                {page.name === "game" ? (game?.title ?? "Game") : TITLES[page.name as keyof typeof TITLES]}
              </Text>
            </div>
          </Press>
        )}
        {body()}
      </Focusable>
    </div>
  );
}

export default definePlugin(() => {
  // the panel is closed most of the time: these are said from here
  let told = "";
  const foundTold = new Set<string>();
  const only = (titles: string[]) => (titles.length === 1 ? titles[0] : undefined);
  const steamOf = (title?: string) => (title ? games().find((game) => game.title === title)?.steam : undefined);
  const said = (title: string, steam: number) => {
    const game = games().find((one) => one.title === title);
    return (game ? supportOf(game, state.support) : supportWords(state.support[steam]))?.short;
  };
  setPopup((popup) => toast({ ...popup, steam: popup.steam ?? steamOf(popup.game) }));
  /** A sync's news: one game by its name and cover, several by their number. */
  const moved = (titles: string[], long: string, short: string) => {
    const game = only(titles);
    notify("save", long, titles.join(", "), game, {
      title: game ?? `${titles.length} game`,
      text: short,
      more: game ? undefined : titles.join(", "),
    });
  };
  const synced = addEventListener<[Synced]>("synced", ({ uploaded = [], restored = [], conflicts = [], found = [] }) => {
    // nothing to do about it: the list of messages has it
    if (restored.length) notify("save", "Đã lấy save mới", restored.join(", "), only(restored), false);
    if (uploaded.length) moved(uploaded, "Đã tải save lên Drive", "Save đã lên Drive");
    const now = conflicts.join(", ");
    if (now && now !== told) {
      notify("warn", "Save xung đột, cần bạn chọn", now, only(conflicts), {
        title: only(conflicts) ?? `${conflicts.length} game`,
        text: "Hai máy có save khác nhau",
        more: "Mở Game Hub để chọn",
      });
    }
    told = now;
    const fresh = found.filter((title) => !foundTold.has(title));
    if (fresh.length) {
      notify(
        "warn",
        "Thấy chỗ có vẻ là save",
        `${fresh.join(", ")}. Mở Game Hub, mục Save game, để xác nhận.`,
        only(fresh),
        false,
      );
    }
    fresh.forEach((title) => foundTold.add(title));
  });
  const finding = addEventListener<[Finding]>("finding", ({ step, title }) => {
    const text = {
      waiting: "Mở game và lưu một lần",
      found: "Đã thấy save, đóng game được rồi",
      nothing: "Chưa thấy save, mở Game Hub để chọn",
    }[step as "waiting" | "found" | "nothing"];
    if (text) notify(step === "nothing" ? "warn" : "done", title, text, title);
  });
  const playing = addEventListener<[Playing]>("game", (game) => {
    const text = describePlaying(game);
    if (!text) return;
    const kind = game.step === "needs-you" || game.step === "missing" ? "warn" : "save";
    const words: Partial<Record<Playing["step"], string>> = {
      ready: game.synced ? "Save an toàn trên Drive" : "Đã có save trên máy",
      fresh: "Đóng game rồi mở lại để lấy save cũ",
      "needs-you": "Save cần bạn chọn trong Game Hub",
      missing: "Chưa thấy save, mở Game Hub để chọn",
    };
    const short = words[game.step];
    const steam = game.steam ?? steamOf(game.title);
    notify(
      kind,
      game.title,
      text,
      game.title,
      // the rest is nothing to know while playing
      short !== undefined && (kind === "warn" || state.settings.tellOpen !== false) && {
        text: short,
        steam,
        more: game.step === "ready" && steam ? said(game.title, steam) : undefined,
      },
    );
  });
  const traced = addEventListener<[Trace]>("trace", (one) => {
    notify(
      one.what === "unsure" ? "warn" : "save",
      one.title,
      describeTrace(one),
      one.title,
      one.what === "unsure" && { text: "Thấy file giống save, cần bạn xem" },
    );
  });
  type Reached = {
    game: string;
    steam: number;
    earlier: boolean;
    trophies: { name: string; title: string; icon: string; percent?: number; rarity?: string }[];
  };
  const reached = addEventListener<[Reached]>("reached", ({ game, steam, earlier, trophies }) => {
    if (earlier) {
      notify("trophy", game, `Tìm thấy ${trophies.length} thành tựu bạn đã đạt từ trước.`, game, false);
    } else if (trophies.length > 2) {
      const names = trophies.map((one) => one.title).join(", ");
      notify("trophy", `Mở khóa ${trophies.length} thành tựu`, names, game, { text: game, more: names, steam });
    } else {
      for (const one of trophies) {
        const cup = cupOf(one as any);
        const rare = cup === "gold" || cup === "platinum";
        notify("trophy", `Mở khóa: ${one.title}`, game, game, {
          rare,
          title: one.title,
          text: one.name.startsWith("hub-")
            ? "Cột mốc Game Hub"
            : one.percent === undefined
              ? one.name.startsWith("gh-")
                ? "Thành tựu Game Hub"
                : "Mở khóa thành tựu"
              : `Mở khóa, ${one.percent.toFixed(1)}% người chơi có`,
          more: game,
          icon: one.icon,
          steam,
        });
      }
    }
  });
  const stopData = startData();
  const stopViet = startViet();
  const stopInstalls = startInstalls();
  const stopSteamTime = startSteamTime();
  const stopSteamTrophies = startSteamTrophies();
  const stopScans = startScans();
  const unpatch = patchGamePage();
  return {
    name: "Game Hub",
    // the page has its own head
    titleView: <div />,
    content: <Content />,
    icon: <FaCloudUploadAlt />,
    onDismount: () => {
      removeEventListener("synced", synced);
      removeEventListener("finding", finding);
      removeEventListener("game", playing);
      removeEventListener("reached", reached);
      removeEventListener("trace", traced);
      stopData();
      stopViet();
      stopInstalls();
      stopSteamTime();
      stopSteamTrophies();
      stopScans();
      unpatch();
    },
  };
});
