import { ConfirmModal, DropdownItem, Focusable, Navigation, SliderField, ToggleField, showModal } from "@decky/ui";
import { FileSelectionType, callable, openFilePicker } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";
import { FaCheck, FaExclamation, FaGoogleDrive } from "react-icons/fa";
import {
  LuBarChart3,
  LuBell,
  LuBrush,
  LuCloud,
  LuDownload,
  LuFolder,
  LuGamepad2,
  LuHistory,
  LuLanguages,
  LuRefreshCw,
  LuSave,
  LuSettings,
  LuTrash2,
  LuTrophy,
} from "react-icons/lu";

import { COLORS as LOOKS, lookOf } from "./theme";
import { removeGame } from "./remove";
import { ScanCard } from "./scan";
import { SOUNDS, play as playSound } from "./sounds";
import type { Sound } from "./sounds";
import { toast } from "./popup";
import { Ways } from "./ways";
import { plain } from "./steamtime";
import {
  change,
  notify,
  entriesOf,
  games,
  level,
  loadPlay,
  loadSaves,
  loadSupport,
  loadTrophies,
  playedMs,
  setNotices,
  state,
  syncNow,
  waiting,
} from "./data";
import type { Notice, Whole } from "./data";
import {
  AMBER,
  Art,
  BLUE,
  Badge,
  Button,
  Card,
  Dot,
  Empty,
  GREEN,
  Head,
  ACCENT,
  CARD,
  LINE,
  List,
  ListRow,
  Meter,
  Press,
  RED,
  SUB,
  Sign,
  Tabs,
  Text,
  VIOLET,
  grow,
  line,
} from "./kit";
import { GameViet, offers } from "./viet";
import { HoursCheck } from "./hours";
import { PickGame } from "./pick";
import { FindCard, GameModal, MissingModal, UnknownModal } from "./places";
import { Days, EntryRow, FILTERS, day, long } from "./play";
import type { Entry } from "./play";
import {
  COLORS,
  LiveHero,
  NEEDS_USER,
  ORDER,
  WORDS,
  ago,
  confirm,
  connect,
  describePlaying,
  explain,
  say,
  setAuto,
  size,
} from "./shared";
import { steamTrophies } from "./steamtrophies";
import { CUPS, Cups, Milestones, cupOf } from "./milestones";
import { SupportLine, reads, supportOf, supportWords } from "./support";
import { TrophyLine, learnTrophies, markTrophy } from "./trophies";
import type { GameTrophies, Trophy } from "./trophies";
import type { Updating } from "./update";

export type Page =
  | { name: "home" | "library" | "saves" | "viet" | "store" | "files" | "timeline" | "trophies" | "stats" | "clean" | "notices" | "settings" | "reads" }
  | { name: "game" | "game-trophies" | "game-timeline"; key: string };
export type Go = (page: Page) => void;

const find = (key: string): Whole | undefined => games().find((game) => game.key === key);

/** What is known of the game while it runs: newer than the last sync. */
const playingNow = (game: Whole) => {
  const now = state.playing;
  if (!now) return undefined;
  const same = (!!now.shortcut && now.shortcut === game.shortcut) || plain(now.title) === game.key;
  return same ? now : undefined;
};

/** One line on how a game's save is, with its color. */
function saveWords(game: Whole): { text: string; color: string } {
  const now = playingNow(game);
  if (now && !(game.save && game.save.localFiles > 0)) {
    if (now.step === "searching") return { text: "Đang tìm, bạn hãy lưu trong game", color: BLUE };
    if (now.step === "fresh") return { text: "Save cũ được chép vào khi đóng game", color: BLUE };
    if (["found", "ready", "written"].includes(now.step)) {
      return { text: "Đã thấy save, lên Drive khi đóng game", color: GREEN };
    }
  }
  if (game.save) return { text: WORDS[game.save.status], color: COLORS[game.save.status] };
  if (game.missing?.suggested.length) return { text: "Đã thấy chỗ save, bấm để xác nhận", color: AMBER };
  return { text: "Chưa thấy save", color: SUB };
}

const openSave = (game: Whole) => {
  const now = playingNow(game);
  if (now && !(game.save && game.save.localFiles > 0) && now.step !== "missing") {
    const place = now.place ? ` Chỗ lưu: ${now.place.replace(/^.*\/drive_c\//, "")}` : "";
    say(game.title, `${saveWords(game).text}.${place}`);
    return;
  }
  if (game.save) showModal(<GameModal game={game.save} done={loadSaves} />);
  else if (game.missing) showModal(<MissingModal game={game.missing} done={loadSaves} />);
  else say(game.title, "Mở game một lần, app sẽ tự tìm save.");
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

async function press() {
  const error = await syncNow();
  if (error) say("Game Hub", explain(error));
}

// ---- home

/** Name and picture of who is signed in to Steam, when Steam tells. */
function steamUser(): { name: string; picture: string } {
  const all = window as any;
  try {
    const own = all.friendStore?.m_self ?? all.g_FriendsUIApp?.m_FriendStore?.m_self;
    const persona = own?.persona ?? own?.m_persona;
    const user = all.App?.m_CurrentUser;
    return {
      name: persona?.m_strPlayerName || user?.strPersonaName || user?.strAccountName || "Bạn",
      picture: persona?.avatar_url_medium || persona?.avatar_url || "",
    };
  } catch {
    return { name: "Bạn", picture: "" };
  }
}

function IconButton({ open, badge, children }: { open: () => void; badge?: number; children: ReactNode }) {
  return (
    <div style={{ position: "relative", flex: "none" }}>
      <Press
        open={open}
        style={{
          width: "36px",
          height: "36px",
          borderRadius: "50%",
          boxSizing: "border-box",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          fontSize: "15px",
          color: "#d5dae3",
        }}
      >
        {children}
      </Press>
      {!!badge && (
        <div style={{ position: "absolute", top: "-5px", right: "-5px", pointerEvents: "none" }}>
          <Badge color={RED}>{badge > 9 ? "9+" : badge}</Badge>
        </div>
      )}
    </div>
  );
}

function Tile(props: { icon: ReactNode; label: string; badge?: number; open: () => void }) {
  return (
    <div style={{ position: "relative", flex: 1, minWidth: 0 }}>
      <Press open={props.open} style={{ padding: "11px 2px 9px", textAlign: "center" }}>
        <div style={{ fontSize: "20px", height: "24px", color: "#c3c9d6" }}>{props.icon}</div>
        <Text size={11}>{props.label}</Text>
      </Press>
      {!!props.badge && (
        <div style={{ position: "absolute", top: "-6px", right: "-3px", pointerEvents: "none" }}>
          <Badge color={AMBER}>{props.badge}</Badge>
        </div>
      )}
    </div>
  );
}

/** The game that runs, else the one played last. */
function Front({ go }: { go: Go }) {
  const now = state.playing;
  const all = games();
  const game = now
    ? (all.find(
        (one) =>
          (!!now.shortcut && one.shortcut === now.shortcut) ||
          one.key === plain(now.title) ||
          (!!now.steam && one.steam === now.steam),
      ) ??
      ({ key: plain(now.title), title: now.title, steam: now.steam, installed: true } as Whole))
    : all[0];
  if (!game) return null;
  const save = saveWords(game);
  const text = now
    ? now.step === "ready" && now.synced
      ? `Drive, lưu ${ago(now.modifiedMs)}`
      : describePlaying(now)
    : playedMs(game)
      ? long(playedMs(game))
      : save.text;
  return (
    <Press
      className="gh-press gh-glow"
      open={game.key ? () => go({ name: "game", key: game.key }) : undefined}
      style={{ position: "relative", overflow: "hidden", height: "158px", borderRadius: "14px" }}
    >
      <Art title={game.title} steam={game.steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: "34px" }} />
      <div
        style={{
          position: "absolute",
          inset: 0,
          background: "linear-gradient(180deg, #07090d33 0%, #07090d00 35%, #07090df2 100%)",
        }}
      />
      <div
        style={{
          ...line,
          gap: "6px",
          position: "absolute",
          left: "10px",
          top: "10px",
          padding: "3px 9px",
          borderRadius: "11px",
          background: "#0b0d12d0",
          fontSize: "11px",
          fontWeight: 600,
        }}
      >
        <Dot color={now ? GREEN : SUB} />
        {now ? "ĐANG CHƠI" : "CHƠI GẦN ĐÂY"}
      </div>
      <div style={{ position: "absolute", left: "12px", right: "12px", bottom: "9px" }}>
        <Text size={17} bold>
          {game.title}
        </Text>
        <div style={{ ...line, gap: "6px", color: "#c3c9d6", fontSize: "12px" }}>
          {now && <LuCloud style={{ flex: "none" }} />}
          <Text size={12}>{text}</Text>
        </div>
      </div>
    </Press>
  );
}

