import { Focusable, Spinner } from "@decky/ui";
import { addEventListener, definePlugin, removeEventListener } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { FaArrowLeft, FaCloudUploadAlt } from "react-icons/fa";

import { notify, setNotices, startData, state, useData, useWatch } from "./data";
import { Press, Text, grow, line, onPad, pad } from "./kit";
import { Clean } from "./clean";
import {
  GamePage,
  GameTrophiesPage,
  Home,
  Library,
  Notices,
  Saves,
  SettingsPage,
  Stats,
  TITLES,
  TimelinePage,
  Trophies,
  find,
} from "./pages";
import type { Page } from "./pages";
import { patchGamePage } from "./play";
import { describePlaying, describeTrace } from "./shared";
import type { Finding, Playing, Synced, Trace } from "./shared";
import { startSteamTime } from "./steamtime";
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
  const synced = addEventListener<[Synced]>(
    "synced",
    ({ uploaded = [], restored = [], conflicts = [], found = [] }) => {
      if (restored.length) notify("save", "Đã lấy save mới", restored.join(", "), only(restored));
      if (uploaded.length) notify("save", "Đã tải save lên Drive", uploaded.join(", "), only(uploaded));
      const now = conflicts.join(", ");
      if (now && now !== told) notify("warn", "Save xung đột, cần bạn chọn", now);
      told = now;
      const fresh = found.filter((title) => !foundTold.has(title));
      if (fresh.length) {
        notify("warn", "Thấy chỗ có vẻ là save", `${fresh.join(", ")}. Mở Game Hub, mục Save game, để xác nhận.`);
      }
      fresh.forEach((title) => foundTold.add(title));
    },
  );
  const finding = addEventListener<[Finding]>("finding", ({ step, title }) => {
    if (step === "waiting") notify("done", title, "Sẵn sàng. Mở game và lưu một lần.");
    if (step === "found") notify("done", title, "Đã tìm thấy save. Bạn có thể đóng game.");
    if (step === "nothing") notify("warn", title, "Chưa thấy save. Mở Game Hub để tự chọn.");
  });
  const playing = addEventListener<[Playing]>("game", (game) => {
    const text = describePlaying(game);
    const kind = game.step === "needs-you" || game.step === "missing" ? "warn" : "save";
    if (text) notify(kind, game.title, text, game.title);
  });
  const traced = addEventListener<[Trace]>("trace", (one) => {
    notify(one.what === "unsure" ? "warn" : "save", one.title, describeTrace(one), one.title);
  });
  const reached = addEventListener<[{ game: string; earlier: boolean; trophies: { title: string }[] }]>(
    "reached",
    ({ game, earlier, trophies }) => {
      if (earlier) notify("trophy", game, `Tìm thấy ${trophies.length} thành tựu bạn đã đạt từ trước.`, game);
      else trophies.slice(0, 3).forEach((one) => notify("trophy", `Mở khóa: ${one.title}`, game, game));
    },
  );
  const stopData = startData();
  const stopViet = startViet();
  const stopInstalls = startInstalls();
  const stopSteamTime = startSteamTime();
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
      unpatch();
    },
  };
});
