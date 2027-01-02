import {callable} from "./calls";
import {setLaunch} from "./launchState";
import { ConfirmModal, Menu, MenuItem, ModalRoot, Navigation, TextField, ToggleField, showContextMenu, showModal } from "@decky/ui";
import { useState } from "react";

import { change, games, loadSaves, playedMs, state, syncNow } from "./data";
import type { Whole } from "./data";
import { openDiagnosis } from "./diagnose";
import { playShortcut, playSteams } from "./install";
import { AMBER, Art, BLUE, Bar2, Button, Card, GREEN, Meter, SUB, Text, line } from "./kit";
import { isPinned } from "./library";
import { GameModal, MissingModal } from "./places";
import { long } from "./play";
import { COLORS, WORDS, connect, explain, say } from "./shared";
import { plain } from "./steamtime";
import { Styles } from "./theme";

/** What more than one page needs to say or do about a game. */

export type Page =
  | { name: "lab" | "health" | "remote" | "home" | "library" | "discover" | "downloads" | "sources" | "tools" | "saves" | "viet" | "files" | "timeline" | "trophies" | "stats" | "clean" | "notices" | "settings" | "reads" | "trophy-tools" | "marks" | "graphics" | "packages" | "record" }
  | { name: "game" | "game-trophies" | "game-timeline" | "game-download" | "game-files" | "graphics-game" | "conflict"; key: string };
export type Go = (page: Page) => void;
/** Which part of the settings opens next. */
export const opens: { settings?: string } = {};