function Person({ go }: { go: Go }) {
  const { name, picture } = steamUser();
  const { level: at, have, need } = level();
  return (
    <Press open={() => go({ name: "trophies" })} style={{ ...line, padding: "10px 12px" }}>
      <div
        style={{
          width: "42px",
          height: "42px",
          padding: "2px",
          boxSizing: "border-box",
          borderRadius: "50%",
          flex: "none",
          background: "linear-gradient(135deg,#4a7dff,#c04bf0)",
        }}
      >
        <div
          style={{
            width: "100%",
            height: "100%",
            borderRadius: "50%",
            overflow: "hidden",
            background: "#1a1d26",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontWeight: 700,
          }}
        >
          {picture ? <img src={picture} style={{ width: "100%", height: "100%" }} /> : name.slice(0, 1).toUpperCase()}
        </div>
      </div>
      <div style={grow}>
        <div style={{ ...line, gap: "8px", marginBottom: "5px" }}>
          <Text size={14} bold>
            {name}
          </Text>
          <span
            style={{
              flex: "none",
              fontSize: "10px",
              lineHeight: "16px",
              fontWeight: 700,
              padding: "0 7px",
              borderRadius: "9px",
              background: "var(--gh-soft)",
              border: `1px solid ${ACCENT}`,
            }}
          >
            LV.{at}
          </span>
        </div>
        <Meter part={have / need} />
        <Text size={11} color={SUB}>
          {have.toLocaleString("vi-VN")} / {need.toLocaleString("vi-VN")} XP
        </Text>
      </div>
    </Press>
  );
}

/** How the saves are, in one strip. */
function Strip({ go }: { go: Go }) {
  const count = (state.outcome.games ?? []).filter((game) => game.status === "synced").length;
  const needed = waiting();
  const problem = state.outcome.error ?? state.outcome.offline;
  const busy = state.working || !!state.live;
  let look: { color: string; icon: ReactNode; text: string };
  if (state.about && !state.about.connected) {
    look = { color: BLUE, icon: <FaGoogleDrive />, text: "Bấm để nối Google Drive" };
  } else if (busy) {
    const { live } = state;
    const text = live?.total ? `Đang đồng bộ ${live.done + 1}/${live.total}` : "Đang xem save";
    look = { color: BLUE, icon: <LuRefreshCw className="gamehub-spin" />, text };
  } else if (problem) {
    look = { color: AMBER, icon: <FaExclamation />, text: explain(problem) };
  } else if (needed) {
    look = { color: AMBER, icon: <FaExclamation />, text: `${needed} game cần bạn xem` };
  } else {
    look = { color: GREEN, icon: <FaCheck />, text: count ? "Mọi save đã lên Drive" : "Chưa có save nào" };
  }
  return (
    <Press
      open={() => (state.about && !state.about.connected ? signIn() : go({ name: "saves" }))}
      style={{ ...line, padding: "10px 12px", background: `${look.color}26`, borderColor: `${look.color}66` }}
    >
      <div
        style={{
          width: "20px",
          height: "20px",
          borderRadius: "50%",
          flex: "none",
          background: look.color,
          color: "#0d1016",
          fontSize: "11px",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        {look.icon}
      </div>
      <div style={grow}>
        <Text>{look.text}</Text>
      </div>
      {count > 0 && (
        <span style={{ color: SUB, fontSize: "12px", flex: "none" }}>
          {count} game
        </span>
      )}
    </Press>
  );
}

export function Home({ go, updates }: { go: Go; updates: Updating }) {
  const unread = state.notices.filter((one) => !one.read).length;
  const { about } = state;
  return (
    <>
      <Focusable style={line}>
        <Sign />
        <div style={grow}>
          <Text size={17} bold>
            Game Hub
          </Text>
          <div style={{ ...line, gap: "6px" }}>
            <Dot color={about?.connected ? GREEN : SUB} />
            <Text size={11} color={SUB}>
              {about?.device || "Bazzite"}
            </Text>
          </div>
        </div>
        <IconButton badge={unread} open={() => go({ name: "notices" })}>
          <LuBell />
        </IconButton>
        <IconButton badge={updates.update?.newer ? 1 : 0} open={() => go({ name: "settings" })}>
          <LuSettings />
        </IconButton>
      </Focusable>
      <NewVersion {...updates} />
      <FindCard done={loadSaves} />
      <ImportCard />
      <Front go={go} />
      <Person go={go} />
      <ReadsCard go={go} />
      <Focusable style={{ display: "flex", gap: "8px" }}>
        <Tile icon={<LuGamepad2 />} label="Thư viện" open={() => go({ name: "library" })} />
        <Tile
          icon={<LuRefreshCw className={state.working || state.live ? "gamehub-spin" : undefined} />}
          label="Đồng bộ"
          open={press}
        />
        <Tile icon={<LuSave />} label="Save game" badge={waiting()} open={() => go({ name: "saves" })} />
        <Tile icon={<LuLanguages />} label="Việt hoá" badge={offers().length} open={() => go({ name: "viet" })} />
      </Focusable>
      <List>
        <ListRow left={<LuDownload color={SUB} size={18} />} title="Tải game" open={() => go({ name: "store" })} />
        <ListRow left={<LuFolder color={SUB} size={18} />} title="Quản lý file" open={() => go({ name: "files" })} />
        <ListRow left={<LuHistory color={SUB} size={18} />} title="Timeline" open={() => go({ name: "timeline" })} />
        <ListRow left={<LuTrophy color={SUB} size={18} />} title="Thành tựu" open={() => go({ name: "trophies" })} />
        <ListRow left={<LuBarChart3 color={SUB} size={18} />} title="Thống kê" open={() => go({ name: "stats" })} />
        <ListRow left={<LuBrush color={SUB} size={18} />} title="Dọn dẹp" open={() => go({ name: "clean" })} />
      </List>
      <Strip go={go} />
    </>
  );
}

/** Of the games here: whose achievements are read, and whose aren't yet. */
const readsOf = () => {
  const here = games().filter((game) => game.installed);
  const of = (what: ReturnType<typeof reads>) => here.filter((game) => reads(game, state.support) === what);
  return { yes: of("yes"), no: of("no"), none: of("none"), unknown: of(undefined) };
};

function ReadsCard({ go }: { go: Go }) {
  const { yes, no, unknown } = readsOf();
  if (!yes.length && !no.length) return null;
  const all = yes.length + no.length + unknown.length;
  return (
    <Press open={() => go({ name: "reads" })} style={{ padding: "11px" }}>
      <div style={{ ...line, justifyContent: "space-between", marginBottom: "7px" }}>
        <Text size={13} bold>
          Đọc thành tựu
        </Text>
        <span style={{ color: SUB, fontSize: "18px", lineHeight: "14px" }}>›</span>
      </div>
      <div style={{ display: "flex", height: "6px", borderRadius: "3px", overflow: "hidden", background: "#ffffff1c" }}>
        <div style={{ width: `${(yes.length / all) * 100}%`, background: GREEN }} />
        <div style={{ width: `${(no.length / all) * 100}%`, background: AMBER }} />
      </div>
      <div style={{ ...line, justifyContent: "space-between", marginTop: "6px" }}>
        <Text size={12} color={GREEN}>
          {yes.length} game đọc được
        </Text>
        <Text size={12} color={no.length ? AMBER : SUB}>
          {no.length} game chưa được
        </Text>
      </div>
    </Press>
  );
}

export function Reads({ go }: { go: Go }) {
  const lists = readsOf();
  const [shown, setShown] = useState<keyof typeof lists>(lists.no.length ? "no" : "yes");
  const all: [keyof typeof lists, string][] = [
    ["yes", "Đọc được"],
    ["no", "Chưa được"],
    ["none", "Không có"],
    ["unknown", "Chưa quét"],
  ];
  const options = all
    .filter(([key]) => key === "yes" || key === "no" || lists[key].length)
    .map(([key, name]): [keyof typeof lists, string] => [key, `${name} ${lists[key].length}`]);
  return (
    <>
      <Tabs value={shown} change={setShown} options={options} />
      {!lists[shown].length && <Empty>Không có game nào loại này.</Empty>}
      <List>
        {lists[shown].map((game) => {
          const save = saveWords(game);
          const words = supportOf(game, state.support);
          return (
            <ListRow
              key={game.key}
              left={<Small title={game.title} steam={game.steam} />}
              title={game.title}
              text={
                <>
                  <span style={{ color: words?.color ?? SUB }}>
                    {words?.short.replace("Thành tựu: ", "").replace(/^./, (c) => c.toUpperCase()) ?? "Bấm Quét toàn bộ để xem"}
                  </span>
                  <br />
                  <span style={{ color: save.color }}>Save: {save.text}</span>
                </>
              }
              open={() => go({ name: "game-trophies", key: game.key })}
            />
          );
        })}
      </List>
      <ScanCard />
    </>
  );
}

function NewVersion({ update, press: start, part }: Updating) {
  if (!update?.newer) return null;
  if (part === undefined) {
    return (
      <Button main open={start}>
        Cập nhật lên {update.version}
      </Button>
    );
  }
  return (
    <Card>
      <Text bold>
        Đang tải bản {update.version}, {Math.round(part * 100)}%
      </Text>
      <Text size={11} color={SUB}>
        Xong thì Decky hỏi cài.
      </Text>
      <div style={{ height: "6px" }} />
      <Meter part={part} />
    </Card>
  );
}

// ---- library

const AT_ONCE = 18;

export function Library({ go }: { go: Go }) {
  const [filter, setFilter] = useState<"all" | "here" | "look">("all");
  const [shown, setShown] = useState(AT_ONCE);
  const look = (game: Whole) =>
    (!!game.save && NEEDS_USER.includes(game.save.status)) || (!!game.missing && !game.save);
  const wanted = games().filter((game) => filter === "all" || (filter === "here" ? game.installed : look(game)));
  return (
    <>
      <Tabs
        value={filter}
        change={(value) => {
          setFilter(value);
          setShown(AT_ONCE);
        }}
        options={[
          ["all", "Tất cả"],
          ["here", "Trên máy này"],
          ["look", "Chưa ổn"],
        ]}
      />
      {!wanted.length && <Empty>{filter === "look" ? "Mọi game đều ổn." : "Chưa thấy game nào ngoài Steam."}</Empty>}
      <Focusable
        flow-children="grid"
        style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "10px 8px" }}
      >
        {wanted.slice(0, shown).map((game) => (
          <Press
            key={game.key}
            open={() => go({ name: "game", key: game.key })}
            style={{ overflow: "hidden", paddingBottom: "5px" }}
          >
            <div style={{ position: "relative" }}>
              <Art
                title={game.title}
                steam={game.steam}
                shape="tall"
                style={{ width: "100%", aspectRatio: "2 / 3", fontSize: "22px" }}
              />
              <div
                style={{
                  position: "absolute",
                  right: "5px",
                  top: "5px",
                  padding: "4px",
                  borderRadius: "50%",
                  background: "#0b0d12d0",
                }}
              >
                <Dot color={saveWords(game).color} />
              </div>
              {["yes", "no"].includes(reads(game, state.support) ?? "") && (
                <div
                  style={{
                    position: "absolute",
                    left: "5px",
                    top: "5px",
                    padding: "3px",
                    borderRadius: "50%",
                    background: "#0b0d12d0",
                    color: reads(game, state.support) === "yes" ? GREEN : AMBER,
                    display: "flex",
                    fontSize: "12px",
                  }}
                >
                  <LuTrophy />
                </div>
              )}
            </div>
            <div style={{ padding: "4px 6px 0" }}>
              <Text size={11} bold>
                {game.title}
              </Text>
              <Text size={10} color={SUB}>
                {playedMs(game) ? long(playedMs(game)) : game.installed ? "Chưa ghi giờ" : "Chưa cài"}
              </Text>
            </div>
          </Press>
        ))}
      </Focusable>
      {wanted.length > shown && (
        <Button open={() => setShown(shown + AT_ONCE)}>Xem thêm {wanted.length - shown} game</Button>
      )}
      <Hidden />
    </>
  );
}

