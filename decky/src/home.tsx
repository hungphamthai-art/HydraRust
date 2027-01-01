import { Focusable, NavEntryPositionPreferences } from "@decky/ui";
import { Fragment, useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import {
  LuAlertTriangle, LuBell, LuCheck, LuChevronRight, LuCloud, LuCloudOff, LuCompass, LuDownload, LuGamepad2, LuLayoutGrid, LuPlay, LuRefreshCw,
  LuSettings, LuTrophy, LuUploadCloud, LuDownloadCloud, LuWrench,
} from "react-icons/lu";

import { Picture, lately } from "./achieve";
import { HoursChart } from "./chart";
import { isOver, games, loadSaves, state, waiting } from "./data";
import type { Whole } from "./data";
import { ACCENT, AMBER, Art, BLUE, Badge, Button, Card, Dot, GREEN, Head, IconButton, List, ListRow, Meter, Press, RED, SUB, Sign, Text, grow, line } from "./kit";
import { belongs, isPinned } from "./library";
import { daysAgo, gameMenu, hoursOf, isNow, press, signIn, start, starts } from "./parts";
import type { Go } from "./parts";
import { FindCard } from "./places";
import { day, long } from "./play";
import type { Entry } from "./play";
import { ago, explain, size } from "./shared";
import { Profile, reachedOf } from "./profile";
import { Spotlight } from "./highlight";
import { followArt, lookOf } from "./theme";
import type { Updating } from "./update";

// ---- the games, as on a console

/** Which games stand in the row, as the user wants them. */
function shelfOf(): Whole[] {
  const want = state.settings.shelf ?? "recent";
  const all = games();
  const knows = { look: () => false, unread: () => false, nowMs: Date.now() };
  const own = {
    recent: () => all.filter((game) => game.installed || game.play),
    installed: () => all.filter((game) => game.installed),
    pinned: () => all.filter((game) => isPinned(state.settings, game)),
    new: () => all.filter((game) => belongs("new", game, state.settings, knows)),
    almost: () => all.filter((game) => belongs("almost", game, state.settings, knows)),
  }[want]();
  // an empty choice shows nothing at all: then the usual
  const list = own.length ? own : all.filter((game) => game.installed || game.play);
  return [...list.filter(isNow), ...list.filter((one) => !isNow(one))].slice(0, 14);
}

/** What the pad stood on last, for coming back to the first page. */
const LIBRARY = " library";
let stood = "";

/** Four covers as one picture, for the library. */
function Covers({ list, style }: { list: Whole[]; style?: CSSProperties }) {
  return (
    <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gridTemplateRows: "1fr 1fr", overflow: "hidden", ...style }}>
      {list.slice(0, 4).map((one) => (
        <Art key={one.key} eager title={one.title} steam={one.steam} shape="tall" style={{ width: "100%", height: "100%", fontSize: 0 }} />
      ))}
    </div>
  );
}

function Fact({ name, value, color }: { name: string; value: string; color?: string }) {
  return (
    <div style={{ minWidth: 0 }}>
      <Text size={11} color="#c3ccd9">
        {name}
      </Text>
      <Text size={13} bold color={color}>
        {value}
      </Text>
    </div>
  );
}

const PLACES = 6;
/** The last ones, and always as many squares: what is under them never
 * jumps from game to game. */
function LastOnes({ game }: { game?: Whole }) {
  const last = lately(game?.trophies?.trophies ?? []).slice(0, PLACES);
  return (
    <div style={{ display: "grid", gridTemplateColumns: `repeat(${PLACES}, minmax(0, 1fr))`, gap: "7px" }}>
      {last.map((one) => (
        <Picture key={one.name} trophy={one} game={game!} size="100%" />
      ))}
      {Array.from({ length: PLACES - last.length }, (_, n) => (
        <div key={n} style={{ aspectRatio: "1", borderRadius: "18%", border: "1px dashed #ffffff3b", background: "#ffffff0d", display: "flex", alignItems: "center", justifyContent: "center", fontSize: "15px", fontWeight: 700, color: "#ffffff66", boxSizing: "border-box" }}>
          ?
        </div>
      ))}
    </div>
  );
}