/** What a game runs on, in a word or two. */
export const platformOf = (game: Whole): string => {
  if (game.steams) return "Steam";
  const place = `${game.save?.places?.join(" ") ?? ""} ${game.title}`;
  if (/info\.cemu|\/Cemu\//i.test(place)) return "Wii U · Cemu";
  if (/ryujinx|yuzu|citron|\/profile\/save-tx/i.test(place)) return "Nintendo Switch";
  if (/rpcs3/i.test(place)) return "PS3 · RPCS3";
  return game.shortcut || game.installed ? "" : "Chưa cài";
};

/** What is known of the game while it runs: newer than the last sync. */
export const playingNow = (game: Whole) => {
  const now = state.playing;
  if (!now) return undefined;
  const same = (!!now.shortcut && now.shortcut === game.shortcut) || plain(now.title) === game.key;
  return same ? now : undefined;
};

/** One line on how a game's save is, with its color. */
export function saveWords(game: Whole): { text: string; color: string } {
  const now = playingNow(game);
  if (now && !(game.save && game.save.localFiles > 0)) {
    if (now.step === "searching") return { text: "Đang nhận diện save, hãy lưu trong game", color: BLUE };
    if (now.step === "fresh") return { text: "Cần kiểm tra bản trên Drive sau khi thoát", color: BLUE };
    if (["found", "ready", "written"].includes(now.step)) {
      return { text: "Đã nhận diện, đồng bộ khi đóng game", color: GREEN };
    }
  }
  if (game.save) return { text: WORDS[game.save.status], color: COLORS[game.save.status] };
  if (game.missing?.suggested.length) return { text: "Đã tìm thấy vị trí, cần xác nhận", color: AMBER };
  return { text: "Chưa nhận diện được save", color: SUB };
}

export const openSave = (game: Whole) => {
  const now = playingNow(game);
  if (now && !(game.save && game.save.localFiles > 0) && now.step !== "missing") {
    const place = now.place ? ` Chỗ lưu: ${now.place.replace(/^.*\/drive_c\//, "")}` : "";
    say(game.title, `${saveWords(game).text}.${place}`);
    return;
  }
  if (game.save) showModal(<GameModal game={game.save} done={loadSaves} />);
  else if (game.missing) showModal(<MissingModal game={game.missing} done={loadSaves} />);
  else say(game.title, "Mở game và lưu một lần để Game Hub nhận diện save.");
};

export async function signIn() {
  const answer = await connect().catch((error) => ({ error: String(error), open: undefined }));
  if (answer.open) {
    Navigation.CloseSideMenus();
    Navigation.NavigateToExternalWeb(answer.open);
  } else {
    say("Google Drive", explain(answer.error ?? "Không mở được trang đăng nhập."));
  }
}

export async function press() {
  const error = await syncNow();
  if (error) say("Game Hub", explain(error));
}


export const isNow = (one: Whole) => !!playingNow(one);
/** Short enough for a third of the panel, in any letters. */
export const hoursOf = (one: Whole) => {
  const ms = playedMs(one);
  return ms >= 3600000 ? `${Math.floor(ms / 3600000)} giờ` : ms >= 60000 ? `${Math.floor(ms / 60000)} phút` : "Chưa chơi";
};
export const daysAgo = (ms: number) => {
  const days = Math.floor((Date.now() - ms) / 86400000);
  return days < 1 ? "Hôm nay" : days < 2 ? "Hôm qua" : days < 60 ? `${days} ngày` : `${Math.floor(days / 30)} tháng`;
};

const beforeGame=callable<[string,string],{error?:string;ready?:boolean;skip?:boolean}>("launch_check");
let checking=false;
export const start = async (game: Whole) => {
  if (isNow(game)) return Navigation.CloseSideMenus();
  if(checking)return say(game.title,"Đang kiểm tra save. Chờ hoàn tất trước khi mở game.");
  const launch=()=>{
    if(state.playing)return say(game.title,"Đóng game đang chạy trước.");
    if (game.shortcut) playShortcut(game.shortcut);
    else if (game.steams) playSteams(game.steams.appid);
  };
  if(!state.about && game.save){
    checking=true;
    try{await loadSaves()}finally{checking=false}
    if(!state.about)return say(game.title,"Chưa đọc được kết nối Drive. Thử lại hoặc mở mục Save.");
  }
  const save=games().find(g=>g.key===game.key)?.save??game.save;
  if(!save||!state.about?.connected||state.about.auto===false||save.status==="ignored"||save.message==="steam-cloud")return launch();
  checking=true;
  let cancelled=false;
  setLaunch({title:game.title,cancel:()=>{cancelled=true;setLaunch(undefined)}});
  try{
    const answer=await beforeGame(save.game,save.system).catch(()=>({error:"Không nhận được kết quả từ bộ đồng bộ.",ready:false,skip:false}));
    if(cancelled)return;
    if(answer?.ready||answer?.skip){void loadSaves();return launch();}
    await loadSaves();
    if(cancelled)return;
    const fresh=games().find(g=>g.key===game.key)??game;
    showModal(<ConfirmModal strTitle={game.title} strDescription={(answer?.error||"Chưa kiểm tra được save.")+" Mở game lúc này có thể tạo tiến độ riêng."} strOKButtonText="Xem save" strCancelButtonText="Hủy" onOK={()=>openSave(fresh)} strMiddleButtonText="Chơi bằng file trên máy" onMiddleButton={launch}/>);
  }finally{
    checking=false;setLaunch(undefined);
  }
};
export const starts = (game: Whole) => isNow(game) || !!game.shortcut || (!!game.steams && game.installed);

/** Games to try it with: those with frame generation first, then the last played. */
export const testable = (): Whole[] =>
  games()
    .filter((one) => starts(one) && !!(one.shortcut || one.steams))
    .sort((a, b) => Number(!!state.graphics[String(b.shortcut ?? b.steams?.appid)]) - Number(!!state.graphics[String(a.shortcut ?? a.steams?.appid)]))
    .slice(0, 8);

/** What can be done with a game, as Steam's own menu for one. */
export function gameMenu(game: Whole, go: Go): void {
  const pinned = isPinned(state.settings, game);
  showContextMenu(
    <Menu label={game.title}>
      {starts(game) && <MenuItem onSelected={() => start(game)}>{isNow(game) ? "Chơi tiếp" : "Chơi"}</MenuItem>}
      <MenuItem onSelected={() => go({ name: "game-trophies", key: game.key })}>Thành tựu</MenuItem>
      <MenuItem onSelected={() => pin(game)}>{pinned ? "Bỏ yêu thích" : "Yêu thích"}</MenuItem>
      <MenuItem onSelected={() => showModal(<SetsModal game={game} />)}>Bộ sưu tập</MenuItem>
      <MenuItem onSelected={() => openDiagnosis(game)}>Kiểm tra toàn diện</MenuItem>
      <MenuItem onSelected={() => change({ ...state.settings, hidden: toggled(state.settings.hidden, game.key, true) })}>Ẩn khỏi thư viện</MenuItem>
    </Menu>,
  );
}

export const pin = (game: Whole) =>
  change({ ...state.settings, pinned: toggled(state.settings.pinned, game.key, !isPinned(state.settings, game)) });

export const toggled = (list: string[] | undefined, one: string, on: boolean) =>
  on ? [...(list ?? []).filter((other) => other !== one), one] : (list ?? []).filter((other) => other !== one);

/** In which of the user's collections a game is. */
export function SetsModal({ game, closeModal }: { game: Whole; closeModal?: () => void }) {
  const [sets, setSets] = useState(state.settings.sets ?? {});
  const [name, setName] = useState("");
  const keep = (next: Record<string, string[]>) => {
    // an empty one is no collection
    const full = Object.fromEntries(Object.entries(next).filter(([, keys]) => keys.length));
    setSets(next);
    change({ ...state.settings, sets: full });
  };
  const add = () => {
    const title = name.trim().slice(0, 40);
    if (!title) return;
    keep({ ...sets, [title]: [...new Set([...(sets[title] ?? []), game.key])] });
    setName("");
  };
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className="gh" style={{ padding: 0 }}>
        <Text size={17} bold wrap>
          Bộ sưu tập của {game.title}
        </Text>
        {Object.entries(sets).map(([title, keys]) => (
          <ToggleField
            key={title}
            label={title}
            description={`${keys.length} game`}
            checked={keys.includes(game.key)}
            onChange={(on) => keep({ ...sets, [title]: toggled(keys, game.key, on) })}
          />
        ))}
        <TextField label="Bộ mới" value={name} onChange={(event) => setName(event.target.value)} />
        <Bar2>
          <Button main disabled={!name.trim()} open={add}>
            Tạo và thêm
          </Button>
          <Button open={() => closeModal?.()}>Xong</Button>
        </Bar2>
      </div>
    </ModalRoot>
  );
}