function Hidden() {
  const hidden = state.settings.hidden ?? [];
  if (!hidden.length) return null;
  return <Button open={() => change({ ...state.settings, hidden: [] })}>Hiện lại {hidden.length} game đã ẩn</Button>;
}

// ---- one game

const toggled = (list: string[] | undefined, one: string, on: boolean) =>
  on ? [...(list ?? []).filter((other) => other !== one), one] : (list ?? []).filter((other) => other !== one);

export function GamePage({ game, go, back }: { game: Whole; go: Go; back: () => void }) {
  const { play, trophies, save } = game;
  const words = saveWords(game);
  const muted = !!state.settings.muted?.includes(game.key);
  const reached = trophies
    ? trophies.complete
      ? `${trophies.unlocked}/${trophies.total}`
      : `${trophies.unlocked} đã đạt`
    : "Chưa đọc được";
  return (
    <>
      <div style={{ position: "relative", height: "130px", borderRadius: "14px", overflow: "hidden" }}>
        <Art title={game.title} steam={game.steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: "32px" }} />
        <div style={{ position: "absolute", inset: 0, background: "linear-gradient(180deg,#07090d00 30%,#07090df2)" }} />
        <div style={{ position: "absolute", left: "12px", right: "12px", bottom: "8px" }}>
          <Text size={17} bold>
            {game.title}
          </Text>
          <Text size={12} color="#c3c9d6">
            {game.steams?.minutes
              ? `${long(playedMs(game))}, Steam ghi`
              : play
                ? `${long(play.totalMs)}, ${play.running ? "đang chơi" : day(play.lastMs).toLowerCase()}`
                : "Chưa ghi giờ chơi"}
          </Text>
        </div>
      </div>
      {game.shortcut && (
        <Button
          main
          icon={<LuGamepad2 />}
          open={() => {
            Navigation.CloseSideMenus();
            Navigation.Navigate(`/library/app/${game.shortcut}`);
          }}
        >
          Mở trang game
        </Button>
      )}
      <List>
        <ListRow
          left={<LuSave color={words.color} />}
          title="Save"
          text={save?.localFiles ? `${words.text}, lưu ${ago(save.localModifiedMs)}` : words.text}
          color={words.color}
          open={() => openSave(game)}
        />
        <ListRow
          left={<LuTrophy color={trophies ? AMBER : SUB} />}
          title="Thành tựu"
          text={[
            reached,
            // that it works needs no word
            reads(game, state.support) === "no" && supportOf(game, state.support)?.short.replace("Thành tựu: ", ""),
          ]
            .filter(Boolean)
            .join(", ")}
          open={() => go({ name: "game-trophies", key: game.key })}
        />
        <ListRow
          left={<LuHistory color={SUB} />}
          title="Timeline"
          text={play ? `${play.sessions} phiên chơi` : "Chưa có phiên nào"}
          open={() => go({ name: "game-timeline", key: game.key })}
        />
      </List>
      <GameViet game={game} go={go} />
      {play && (
        <>
          <Head>Giờ chơi</Head>
          <Numbers
            list={[
              [long(play.todayMs), "Hôm nay"],
              [long(play.weekMs), "Tuần này"],
              [long(play.totalMs), "Tất cả"],
            ]}
          />
          {play.devices.length > 0 && <Shares list={play.devices} />}
        </>
      )}
      <Facts game={game} />
      <Head>Riêng game này</Head>
      <ToggleField
        label="Báo khi mở game"
        description="Tình trạng save và thành tựu"
        checked={!muted}
        onChange={(on) => change({ ...state.settings, muted: toggled(state.settings.muted, game.key, !on) })}
      />
      <Button icon={<LuTrash2 />} open={() => removeGame(game, back)}>
        {game.steams && !game.shortcut ? "Gỡ game trong Steam" : "Xóa khỏi Game Hub và Steam"}
      </Button>
    </>
  );
}