/** The new picture comes over the old one, so that it never goes dark. */
function Stage({ game, soft }: { game?: Whole; soft: boolean }) {
  const [shown, setShown] = useState<Whole[]>(game ? [game] : []);
  useEffect(() => {
    if (game) setShown((old) => [...old.filter((one) => one.key !== game.key).slice(-1), game]);
  }, [game?.key]);
  return (
    <div style={{ position: "absolute", inset: 0, overflow: "hidden", pointerEvents: "none", WebkitMaskImage: "linear-gradient(180deg,transparent,#000 13%,#000 88%,transparent)" }}>
      {shown.map((one) => (
        <Art
          key={one.key}
          eager
          className="gh-come"
          title={one.title}
          steam={one.steam}
          shape="tall"
          painted={one === shown[shown.length - 1] ? followArt : undefined}
          style={{ position: "absolute", inset: soft ? "-30px" : 0, fontSize: 0, filter: soft ? "blur(18px) brightness(.6)" : undefined }}
        />
      ))}
    </div>
  );
}

/** The last games side by side. The one the pad stands on fills the stage
 * with nothing to press; the library is the last of them. */
function Shelf({ go, large }: { go: Go; large: boolean }) {
  const all = games();
  const list = shelfOf();
  const [at, setAt] = useState(stood);
  const game = at === LIBRARY ? undefined : (list.find((one) => one.key === at) ?? list[0]);
  const chosen = game?.key ?? LIBRARY;
  const strip = useRef<HTMLDivElement>(null);
  const stand = (key: string) => {
    stood = key;
    setAt(key);
  };
  const across = large ? 3 : 5;
  // whole tiles only: one step further when the next would be cut off
  useEffect(() => {
    const row = strip.current;
    const one = row?.querySelector<HTMLElement>(".gh-chosen");
    const next = row?.children[1] as HTMLElement | undefined;
    const first = row?.children[0] as HTMLElement | undefined;
    if (!row || !one || !first || !next) return;
    const step = next.offsetLeft - first.offsetLeft;
    const place = Math.round((one.offsetLeft - first.offsetLeft) / step);
    const left = Math.round(row.scrollLeft / step);
    // the one before and the one after are seen too
    const to = place <= left ? place - 1 : place >= left + across - 1 ? place - across + 2 : left;
    row.scrollLeft = Math.max(0, to) * step;
  }, [chosen, large]);

  const own = game?.trophies;
  const count = !own ? "Chưa có" : own.complete ? `${own.unlocked}/${own.total}` : `${own.unlocked}`;
  const gap = 8;
  const tile = (key: string, open: () => void, inside: ReactNode, mine?: Whole) => (
    <Press
      key={key}
      className={`gh-press gh-tile${key === chosen ? " gh-chosen" : ""}`}
      preferred={key === chosen}
      reached={() => stand(key)}
      // a finger chooses first; the pad has chosen already
      open={() => (key === chosen ? open() : stand(key))}
      more={mine ? [() => gameMenu(mine, go), "Tùy chọn"] : undefined}
      style={{ position: "relative", flex: "none", width: `calc((100% - ${(across - 1) * gap}px) / ${across})`, aspectRatio: large ? "3 / 4" : "1", padding: 0 }}
    >
      {inside}
    </Press>
  );
  const name = game ? game.title : "Thư viện";
  const picture: CSSProperties = { position: "absolute", inset: 0, borderRadius: "inherit", overflow: "hidden" };
  return (
    <>
      <div className="gh-head">
        <Text size={16} bold>
          Tiếp tục chơi
        </Text>
        <span onClick={() => go({ name: "library" })} style={{ fontSize: "13px", color: SUB, cursor: "pointer" }}>
          Thư viện ›
        </span>
      </div>
    <div style={{ position: "relative", margin: "-10px -12px 0", padding: "8px 12px 4px" }}>
      <Stage game={game ?? list[0]} soft={!game} />
      <Focusable
        ref={strip}
        flow-children="horizontal"
        className="gh-strip"
        navEntryPreferPosition={NavEntryPositionPreferences.PREFERRED_CHILD}
        style={{ gap: `${gap}px`, position: "relative", paddingTop: "18px", paddingBottom: "20px" }}
      >
        {list.map((one) =>
          tile(
            one.key,
            () => go({ name: "game", key: one.key }),
            <>
              <Art eager title={one.title} steam={one.steam} shape="tall" style={{ ...picture, fontSize: "15px" }} />
              {isNow(one) && (
                <span style={{ position: "absolute", right: "5px", top: "5px" }}>
                  <Dot color={GREEN} />
                </span>
              )}
            </>,
            one,
          ),
        )}
        {tile(
          LIBRARY,
          () => go({ name: "library" }),
          <>
            <Covers list={all} style={picture} />
            <div style={{ ...picture, background: "#07090da6", display: "flex", alignItems: "center", justifyContent: "center" }}>
              <LuLayoutGrid size={20} color="#fff" />
            </div>
          </>,
        )}
      </Focusable>
      <div style={{ height: large ? "20px" : "58px" }} />
      <div className="gh-glass" style={{ position: "relative", padding: "10px 11px 11px", display: "flex", flexDirection: "column", gap: "9px" }}>
        <div style={{ height: "38px", display: "flex", alignItems: "center" }}>
          <div style={{ fontSize: name.length > 19 ? "14px" : "18px", lineHeight: name.length > 19 ? "19px" : "24px", fontWeight: 700, display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{name}</div>
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "8px" }}>
          {game ? (
            <>
              <Fact name="Giờ chơi" value={isNow(game) ? "Đang chơi" : hoursOf(game)} color={isNow(game) ? GREEN : undefined} />
              <Fact name="Thành tựu" value={count} />
              <Fact name="Save" value={game.save?.localFiles ? daysAgo(game.save.localModifiedMs) : "Chưa có"} />
            </>
          ) : (
            <>
              <Fact name="Tất cả" value={`${all.length} game`} />
              <Fact name="Đã cài" value={`${all.filter((one) => one.installed).length} game`} />
              <Fact name="Yêu thích" value={`${(state.settings.pinned ?? []).length} game`} />
            </>
          )}
        </div>
        {!large && <LastOnes game={game} />}
        <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px" }}>
          {game ? (
            <>
              {starts(game) && (
                <Button main icon={<LuPlay />} open={() => start(game)}>
                  {isNow(game) ? "Chơi tiếp" : "Chơi"}
                </Button>
              )}
              <Button main={!starts(game)} open={() => go({ name: "game", key: game.key })}>
                Chi tiết
              </Button>
            </>
          ) : (
            <Button main icon={<LuLayoutGrid />} open={() => go({ name: "library" })}>
              Mở thư viện
            </Button>
          )}
        </Focusable>
      </div>
    </div>
    </>
  );
}

