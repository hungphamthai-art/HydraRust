import { Focusable, ModalRoot, showModal } from "@decky/ui";
import { useEffect, useState } from "react";
import { LuCheck, LuPackage } from "react-icons/lu";

import { callable } from "./calls";
import { notify } from "./data";
import type { Whole } from "./data";
import { playShortcut, playSteams, protons } from "./install";
import type { Tool } from "./install";
import { Button, GREEN, Head, List, ListRow, SUB, Text } from "./kit";
import { editOptions } from "./launchOptions";
import { shortcutExe, withPlay } from "./live";
import { explain, say } from "./shared";
import { Styles } from "./theme";

/** Proton, and what a game needs from Windows: Visual C++, DirectX and the
 * like, from the game's own folder or from Microsoft. Steam runs them as it
 * runs the game, so they land in the game's own prefix and nowhere else. */

interface Runtime {
  name: string;
  path: string;
}
const look = callable<[program: string], { own?: Runtime[]; microsoft?: { id: string; name: string; included?: boolean }[]; error?: string }>("runtimes");
const prepare = callable<[app: number, program: string, wanted: string[], more: string[]], { runner?: string; list?: string; count?: number; error?: string }>("prepare_runtimes");
const ended = callable<[app: number], { ended: boolean; good: number; bad: string[] }>("runtimes_done");

const steam = () => (window as any).SteamClient;
const details = (app: number) => (window as any).appDetailsStore?.GetAppDetails?.(app);

const LEFT = "gamehub-runtimes";
type Left = Record<string, { runner: string; title: string }>;
const left = (): Left => {
  try {
    return JSON.parse(localStorage.getItem(LEFT) ?? "{}");
  } catch {
    return {};
  }
};
const keep = (list: Left) => localStorage.setItem(LEFT, JSON.stringify(list));

/** What runs now is the installation, not the game. */
export const installs = (app: number) => !!left()[app >>> 0];

/** The start options as they were: what the user wrote there stays. */
async function takeBack(app: number): Promise<void> {
  const own = left()[app];
  if (!own) return;
  const done = await editOptions(app, (now) => (now.includes(own.runner) ? withPlay(now, own.runner, false) : undefined));
  // Steam didn't say or keep it: tried again at the next start
  if (!done.ok) return;
  const { [app]: _, ...rest } = left();
  keep(rest);
  const said = await ended(app).catch(() => undefined);
  if (!said) return;
  if (!said.ended && !said.good) {
    notify("warn", own.title, "Chưa cài được runtime. Bộ cài đã đóng giữa chừng.", own.title, { sort: "tool", text: "Chưa cài được runtime" });
  } else if (said.bad.length) {
    notify("warn", own.title, `Đã cài ${said.good} runtime. Chưa cài được: ${said.bad.join(", ")}`, own.title, { sort: "tool", text: `Đã cài ${said.good}, lỗi ${said.bad.length}`, more: said.bad.join(", ") });
  } else {
    notify("done", own.title, `Đã cài ${said.good} runtime vào Proton prefix của game.`, own.title, { sort: "tool", text: `Đã cài ${said.good} runtime`, more: "Có thể khởi chạy game" });
  }
}

/** After a start of Steam nothing of an installation goes on any more. */
export function startRuntimes(): () => void {
  const watch = steam()?.GameSessions?.RegisterForAppLifetimeNotifications?.((note: { unAppID: number; bRunning: boolean }) => {
    if (!note.bRunning && left()[note.unAppID >>> 0]) setTimeout(() => void takeBack(note.unAppID >>> 0), 1500);
  });
  const timer = setTimeout(() => {
    const now = (window as any).SteamUIStore?.MainRunningApp?.appid;
    for (const app of Object.keys(left())) if (Number(app) !== now) void takeBack(Number(app));
  }, 20000);
  return () => {
    clearTimeout(timer);
    watch?.unregister?.();
  };
}

/** Where the game is: a shortcut says it, Steam's own is asked of Steam. */
async function programOf(game: Whole): Promise<string> {
  if (game.shortcut) return shortcutExe(game.shortcut);
  const folder: string = details(game.steams!.appid)?.strInstallFolder ?? "";
  return folder;
}