/** All that is known of a game, whoever said it. */
function Facts({ game }: { game: Whole }) {
  const { play, save, trophies } = game;
  const versions = save?.versions ?? [];
  const list: [string, string | undefined][] = [
    ["Nguồn", game.steams ? "Mua trên Steam" : game.shortcut ? "Thêm vào Steam bằng tay" : game.installed ? "Cài trên máy này" : "Từ máy khác"],
    ["Số trên Steam", game.steam ? String(game.steam) : undefined],
    ["Chơi lần đầu", play?.firstMs ? day(play.firstMs) : undefined],
    ["Chơi gần nhất", play?.lastMs || game.steams?.lastMs ? day(play?.lastMs || game.steams!.lastMs) : undefined],
    ["Số phiên", play?.sessions ? String(play.sessions) : undefined],
    ["Thành tựu", trophies ? `${trophies.unlocked} trên ${trophies.total}` : undefined],
    ["Thành tựu lấy từ", trophies ? trophies.source || "File của game" : undefined],
    ["Save trên máy", save?.localFiles ? `${save.localFiles} file, ${size(save.localSize)}` : undefined],
    ["Bản save trên Drive", versions.length ? `${versions.length}, mới nhất từ ${(versions.find((one) => one.newest) ?? versions[0]).device}` : undefined],
  ];
  return (
    <>
      <Head>Thông tin</Head>
      <Card style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
        {list
          .filter(([, value]) => value)
          .map(([name, value]) => (
            <div key={name} style={{ ...line, justifyContent: "space-between", gap: "10px" }}>
              <span style={{ fontSize: "12px", color: SUB, flex: "none" }}>{name}</span>
              <span style={{ fontSize: "12px", textAlign: "right", minWidth: 0 }}>{value}</span>
            </div>
          ))}
      </Card>
    </>
  );
}