/** The same without pictures: one line a game. */
function Quick({ go }: { go: Go }) {
  return (
    <>
      <Head>Chơi gần đây</Head>
      <List>
        {shelfOf()
          .slice(0, 4)
          .map((game) => (
            <ListRow
              key={game.key}
              left={<Art title={game.title} steam={game.steam} shape="small" style={{ width: "62px", height: "29px", borderRadius: "5px" }} />}
              title={game.title}
              text={isNow(game) ? "Đang chơi" : hoursOf(game)}
              color={isNow(game) ? GREEN : undefined}
              open={() => go({ name: "game", key: game.key })}
              more={[() => gameMenu(game, go), "Tùy chọn"]}
            />
          ))}
      </List>
    </>
  );
}

// ---- where everything is

const busyDownloads = () => (state.downloads ?? []).filter((one) => !isOver(one)).length;

function Places({ go }: { go: Go }) {
  const here = games().filter((game) => game.installed).length;
  const list: [string, string, ReactNode, () => void, number?][] = [
    ["Thư viện", `${here} đã cài`, <LuGamepad2 />, () => go({ name: "library" })],
    ["Khám phá", "Game mới", <LuCompass />, () => go({ name: "discover" })],
    ["Tải xuống", busyDownloads() ? "Đang tải" : "Hàng đợi", <LuDownload />, () => go({ name: "downloads" }), busyDownloads()],
    ["Thành tựu", `${reachedOf()} đã đạt`, <LuTrophy />, () => go({ name: "trophies" })],
    ["Cloud Save", state.about?.connected ? "Đang bật" : "Chưa kết nối", <LuCloud />, () => go({ name: "saves" }), waiting()],
    ["Công cụ", "Tiện ích", <LuWrench />, () => go({ name: "tools" })],
  ];
  return (
    <Focusable flow-children="grid" className="gh-tiles">
      {list.map(([name, text, icon, open, badge]) => (
        <div key={name} style={{ position: "relative", minWidth: 0 }}>
          <Press open={open} style={{ ...line, minHeight: "54px", padding: "7px 8px", gap: "8px", letterSpacing: "-.035em" }}>
            <span style={{ width: "24px", flex: "none", display: "flex", justifyContent: "center", fontSize: "21px", color: ACCENT }}>{icon}</span>
            <div style={grow}>
              <Text size={13} bold>
                {name}
              </Text>
              <Text size={11} color={SUB}>
                {text}
              </Text>
            </div>
          </Press>
          {!!badge && (
            <div style={{ position: "absolute", top: "-5px", right: "-3px", pointerEvents: "none", zIndex: 3 }}>
              <Badge color={AMBER}>{badge > 9 ? "9+" : badge}</Badge>
            </div>
          )}
        </div>
      ))}
    </Focusable>
  );
}