function Panel({ game, closeModal }: { game: Whole; closeModal?: () => void }) {
  const app = game.shortcut || game.steams?.appid || 0;
  const [tools, setTools] = useState<Tool[]>([]);
  const [tool, setTool] = useState<string>(details(app)?.strCompatToolName ?? "");
  const [own, setOwn] = useState<Runtime[]>();
  const [more, setMore] = useState<{ id: string; name: string; included?: boolean }[]>([]);
  const [chosen, choose] = useState<string[]>([]);
  const [program, setProgram] = useState("");
  const [working, setWorking] = useState(false);
  const [all, setAll] = useState(false);
  useEffect(() => {
    if (!app) return;
    protons(app).then(setTools);
    void (async () => {
      const path = await programOf(game);
      setProgram(path);
      const answer = await look(path).catch((error) => ({ error: String(error), own: [], microsoft: [] }));
      setOwn(answer.own ?? []);
      setMore(answer.microsoft ?? []);
      choose((answer.own ?? []).map((one) => one.path));
    })();
  }, []);
  const linux = !!program && !/\.(exe|bat)$/i.test(program) && !!game.shortcut;
  const busy = !!(window as any).SteamUIStore?.MainRunningApp;
  const turn = (one: string) => choose((now) => (now.includes(one) ? now.filter((other) => other !== one) : [...now, one]));
  const install = async () => {
    setWorking(true);
    const ids = more.map((one) => one.id);
    const answer = await prepare(app, program, chosen.filter((one) => !ids.includes(one)), chosen.filter((one) => ids.includes(one))).catch((error) => ({ error: String(error) }) as { error: string; runner?: string; list?: string });
    if (!answer.runner || !answer.list) {
      setWorking(false);
      return say(game.title, explain(answer.error ?? "offline"));
    }
    const word = `${answer.runner}" "${answer.list}`;
    keep({ ...left(), [app]: { runner: word, title: game.title } });
    const done = await editOptions(app, (before) => withPlay(before, word, true));
    if (!done.ok) {
      const { [app]: _, ...rest } = left();
      keep(rest);
      setWorking(false);
      return say(game.title, "Steam chưa cho sửa tùy chọn khởi chạy. Thử lại sau ít phút.");
    }
    closeModal?.();
    say(game.title, "Đang cài runtime. Steam sẽ báo game đang chạy cho tới khi cài xong.");
    setTimeout(() => (game.shortcut ? playShortcut(app) : playSteams(app)), 900);
  };
  const row = (key: string, name: string, text: string) => (
    <ListRow
      key={key}
      left={
        <span style={{ width: "20px", height: "20px", flex: "none", borderRadius: "6px", border: "2px solid", borderColor: chosen.includes(key) ? GREEN : "#ffffff55", background: chosen.includes(key) ? GREEN : "transparent", color: "#0b0f15", display: "flex", alignItems: "center", justifyContent: "center", boxSizing: "border-box" }}>
          {chosen.includes(key) && <LuCheck size={14} strokeWidth={4} />}
        </span>
      }
      title={name}
      text={text}
      right={<span />}
      open={() => turn(key)}
    />
  );
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className="gh" style={{ padding: 0 }}>
        <Text size={18} bold wrap>
          Proton và runtime
        </Text>
        <Text size={13} color={SUB} wrap>
          {game.title}
        </Text>
        {linux ? (
          <Text wrap>Bản Linux, không dùng Proton.</Text>
        ) : (
          <>
            <Head>Phiên bản Proton</Head>
            <List>
              {(all ? tools : tools.filter((one) => one.strToolName === tool).concat(tools.filter((one) => one.strToolName !== tool)).slice(0, 3)).map((one) => (
                <ListRow
                  key={one.strToolName}
                  title={one.strDisplayName || one.strToolName}
                  right={one.strToolName === tool ? <span style={{ color: GREEN, fontSize: "12px", flex: "none" }}>Đang dùng</span> : <span />}
                  open={() => {
                    steam().Apps.SpecifyCompatTool(app, one.strToolName);
                    setTool(one.strToolName);
                  }}
                />
              ))}
              {!tools.length && <ListRow title="Steam chưa trả lời danh sách Proton" />}
              {!all && tools.length > 3 && <ListRow title={`Xem tất cả ${tools.length} phiên bản`} open={() => setAll(true)} />}
            </List>
            <Head right={own?.length || undefined}>Kèm theo game</Head>
            {own?.length ? (
              <List>{own.map((one) => row(one.path, one.name, one.path.split("/").slice(-2).join("/")))}</List>
            ) : (
              <Text size={12} color={SUB} wrap>
                {own ? "Game không kèm bộ cài runtime nào." : "Đang tìm trong thư mục game"}
              </Text>
            )}
            <Head>Bộ cài Microsoft</Head>
            <List>{more.map((one) => row(one.id, one.name, one.included ? "Có trong gói Full · kiểm tra trước khi cài" : "Có thể cần tải nếu chưa lưu trên máy"))}</List>
            <Text size={12} color={SUB} wrap>
              {busy ? "Đóng game đang chạy trước khi cài." : "Runtime được cài vào Proton prefix riêng của game này. File game không thay đổi."}
            </Text>
          </>
        )}
        <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px" }}>
          {!linux && (
            <Button main disabled={working || busy || !chosen.length} icon={<LuPackage />} open={install}>
              {working ? "Đang chuẩn bị" : `Cài ${chosen.length} runtime`}
            </Button>
          )}
          <Button open={() => closeModal?.()}>Đóng</Button>
        </Focusable>
      </div>
    </ModalRoot>
  );
}

export const openRuntimes = (game: Whole) => showModal(<Panel game={game} />);