function Numbers({ list }: { list: [string, string][] }) {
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

function Shares({ list }: { list: { name: string; playedMs: number }[] }) {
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

// ---- saves

interface Imported {
  added?: string[];
  kept?: string[];
  error?: string;
}
const importSaves = callable<[path: string], Imported>("import_saves");

/** The saves of a Ludusavi backup, for the games that have none. */
function ImportCard() {
  const [working, setWorking] = useState(false);
  const [done, setDone] = useState<Imported>();
  const take = async () => {
    const file = await openFilePicker(FileSelectionType.FILE, "/home", true, true, undefined, ["zip"]).catch(
      () => null,
    );
    if (!file) return;
    setWorking(true);
    const answer: Imported = await importSaves(file.realpath || file.path).catch((error) => ({ error: String(error) }));
    setDone(answer);
    setWorking(false);
    if (answer.added?.length) {
      notify("save", "Đã nhập save cũ", `${answer.added.length} game. Game nào cài trên máy là có save.`);
    }
    await loadSaves();
  };
  return (
    <>
      <Button disabled={working} open={take}>
        {working ? "Đang đọc bản backup" : "Nhập save cũ (Ludusavi)"}
      </Button>
      {done && !working && (
        <Card>
          <Text size={13} bold wrap>
            {done.error
              ? explain(done.error)
              : done.added?.length
                ? `Đã lấy save cho ${done.added.length} game`
                : "Không có game nào cần lấy save"}
          </Text>
          {!done.error && (
            <Text size={12} color={SUB} wrap>
              {[
                done.added?.join(", "),
                done.kept?.length ? `Giữ nguyên ${done.kept.length} game đã có save.` : "",
              ]
                .filter(Boolean)
                .join(". ")}
            </Text>
          )}
        </Card>
      )}
    </>
  );
}

export function Saves({ go }: { go: Go }) {
  const [filter, setFilter] = useState<"all" | "look" | "none">("all");
  const { about, live, outcome } = state;
  if (about && !about.connected) return <SignIn />;
  const saves = [...(outcome.games ?? [])].sort(
    (a, b) => ORDER.indexOf(a.status) - ORDER.indexOf(b.status) || b.localModifiedMs - a.localModifiedMs,
  );
  const needing = saves.filter((game) => NEEDS_USER.includes(game.status));
  const sure = needing
    .filter((game) => game.status === "needs-confirmation" && game.confidence === "medium")
    .map((game) => game.game);
  const missing = (outcome.withoutSaves ?? []).filter((game) => !game.inRegistry);
  missing.sort((a, b) => b.suggested.length - a.suggested.length || a.title.localeCompare(b.title));
  // a place was found while playing: the user only has to say yes
  const found = missing.filter((game) => game.suggested.length > 0);
  const without = missing.filter((game) => !game.suggested.length);
  const unknown = outcome.unknown ?? [];
  const busy = state.working || !!live;
  const problem = busy ? undefined : (outcome.error ?? outcome.offline);
  const shown = filter === "look" ? needing : saves;
  return (
    <>
      {live && live.phase !== "done" ? (
        <LiveHero live={live} />
      ) : (
        <Card style={{ borderColor: problem ? AMBER : LINE }}>
          <Text size={15} bold wrap>
            {problem ? "Chưa đồng bộ được" : waiting() ? `${waiting()} game cần bạn xem` : "Mọi save đều mới nhất"}
          </Text>
          <Text size={12} color={SUB} wrap>
            {problem ? explain(problem) : `Đồng bộ ${ago(outcome.lastSyncMs ?? 0)}`}
          </Text>
        </Card>
      )}
      <Button main disabled={busy} icon={<LuRefreshCw className={busy ? "gamehub-spin" : undefined} />} open={press}>
        {busy ? "Đang đồng bộ" : "Đồng bộ ngay"}
      </Button>
      <FindCard done={loadSaves} />
      <Tabs
        value={filter}
        change={setFilter}
        options={[
          ["all", `Có save ${saves.length}`],
          ["look", `Cần xem ${needing.length + found.length}`],
          ["none", `Chưa thấy ${without.length + unknown.length}`],
        ]}
      />
      {filter === "look" && sure.length > 1 && (
        <Button
          disabled={busy}
          open={async () => {
            const answer = await confirm(sure).catch((error) => ({ error: String(error) }));
            if (answer?.error) say("Game Hub", explain(answer.error));
            await press();
          }}
        >
          Đưa cả {sure.length} save lên Drive
        </Button>
      )}
      {filter !== "none" && found.length > 0 && (
        <>
          <Head right={found.length}>Cần xác nhận</Head>
          <List>
            {found.map((game) => (
              <ListRow
                key={game.game}
                left={<Small title={game.title} steam={game.steamId} />}
                title={game.title}
                text="Đã thấy save, bấm để xác nhận"
                color={AMBER}
                open={() => showModal(<MissingModal game={game} done={loadSaves} />)}
              />
            ))}
          </List>
        </>
      )}
      {filter !== "none" && !shown.length && !found.length && (
        <Empty>{filter === "look" ? "Không có gì phải xem." : "Chưa thấy save nào. Bấm Đồng bộ ngay để tìm."}</Empty>
      )}
      {filter !== "none" && shown.length > 0 && (
        <List>
          {shown.map((game) => (
            <ListRow
              key={`${game.game}/${game.system}`}
              left={<Small title={game.title} steam={game.steamId} />}
              title={game.title}
              text={game.message === "steam-cloud" ? "Đã chép lên Drive, Steam Cloud giữ trên máy" : WORDS[game.status]}
              color={COLORS[game.status]}
              right={<span style={{ color: SUB, fontSize: "11px", flex: "none" }}>{game.localFiles ? size(game.localSize) : ""}</span>}
              open={() => showModal(<GameModal game={game} done={loadSaves} />)}
            />
          ))}
        </List>
      )}
      {filter === "none" && !without.length && !unknown.length && <Empty>Game nào cũng đã có chỗ save.</Empty>}
      {filter === "none" && without.length > 0 && (
        <List>
          {without.map((game) => (
            <ListRow
              key={game.game}
              left={<Small title={game.title} steam={game.steamId} />}
              title={game.title}
              text="Bấm để tìm hoặc chọn chỗ lưu"
              open={() => showModal(<MissingModal game={game} done={loadSaves} />)}
            />
          ))}
        </List>
      )}
      {filter === "none" && unknown.length > 0 && (
        <>
          <Head right={unknown.length}>Save chưa rõ của game nào</Head>
          <List>
            {unknown.slice(0, 30).map((save) => (
              <ListRow
                key={save.path}
                title={save.maybe ? `${save.name} (có thể là ${save.maybe})` : save.name}
                text={`${save.files} file, ${size(save.size)}, ${ago(save.modifiedMs)}`}
                open={() => showModal(<UnknownModal save={save} games={saves} missing={missing} done={loadSaves} />)}
              />
            ))}
          </List>
        </>
      )}
      <Button icon={<LuHistory />} open={() => go({ name: "timeline" })}>
        Lịch sử save
      </Button>
    </>
  );
}

function Small({ title, steam }: { title: string; steam: number | null }) {
  return (
    <Art title={title} steam={steam} shape="small" style={{ width: "58px", height: "34px", borderRadius: "6px", fontSize: "12px" }} />
  );
}

function SignIn() {
  return (
    <>
      <Card>
        <Text size={15} bold>
          Nối Google Drive
        </Text>
        <Text size={12} color={SUB} wrap>
          Chép file client_secret….json vào thư mục Downloads trên máy này, rồi bấm Đăng nhập.
        </Text>
      </Card>
      <Button main icon={<FaGoogleDrive />} open={signIn}>
        Đăng nhập Google Drive
      </Button>
    </>
  );
}

// ---- timeline

export function TimelinePage({ of }: { of?: string }) {
  const [filter, setFilter] = useState("all");
  const [shown, setShown] = useState(30);
  const wanted = FILTERS.find(([name]) => name === filter)?.[2] ?? (() => true);
  const all = of ? entriesOf(of) : (state.timeline.entries ?? []);
  const entries = all.filter(wanted);
  const groups: { name: string; entries: Entry[] }[] = [];
  for (const entry of entries.slice(0, shown)) {
    const name = day(entry.startedMs);
    if (groups[groups.length - 1]?.name !== name) groups.push({ name, entries: [] });
    groups[groups.length - 1].entries.push(entry);
  }
  return (
    <>
      <Tabs value={filter} change={setFilter} options={FILTERS.map(([name, label]) => [name, label.replace("Phiên chơi", "Chơi")])} />
      {!entries.length && (
        <Empty>
          {all.length ? "Không có mục nào loại này." : "Chưa có gì. App tự ghi khi bạn chơi game ngoài Steam."}
        </Empty>
      )}
      {groups.map((group) => {
        const played = group.entries.reduce((sum, one) => sum + (one.kind === "played" ? one.playedMs : 0), 0);
        return (
          <div key={group.name} style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
            <Head right={played ? long(played) : undefined}>{group.name}</Head>
            <Focusable style={{ background: CARD, border: `1px solid ${LINE}`, borderRadius: "14px", padding: "4px" }}>
              {group.entries.map((entry) => (
                <EntryRow key={entry.id} entry={entry} done={loadPlay} />
              ))}
            </Focusable>
          </div>
        );
      })}
      {entries.length > shown && <Button open={() => setShown(shown + 40)}>Xem thêm</Button>}
    </>
  );
}

// ---- achievements

type Rank = { name: string; color: string };
/** From how many players have it; the ones nobody counts have no rank. */
export function rank(trophy: Trophy): Rank | undefined {
  const { percent } = trophy;
  if (percent === undefined || percent === null) {
    const cup = cupOf(trophy);
    const names = { platinum: "Bạch kim", gold: "Vàng", silver: "Bạc", bronze: "Đồng" };
    return cup && { name: names[cup], color: CUPS[cup] };
  }
  if (percent < 5) return { name: "Cực hiếm", color: AMBER };
  if (percent < 15) return { name: "Rất hiếm", color: VIOLET };
  if (percent < 40) return { name: "Hiếm", color: BLUE };
  return { name: "Thường", color: SUB };
}

const askStore = callable<[what: string, details: object], { games?: Recorded[]; error?: string }>("store");
interface Recorded {
  title: string;
  step: "on" | "was" | "none" | "failed";
}

/** What reaches achievements in a game that doesn't write them down. */
function RecordButton({ title }: { title?: string }) {
  const [working, setWorking] = useState(false);
  const [list, setList] = useState<Recorded[]>();
  const turnOn = async () => {
    setWorking(true);
    const answer = await askStore("record", {}).catch((error) => ({ error: String(error), games: undefined }));
    setWorking(false);
    if (answer.error) say("Thành tựu", explain(answer.error));
    setList(answer.games);
  };
  const shown = (list ?? []).filter((one) => !title || plain(one.title) === plain(title));
  const names = (step: Recorded["step"]) => shown.filter((one) => one.step === step).map((one) => one.title).join(", ");
  return (
    <>
      <Button disabled={working} open={turnOn}>
        {working ? "Đang xem từng game" : "Bật ghi thành tựu"}
      </Button>
      {list && (
        <Card>
          {!shown.length && (
            <Text size={12} wrap>
              Không thấy file chạy của game này, hoặc chưa biết nó là game nào trên Steam.
            </Text>
          )}
          {names("on") && (
            <Text size={12} color={GREEN} wrap>
              Vừa bật: {names("on")}. Từ lần chơi tới, thành tựu mới sẽ được ghi lại.
            </Text>
          )}
          {names("was") && (
            <Text size={12} wrap>
              Đã bật sẵn: {names("was")}.
            </Text>
          )}
          {names("none") && (
            <Text size={12} color={AMBER} wrap>
              Bản cài này không có chỗ để bật: {names("none")}. App vẫn đọc nếu game tự ghi ra file, còn không thì bạn tự đánh
              dấu.
            </Text>
          )}
          {names("failed") && (
            <Text size={12} color={AMBER} wrap>
              Chưa lấy được danh sách thành tựu: {names("failed")}. Mở trang thành tựu của game rồi thử lại.
            </Text>
          )}
        </Card>
      )}
    </>
  );
}

const exportTrophies = callable<[], { file?: string; error?: string }>("export_trophies");
const importPack = callable<[path: string], { title?: string; news?: { trophies: unknown[] }[]; error?: string }>("import_pack");

/** For sets of achievements players make, and to keep one's own elsewhere. */
function PackButtons() {
  const [working, setWorking] = useState(false);
  const take = async () => {
    const file = await openFilePicker(FileSelectionType.FILE, "/home", true, true, undefined, ["json"]).catch(() => null);
    if (!file) return;
    setWorking(true);
    const answer = await importPack(file.realpath || file.path).catch((error) => ({ error: String(error), title: "", news: [] }));
    await loadTrophies();
    setWorking(false);
    const found = (answer.news ?? []).reduce((sum, one) => sum + one.trophies.length, 0);
    say(answer.title || "Thành tựu", answer.error ? "File này không phải bộ thành tựu" : `Đã nhập${found ? `, ${found} cái đã đạt sẵn` : ""}`);
  };
  const save = async () => {
    setWorking(true);
    const answer = await exportTrophies().catch((error) => ({ error: String(error), file: "" }));
    setWorking(false);
    say("Thành tựu", answer.error ? explain(answer.error) : `Đã lưu vào Downloads: ${answer.file?.split("/").pop()}`);
  };
  return (
    <Focusable style={{ display: "flex", gap: "8px" }}>
      <Button disabled={working} open={take}>
        Nhập bộ
      </Button>
      <Button disabled={working} open={save}>
        Xuất JSON
      </Button>
    </Focusable>
  );
}

const newest = (list: Trophy[]) =>
  list.filter((one) => one.unlock).sort((a, b) => (b.unlock?.atMs ?? 0) - (a.unlock?.atMs ?? 0));

export function Trophies({ go }: { go: Go }) {
  const [sort, setSort] = useState<"near" | "recent" | "name">("near");
  const all = state.trophies;
  const { level: at, have, need } = level();
  const reached = all.reduce((sum, game) => sum + game.unlocked, 0);
  const whole = all.filter((game) => game.complete && game.trophies.length > 0);
  const part = (game: GameTrophies) => (game.complete ? game.unlocked / Math.max(1, game.total) : 0);
  const rare = all.flatMap((game) => game.trophies).filter((one) => one.unlock && ["gold", "platinum"].includes(cupOf(one) ?? "")).length;
  const list = [...all].sort((a, b) => {
    if (sort === "name") return a.title.localeCompare(b.title);
    if (sort === "recent") return (newest(b.trophies)[0]?.unlock?.atMs ?? 0) - (newest(a.trophies)[0]?.unlock?.atMs ?? 0);
    return part(b) - part(a) || b.unlocked - a.unlocked;
  });
  const latest = all
    .flatMap((game) => newest(game.trophies).slice(0, 3).map((trophy) => ({ game, trophy })))
    .filter((one) => one.trophy.unlock?.atMs)
    .sort((a, b) => (b.trophy.unlock?.atMs ?? 0) - (a.trophy.unlock?.atMs ?? 0))
    .slice(0, 3);
  const without = games().filter((game) => !game.trophies && game.installed);
  const open = (title: string) => {
    const game = games().find((one) => one.trophies?.title === title);
    if (game) go({ name: "game-trophies", key: game.key });
  };
  return (
    <>
      <ScanCard />
      <Card>
        <div style={{ ...line, marginBottom: "8px" }}>
          <Text size={22} bold color="var(--gh-accent2)">
            LV.{at}
          </Text>
          <div style={grow}>
            <Meter part={have / need} />
            <Text size={11} color={SUB}>
              Còn {(need - have).toLocaleString("vi-VN")} XP là lên cấp {at + 1}
            </Text>
          </div>
        </div>
        <Text size={11} color={SUB} wrap>
          Mỗi giờ chơi 20 XP, mỗi thành tựu 10 đến 50 XP, càng hiếm càng nhiều.
        </Text>
      </Card>
      <Numbers
        list={[
          [String(reached), "Đã đạt"],
          [String(whole.filter((game) => part(game) === 1).length), "Game đủ 100%"],
          [String(rare), "Loại hiếm"],
        ]}
      />
      {latest.length > 0 && (
        <>
          <Head>Mới đạt</Head>
          <List>
            {latest.map(({ game, trophy }) => (
              <ListRow
                key={`${game.key}/${trophy.name}`}
                left={<Medal trophy={trophy} />}
                title={trophy.title}
                text={`${game.title}, ${ago(trophy.unlock?.atMs ?? 0)}`}
                open={() => open(game.title)}
              />
            ))}
          </List>
        </>
      )}
      <Head right={`${all.length} game`}>Theo game</Head>
      <Tabs
        value={sort}
        change={setSort}
        options={[
          ["near", "Gần xong"],
          ["recent", "Mới đạt"],
          ["name", "Tên"],
        ]}
      />
      {!list.length && <Empty>Chưa đọc được thành tựu nào. Bấm nút dưới để app tìm trong file của game.</Empty>}
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
        {list.map((game) => (
          <Press key={game.key} open={() => open(game.title)} style={{ ...line, padding: "8px" }}>
            <Art title={game.title} steam={game.steam} shape="tall" style={{ width: "42px", height: "62px", borderRadius: "7px" }} />
            <div style={grow}>
              <Text size={14} bold>
                {game.title}
              </Text>
              <Text size={11} color={SUB}>
                {game.complete ? `${game.unlocked} trên ${game.total}` : `${game.unlocked} đã đạt, chưa có danh sách đủ`}
                {game.steam && ["none", "off", "on-windows"].includes(state.support[game.steam]?.step)
                  ? `, ${supportWords(state.support[game.steam])?.short.replace("Thành tựu: ", "")}`
                  : ""}
              </Text>
              {game.complete && (
                <div style={{ marginTop: "5px" }}>
                  <Meter part={part(game)} color={part(game) === 1 ? AMBER : ACCENT} />
                </div>
              )}
            </div>
            {game.complete && (
              <span style={{ flex: "none", fontSize: "13px", fontWeight: 700 }}>{Math.round(part(game) * 100)}%</span>
            )}
          </Press>
        ))}
      </Focusable>
      <RecordButton />
      <PackButtons />
      {without.length > 0 && (
        <>
          <Head right={without.length}>Chỉ có cột mốc Game Hub</Head>
          <List>
            {without.slice(0, 30).map((game) => {
              const marks = state.milestones[game.key] ?? [];
              return (
                <ListRow
                  key={game.key}
                  left={<Small title={game.title} steam={game.steam} />}
                  title={game.title}
                  text={marks.length ? `${marks.filter((one) => one.atMs !== null).length} trên ${marks.length} cột mốc` : "Chưa chơi phiên nào"}
                  open={() => go({ name: "game-trophies", key: game.key })}
                />
              );
            })}
          </List>
        </>
      )}
    </>
  );
}

function Medal({ trophy }: { trophy: Trophy }) {
  const color = rank(trophy)?.color ?? GREEN;
  if (trophy.icon) {
    return <img src={trophy.icon} loading="lazy" style={{ width: "34px", height: "34px", borderRadius: "7px", flex: "none" }} />;
  }
  return (
    <div
      style={{
        width: "34px",
        height: "34px",
        borderRadius: "7px",
        flex: "none",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        background: `${color}2e`,
        color,
      }}
    >
      <LuTrophy />
    </div>
  );
}

/** Asked for once while the plugin runs. */
const learned = new Set<number>();

const far = (one: Trophy) => (one.need ? (one.have ?? 0) / one.need : 0);

export function GameTrophiesPage({ game }: { game: Whole }) {
  const [filter, setFilter] = useState<"all" | "done" | "going" | "left" | "rare">("all");
  const [asking, setAsking] = useState(false);
  const [problem, setProblem] = useState("");
  const [fast, setFast] = useState(false);
  const own = game.trophies;
  const steam = game.steam ?? own?.steam;
  const whole = !!own?.complete && own.trophies.some((one) => one.percent !== undefined);
  const learn = async () => {
    if (!steam) return;
    learned.add(steam);
    setAsking(true);
    const answer = await learnTrophies(own?.title ?? game.title, steam).catch((error) => ({
      error: String(error),
      count: undefined,
    }));
    await loadTrophies();
    setAsking(false);
    setProblem(
      answer.error
        ? `Chưa lấy được danh sách từ Steam: ${answer.error}`
        : answer.count
          ? ""
          : "Steam không có danh sách thành tựu cho game này.",
    );
  };
  useEffect(() => {
    if (steam && !whole && !learned.has(steam)) learn();
    // Steam may know more since the last time
    if (game.steams) steamTrophies(game.steams.appid);
    else if (steam && !state.support[steam]) loadSupport();
  }, [steam]);
  const choose = () => showModal(<PickGame title={game.title} />);
  if (!own) {
    return (
      <>
        <SupportLine game={game} all={state.support} />
        {asking ? (
          <Empty>Đang lấy danh sách thành tựu của {game.title}</Empty>
        ) : (
          <Empty>
            {problem ||
              (steam
                ? `Chưa có danh sách thành tựu của ${game.title}.`
                : `Không biết ${game.title} là game nào trên Steam nên chưa lấy được danh sách.`)}
          </Empty>
        )}
        <Milestones game={game} all={state.milestones} />
        {!!steam && !game.steams && (
          <Button main disabled={asking} open={learn}>
            Lấy danh sách thành tựu
          </Button>
        )}
        <Ways game={game} support={steam ? state.support[steam] : undefined} />
        <Button open={choose}>{steam ? "Sai game? Chọn lại" : "Chọn đúng game trên Steam"}</Button>
      </>
    );
  }
  const mark = async (trophy: Trophy) => {
    const answer = await markTrophy(own.title, own.steam ?? 0, trophy.name, !trophy.unlock).catch((error) => ({
      error: String(error),
    }));
    if (answer?.error) say(game.title, explain(answer.error));
    await loadTrophies();
  };
  const ask = (trophy: Trophy) =>
    showModal(
      <ConfirmModal
        strTitle={trophy.unlock ? `Bỏ đánh dấu ${trophy.title}?` : `Đánh dấu đã đạt ${trophy.title}?`}
        strDescription="Chỉ ghi trong Game Hub, không đổi gì trong game hay trên Steam."
        strOKButtonText={trophy.unlock ? "Bỏ đánh dấu" : "Đánh dấu"}
        strCancelButtonText="Hủy"
        onOK={() => mark(trophy)}
      />,
    );
  const { total } = own;
  const list = [...own.trophies]
    .filter(
      (one) =>
        filter === "all" ||
        (filter === "rare"
          ? ["gold", "platinum"].includes(cupOf(one) ?? "")
          : filter === "going"
            ? !one.unlock && (one.have ?? 0) > 0
            : (filter === "done") === !!one.unlock),
    )
    .sort(
      (a, b) =>
        Number(!!b.unlock) - Number(!!a.unlock) ||
        (b.unlock?.atMs ?? 0) - (a.unlock?.atMs ?? 0) ||
        far(b) - far(a),
    );
  const official = list.filter((one) => !one.hub);
  const hubs = list.filter((one) => one.hub);
  const lines = (some: Trophy[]) => (
    <Focusable style={{ background: CARD, border: `1px solid ${LINE}`, borderRadius: "14px", padding: "4px" }}>
      {some.map((trophy) => (
        <TrophyLine
          key={trophy.name}
          trophy={trophy}
          tag={rank(trophy)}
          press={
            game.steams || own.source === "RPCS3" || trophy.unlock?.how === "detected"
              ? undefined
              : () => (fast ? mark(trophy) : ask(trophy))
          }
        />
      ))}
    </Focusable>
  );
  return (
    <>
      <Card>
        <div style={line}>
          <Art title={game.title} steam={game.steam} shape="tall" style={{ width: "46px", height: "68px", borderRadius: "8px" }} />
          <div style={grow}>
            <div style={{ ...line, justifyContent: "space-between" }}>
              <Text size={15} bold>
                {game.title}
              </Text>
              {own.complete && (
                <span style={{ flex: "none", fontSize: "15px", fontWeight: 700 }}>
                  {Math.round((own.unlocked / Math.max(1, total)) * 100)}%
                </span>
              )}
            </div>
            <Text size={12} color={SUB}>
              {own.complete ? `${own.unlocked} trên ${total} thành tựu` : `${own.unlocked} đã đạt`}
            </Text>
            {own.complete && (
              <div style={{ marginTop: "7px" }}>
                <Meter part={own.unlocked / Math.max(1, total)} />
              </div>
            )}
          </div>
        </div>
        {own.trophies.some((one) => cupOf(one)) && (
          <div style={{ marginTop: "11px" }}>
            <Cups trophies={own.trophies} complete={own.complete} />
          </div>
        )}
      </Card>
      <SupportLine game={game} all={state.support} />
      <Tabs
        value={filter}
        change={setFilter}
        options={[
          ["all", "Tất cả"],
          ["done", "Đã đạt"],
          ["left", "Chưa đạt"],
          // most games don't say how far one is
          ...(own.trophies.some((one) => !one.unlock && (one.have ?? 0) > 0) ? [["going", "Đang làm"] as ["going", string]] : []),
          ["rare", "Hiếm"],
        ]}
      />
      {(asking || problem) && <Empty>{asking ? "Đang lấy tên và danh sách đầy đủ" : problem}</Empty>}
      {!list.length && <Empty>Không có thành tựu nào loại này.</Empty>}
      {official.length > 0 && lines(official)}
      {hubs.length > 0 && (
        <>
          <Head right={`${hubs.filter((one) => one.unlock).length} trên ${hubs.length}`}>Thành tựu Game Hub</Head>
          {lines(hubs)}
        </>
      )}
      <Text size={11} color={SUB} wrap>
        {game.steams
          ? "Steam mở khóa và ghi lại, app lấy về mỗi khi có cái mới."
          : "Bấm vào cái chưa đạt để tự đánh dấu. Cái đọc từ file của game thì không sửa được."}
      </Text>
      {!game.steams && (
        <ToggleField
          label="Đánh dấu nhanh"
          description="Bấm vào là đánh dấu luôn, không hỏi lại"
          checked={fast}
          onChange={setFast}
        />
      )}
      <Milestones game={game} all={state.milestones} />
      <Ways game={game} support={steam ? state.support[steam] : undefined} />
      {!game.steams && <Button open={choose}>Sai game? Chọn lại</Button>}
    </>
  );
}

// ---- numbers

export function Stats({ go }: { go: Go }) {
  const { summary } = state.timeline;
  if (!summary?.games.length) {
    return <Empty>Chưa có số liệu. App tự ghi khi bạn chơi game ngoài Steam, game Steam thì Steam đã ghi sẵn.</Empty>;
  }
  const most = [...summary.games].sort((a, b) => b.totalMs - a.totalMs).slice(0, 6);
  const steam = (title: string) => games().find((game) => game.play?.title === title);
  return (
    <>
      <Numbers
        list={[
          [long(summary.todayMs), "Hôm nay"],
          [long(summary.weekMs), "Tuần này"],
          [long(summary.monthMs), "Tháng này"],
        ]}
      />
      <Card>
        <Days days={summary.days} />
      </Card>
      <Numbers
        list={[
          [long(summary.totalMs), "Tổng cộng"],
          [String(summary.sessions), "Phiên chơi"],
          [long(summary.averageMs), "Mỗi phiên"],
        ]}
      />
      <Head>Chơi nhiều nhất</Head>
      <List>
        {most.map((game) => {
          const whole = steam(game.title);
          return (
            <ListRow
              key={game.title}
              left={<Small title={game.title} steam={game.steam ?? whole?.steam ?? null} />}
              title={game.title}
              text={<Meter part={game.totalMs / most[0].totalMs} />}
              right={<span style={{ fontSize: "12px", flex: "none" }}>{long(game.totalMs)}</span>}
              open={whole ? () => go({ name: "game", key: whole.key }) : undefined}
            />
          );
        })}
      </List>
      <Head>Theo máy</Head>
      <Shares list={summary.devices} />
    </>
  );
}

// ---- the rest

const NOTICE: Record<Notice["kind"], [ReactNode, string]> = {
  save: [<LuCloud />, BLUE],
  trophy: [<LuTrophy />, AMBER],
  warn: [<FaExclamation />, RED],
  done: [<FaCheck />, GREEN],
};

export function Notices({ go, unread }: { go: Go; unread: Set<number> }) {
  const { notices } = state;
  const open = (one: Notice) => {
    if (one.kind === "warn") return go({ name: "saves" });
    const game = one.game && games().find((other) => other.title === one.game);
    return game ? go({ name: "game", key: game.key }) : undefined;
  };
  if (!notices.length) return <Empty>Chưa có thông báo. Save, thành tựu và việc cần bạn xem sẽ hiện ở đây.</Empty>;
  return (
    <>
      <List>
        {notices.slice(0, 50).map((one) => (
          <ListRow
            key={one.id}
            left={<span style={{ color: NOTICE[one.kind][1], fontSize: "16px", display: "flex" }}>{NOTICE[one.kind][0]}</span>}
            title={one.title}
            text={one.text}
            right={
              <span style={{ ...line, gap: "6px", flex: "none", fontSize: "10px", color: SUB }}>
                {ago(one.at)}
                {unread.has(one.id) && <Dot color={RED} />}
              </span>
            }
            open={() => open(one)}
          />
        ))}
      </List>
      <Button open={() => setNotices([])}>Xóa hết</Button>
    </>
  );
}

/** Colors, picture and blur. Seen at once, saved when the slider rests. */
function LookSettings() {
  const [look, setLook] = useState(lookOf(state.settings.look));
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const tune = (part: Partial<typeof look>) => {
    const next = { ...look, ...part };
    setLook(next);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => change({ ...state.settings, look: next }), 350);
  };
  return (
    <>
      <Head>Giao diện</Head>
      <Tabs value={look.color} options={LOOKS} change={(color) => tune({ color })} />
      <Text size={11} color={SUB} wrap>
        Màu Steam lấy theo nút của Steam trên máy, kể cả khi bạn dùng theme CSS Loader.
      </Text>
      <ToggleField
        label="Ảnh nền theo game"
        description="Ảnh game đang chơi nằm mờ phía sau"
        checked={look.picture}
        onChange={(picture) => tune({ picture })}
      />
      {look.picture && (
        <>
          <SliderField label="Độ mờ (blur)" value={look.blur} min={0} max={30} step={2} showValue onChange={(blur) => tune({ blur })} />
          <SliderField
            label="Độ trong của thẻ"
            value={look.clear}
            min={0}
            max={80}
            step={5}
            showValue
            valueSuffix="%"
            onChange={(clear) => tune({ clear })}
          />
        </>
      )}
      <ToggleField label="Hiệu ứng chuyển động" checked={look.motion} onChange={(motion) => tune({ motion })} />
    </>
  );
}

interface Account {
  id: number;
  name: string;
  current: boolean;
  mine: boolean;
}
const steamAccounts = callable<[mine?: number[]], { accounts?: Account[]; error?: string }>("steam_accounts");

/** Steam keeps the achievements of everyone who was signed in on the device. */
function SteamAccounts() {
  const [list, setList] = useState<Account[]>([]);
  const [working, setWorking] = useState(false);
  useEffect(() => {
    steamAccounts()
      .then((answer) => setList(answer.accounts ?? []))
      .catch(() => undefined);
  }, []);
  if (!list.length) return null;
  const pick = async (id: number, on: boolean) => {
    const before = list;
    const next = list.map((one) => (one.id === id ? { ...one, mine: on } : one));
    setList(next);
    setWorking(true);
    const answer = await steamAccounts(next.filter((one) => one.mine).map((one) => one.id)).catch((error) => ({
      error: String(error),
      accounts: undefined,
    }));
    if (answer.error) {
      setList(before);
      say("Game Hub", explain(answer.error));
    } else {
      if (answer.accounts) setList(answer.accounts);
      await steamTrophies(undefined, true);
      await loadTrophies();
    }
    setWorking(false);
  };
  return (
    <>
      <Head>Tài khoản Steam của bạn</Head>
      <Text size={11} color={SUB} wrap>
        Thành tựu của tài khoản đang bật được tính hết. Tài khoản tắt (mượn, dùng chung) chỉ tính cái đạt đúng lúc bạn chơi.
      </Text>
      {list.map((one) => (
        <ToggleField
          key={one.id}
          label={one.name || String(one.id)}
          description={one.current ? "Đang đăng nhập" : undefined}
          disabled={working}
          checked={one.mine}
          onChange={(on) => pick(one.id, on)}
        />
      ))}
    </>
  );
}

export function SettingsPage({ updates }: { updates: Updating }) {
  const { about, settings } = state;
  const { update } = updates;
  const [auto, setAutoShown] = useState(about?.auto ?? true);
  const toggle = (
    name: "play" | "saves" | "steam" | "show" | "compact" | "today" | "last" | "save" | "right" | "tellSave" | "tellTrophy" | "tellOpen" | "onlyRare" | "quiet" | "steams",
    label: string,
    description?: string,
    first = true,
  ) => (
    <ToggleField
      label={label}
      description={description}
      checked={settings[name] ?? first}
      onChange={(on) => change({ ...state.settings, [name]: on })}
    />
  );
  const words = !update
    ? "Đang kiểm tra"
    : update.error
      ? "Không kiểm tra được, xem lại mạng"
      : update.newer
        ? `Có bản ${update.version}`
        : "Đang dùng bản mới nhất";
  return (
    <>
      <LookSettings />
      <Head>Đồng bộ</Head>
      {about?.connected ? (
        <ToggleField
          label="Tự động đồng bộ save"
          description="Khi đóng game và mỗi 10 phút"
          checked={auto}
          onChange={async (on) => {
            setAutoShown(on);
            await setAuto(on).catch(() => undefined);
            await loadSaves();
          }}
        />
      ) : (
        <SignIn />
      )}
      <Head>Thông báo</Head>
      {toggle("tellOpen", "Khi mở game", "Save và game có hỗ trợ thành tựu không")}
      {toggle("tellSave", "Khi save lên Drive")}
      {toggle("tellTrophy", "Khi mở khóa thành tựu")}
      {(settings.tellTrophy ?? true) && toggle("onlyRare", "Chỉ thành tựu hiếm", undefined, false)}
      <SliderField
        label="Popup hiện trong"
        value={settings.popupSeconds ?? 4}
        min={2}
        max={10}
        step={1}
        showValue
        valueSuffix=" giây"
        onChange={(popupSeconds: number) => change({ ...state.settings, popupSeconds })}
      />
      <DropdownItem
        label="Âm thanh thành tựu"
        rgOptions={SOUNDS.map(([data, label]) => ({ data, label }))}
        selectedOption={settings.sound ?? "chime"}
        onChange={({ data }: { data: Sound }) => {
          change({ ...state.settings, sound: data });
          playSound(data);
        }}
      />
      {settings.sound !== "off" && (
        <SliderField
          label="Âm lượng"
          value={settings.volume ?? 60}
          min={10}
          max={100}
          step={10}
          showValue
          onChange={(volume: number) => change({ ...state.settings, volume })}
        />
      )}
      <Button
        open={() =>
          toast({ kind: "trophy", title: "Thử popup", text: "Mở khóa, 3.9% người chơi có", more: "Game Hub", rare: true })
        }
      >
        Xem thử popup thành tựu
      </Button>
      {toggle("quiet", "Im lặng khi đang chơi", "Chỉ báo khi có việc cần bạn xem", false)}
      <SteamAccounts />
      <Head>Giờ chơi</Head>
      {toggle("play", "Ghi giờ chơi", "Game ngoài Steam, trên máy này")}
      {toggle("saves", "Ghi hoạt động save")}
      {toggle("steam", "Tổng giờ ở chỗ giờ chơi của Steam", "Cộng mọi máy, chỉ cho game thêm bằng tay")}
      {toggle("steams", "Hiện cả game của Steam", "Trong Thư viện, với giờ chơi Steam đã ghi")}
      <Button open={() => showModal(<HoursCheck />)}>Kiểm tra giờ chơi</Button>
      <Head>Thẻ trên trang game của Steam</Head>
      {toggle("show", "Hiện thẻ giờ chơi")}
      {(settings.show ?? true) && (
        <>
          {toggle("compact", "Kiểu gọn", "Chỉ một dòng tổng giờ", false)}
          {!settings.compact && toggle("today", "Hôm nay và tuần này")}
          {!settings.compact && toggle("last", "Lần chơi gần nhất")}
          {!settings.compact && toggle("save", "Trạng thái save")}
          {toggle("right", "Đặt bên phải", undefined, false)}
        </>
      )}
      <Head right={update?.current}>Phiên bản</Head>
      <Text size={12} color={SUB}>
        {updates.part !== undefined ? `Đang tải, ${Math.round(updates.part * 100)}%` : words}
      </Text>
      <Button main={update?.newer} disabled={!update || updates.part !== undefined} open={updates.press}>
        {update?.newer ? `Cập nhật lên ${update.version}` : "Kiểm tra cập nhật"}
      </Button>
    </>
  );
}

export const TITLES: Record<Exclude<Page["name"], "home" | "game">, string> = {
  library: "Thư viện",
  saves: "Save game",
  viet: "Việt hoá",
  store: "Tải game",
  files: "Quản lý file",
  timeline: "Timeline",
  trophies: "Thành tựu",
  stats: "Thống kê",
  clean: "Dọn dẹp",
  reads: "Đọc thành tựu",
  notices: "Thông báo",
  settings: "Cài đặt",
  "game-trophies": "Thành tựu",
  "game-timeline": "Timeline",
};

export { find };