/** What comes in now. */
function Coming({ go }: { go: Go }) {
  const list = (state.downloads ?? []).filter((one) => !isOver(one)).slice(0, 2);
  if (!list.length) return null;
  return (
    <List>
      {list.map((one) => (
        <ListRow
          key={one.title}
          left={<LuDownload color="var(--gh-accent2)" size={18} />}
          title={one.title}
          text={<Meter part={one.part ?? 0} />}
          right={<span style={{ fontSize: "12px", flex: "none" }}>{Math.floor((one.part ?? 0) * 100)}%</span>}
          open={() => go({ name: "downloads" })}
        />
      ))}
    </List>
  );
}

// ---- what happened

const DEEDS: Record<Entry["kind"], [ReactNode, string, (entry: Entry) => string]> = {
  played: [<LuGamepad2 />, GREEN, (one) => (one.end === "running" ? "Đang chơi" : `Đã chơi ${long(one.playedMs)}`)],
  uploaded: [<LuUploadCloud />, BLUE, (one) => `Đã tải save lên${one.size ? `, ${size(one.size)}` : ""}`],
  restored: [<LuDownloadCloud />, BLUE, () => "Đã khôi phục save mới nhất"],
  conflict: [<LuAlertTriangle />, RED, () => "Phát hiện xung đột phiên bản save"],
  chosen: [<LuCheck />, AMBER, () => "Đã chọn phiên bản save"],
};
function Activity({ go }: { go: Go }) {
  const list = (state.timeline.entries ?? []).slice(0, 4);
  if (!list.length) return null;
  return (
    <>
      <Head>Hoạt động gần đây</Head>
      <List>
        {list.map((one) => {
          const [icon, color, words] = DEEDS[one.kind];
          const game = games().find((other) => other.title === one.title);
          return (
            <ListRow
              key={one.id}
              left={<span style={{ display: "flex", flex: "none", fontSize: "17px", color }}>{icon}</span>}
              title={one.title}
              text={words(one)}
              right={<span style={{ flex: "none", fontSize: "11px", color: SUB }}>{Date.now() - one.startedMs < 86400000 ? ago(one.startedMs) : day(one.startedMs).replace(/ năm \d+|,? ?\/?\d{4}$/, "").split(",").pop()?.trim()}</span>}
              open={() => (game ? go({ name: "game", key: game.key }) : go({ name: "timeline" }))}
            />
          );
        })}
        <ListRow title="Xem tất cả hoạt động" open={() => go({ name: "timeline" })} />
      </List>
    </>
  );
}

// ---- the saves, in one line