/** The user's own words on a game. */
export function NoteModal({ game, closeModal }: { game: Whole; closeModal?: () => void }) {
  const [text, setText] = useState(state.settings.notes?.[game.key] ?? "");
  const keep = () => {
    const { [game.key]: _, ...others } = state.settings.notes ?? {};
    change({ ...state.settings, notes: text.trim() ? { ...others, [game.key]: text.trim().slice(0, 500) } : others });
    closeModal?.();
  };
  return (
    <ConfirmModal strTitle={`Ghi chú: ${game.title}`} strOKButtonText="Lưu" strCancelButtonText="Hủy" onOK={keep} onCancel={closeModal} closeModal={closeModal}>
      <TextField value={text} focusOnMount bShowClearAction onChange={(event) => setText(event.target.value)} />
    </ConfirmModal>
  );
}

export function Numbers({ list }: { list: [string, string][] }) {
  return (
    <div style={{ display: "flex", gap: "8px" }}>
      {list.map(([value, label]) => (
        <Card key={label} style={{ flex: 1, minWidth: 0, padding: "9px 6px", textAlign: "center" }}>
          <Text size={13} bold wrap>
            {value}
          </Text>
          <Text size={10} color={SUB}>
            {label}
          </Text>
        </Card>
      ))}
    </div>
  );
}

export function Shares({ list }: { list: { name: string; playedMs: number }[] }) {
  const most = Math.max(1, ...list.map((one) => one.playedMs));
  return (
    <Card style={{ display: "flex", flexDirection: "column", gap: "9px" }}>
      {list.map((one) => (
        <div key={one.name}>
          <div style={{ ...line, justifyContent: "space-between", marginBottom: "3px" }}>
            <Text size={12}>{one.name}</Text>
            <span style={{ fontSize: "12px", color: SUB, flex: "none" }}>{long(one.playedMs)}</span>
          </div>
          <Meter part={one.playedMs / most} />
        </div>
      ))}
    </Card>
  );
}

export function Small({ title, steam }: { title: string; steam: number | null }) {
  return (
    <Art title={title} steam={steam} shape="small" style={{ width: "58px", height: "34px", borderRadius: "6px", fontSize: "12px" }} />
  );
}