function Cloud({ go }: { go: Go }) {
  const count = (state.outcome.games ?? []).filter((game) => game.status === "synced").length;
  const needed = waiting();
  const problem = state.outcome.error ?? state.outcome.offline;
  const busy = state.working || !!state.live;
  const off = !!state.about && !state.about.connected;
  const { live } = state;
  const [color, icon, title, text]: [string, ReactNode, string, string] = off
    ? [BLUE, <LuCloudOff />, "Chưa kết nối Google Drive", "Kết nối để đồng bộ save giữa các thiết bị"]
    : busy
      ? [BLUE, <LuRefreshCw className="gamehub-spin" />, "Đang đồng bộ", live?.total ? `${live.title || "Đang xử lý"}, ${live.done + 1}/${live.total}` : "Đang kiểm tra save"]
      : problem
        ? [AMBER, <LuAlertTriangle />, "Chưa đồng bộ được", explain(problem)]
        : needed
          ? [AMBER, <LuAlertTriangle />, `${needed} game cần xác nhận`, "Mở Cloud Save để xử lý"]
          : [GREEN, <LuCloud />, "Save đã được đồng bộ", `${count} game${state.outcome.lastSyncMs ? `, ${ago(state.outcome.lastSyncMs)}` : ""}`];
  return (
    <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px" }}>
      <Press open={() => (off ? void signIn() : go({ name: "saves" }))} style={{ ...line, ...grow, padding: "10px 12px", borderColor: `${color}66`, background: `linear-gradient(90deg, ${color}2b, transparent 75%), var(--gh-card)` }}>
        <span style={{ display: "flex", flex: "none", fontSize: "20px", color }}>{icon}</span>
        <div style={grow}>
          <Text bold>{title}</Text>
          <Text size={12} color={SUB}>
            {text}
          </Text>
        </div>
        <LuChevronRight color={SUB} style={{ flex: "none" }} />
      </Press>
      {!off && !busy && (
        <IconButton high name="Đồng bộ ngay" open={() => void press()}>
          <LuRefreshCw />
        </IconButton>
      )}
    </Focusable>
  );
}

function Week({ go }: { go: Go }) {
  const { summary } = state.timeline;
  const days = summary?.calendar ?? [];
  if (!days.length) return null;
  return (
    <>
      <HoursChart only="week" calendar={days} months={[]} />
      <Button open={() => go({ name: "stats" })}>Xem thống kê đầy đủ</Button>
    </>
  );
}

// ---- the page

/** The parts of the first page, in the order they come without a wish. */
export const PARTS: [string, string][] = [
  ["profile", "Hồ sơ và thống kê"],
  ["menu", "Menu chính"],
  ["shelf", "Hàng game"],
  ["loading", "Đang tải"],
  ["cloud", "Trạng thái đồng bộ"],
  ["spotlight", "Thành tựu nổi bật"],
  ["week", "Giờ chơi trong tuần"],
  ["activity", "Hoạt động gần đây"],
];
export const partsOf = (settings: { home?: string[] }): string[] => {
  const all = PARTS.map(([name]) => name);
  const own = (settings.home ?? []).filter((name) => all.includes(name));
  return [...own, ...all.filter((name) => !own.includes(name))];
};

export function NewVersion({ update, press: begin, part }: Updating) {
  if (!update?.newer) return null;
  if (part === undefined) {
    return (
      <Button main open={begin}>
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
        Decky sẽ hỏi cài đặt khi tải xong.
      </Text>
      <div style={{ height: "6px" }} />
      <Meter part={part} />
    </Card>
  );
}

export function Home({ go, updates }: { go: Go; updates: Updating }) {
  const unread = state.notices.filter((one) => !one.read).length;
  const { layout } = lookOf(state.settings.look);
  const off = state.settings.homeOff ?? [];
  const parts: Record<string, ReactNode> = {
    profile: <Profile open={() => go({ name: "trophies" })} />,
    shelf: layout === "list" ? <Quick go={go} /> : <Shelf go={go} large={layout === "poster"} />,
    menu: <Places go={go} />,
    loading: <Coming go={go} />,
    cloud: <Cloud go={go} />,
    spotlight: <Spotlight />,
    week: <Week go={go} />,
    activity: <Activity go={go} />,
  };
  return (
    <>
      <Focusable flow-children="horizontal" style={{ ...line, gap: "8px" }}>
        <Sign size={26} />
        <div style={{ ...grow, ...line, gap: "7px" }}>
          <Text size={15} bold>
            Game Hub
          </Text>
          <Dot color={state.about?.connected ? GREEN : SUB} />
        </div>
        <IconButton name="Thông báo" badge={unread} open={() => go({ name: "notices" })}>
          <LuBell />
        </IconButton>
        <IconButton name="Cài đặt" badge={updates.update?.newer ? 1 : 0} open={() => go({ name: "settings" })}>
          <LuSettings />
        </IconButton>
      </Focusable>
      <NewVersion {...updates} />
      <FindCard done={loadSaves} />
      {partsOf(state.settings)
        .filter((name) => !off.includes(name))
        .map((name) => (
          <Fragment key={name}>{parts[name]}</Fragment>
        ))}
    </>
  );
}
