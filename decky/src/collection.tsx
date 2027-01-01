import { Focusable, Menu, MenuItem, TextField, showContextMenu } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import { LuCloud, LuCompass, LuFilter, LuPlus, LuStar } from "react-icons/lu";

import { isOver, change, games, loadDownloads, loadOwned, loadSupport, playedMs, state } from "./data";
import type { Whole } from "./data";
import { addProgram } from "./game";
import { ACCENT, AMBER, Art, Bar2, Button, Chips, Empty, GREEN, IconButton, Meter, Press, SUB, Text, grow, line, useHead, usePageActs } from "./kit";
import { ORDERS, belongs, choose, groupsOf, isPinned, part } from "./library";
import type { Group, Order } from "./library";
import { gameMenu, hoursOf, isNow, platformOf, saveWords } from "./parts";
import type { Go } from "./parts";
import { NEEDS_USER } from "./shared";
import { reads } from "./support";

/** Every game of the user's, in one place: what is installed, what waits on
 * Drive, and what was only added to the library. */

const AT_ONCE = 18;

/** Kept while other pages show: coming back finds it as it was left. */
const view = { asked: "", group: "all" as Group, order: "usual" as Order, shown: AT_ONCE };

const AFTER = { list: "tiles", tiles: "poster", poster: "list" } as const;
const LOOKS = { list: "Thẻ ngang", tiles: "Lưới 3 cột", poster: "Bìa lớn" } as const;

/** What is said of a game under its picture. */
const under = (game: Whole): [string, string] => {
  if (game.download && !game.shortcut) return isOver(game.download) ? ["Chờ cài đặt", AMBER] : [`Đang tải ${Math.floor((game.download.part ?? 0) * 100)}%`, GREEN];
  if (isNow(game)) return ["Đang chơi", GREEN];
  if (playedMs(game)) return [hoursOf(game), SUB];
  return game.installed ? ["Chưa chơi", SUB] : game.owned?.sources?.length ? ["Tải được", GREEN] : ["Chưa cài đặt", SUB];
};

/** One game in a line: its picture, its hours, how far its achievements are,
 * and how its save is. */
function GameLine({ game, go }: { game: Whole; go: Go }) {
  const own = game.trophies;
  const done = part(game);
  const [words, color] = under(game);
  const save = saveWords(game);
  return (
    <Press open={() => go({ name: "game", key: game.key })} more={[() => gameMenu(game, go), "Tùy chọn"]} style={{ ...line, gap: "12px", padding: "9px", minHeight: "98px" }}>
      <Art title={game.title} steam={game.steam} shape="tall" style={{ width: "62px", height: "82px", borderRadius: "11px", flex: "none", fontSize: "15px" }} />
      <div style={grow}>
        <div style={{ ...line, gap: "6px" }}>
          <div style={{ minWidth: 0, fontSize: "15px", lineHeight: "19px", fontWeight: 700, display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{game.title}</div>
          {isPinned(state.settings, game) && <LuStar size={13} color={AMBER} fill={AMBER} style={{ flex: "none" }} />}
        </div>
        <Text size={12} color={color}>
          {[platformOf(game), words].filter((one, at) => one && (at || one !== "Chưa cài")).join(" · ")}
        </Text>
        {own && (
          <>
            <Text size={12} color={SUB}>
              {own.complete ? `${own.unlocked}/${own.total} thành tựu` : `${own.unlocked} thành tựu`}
            </Text>
            {done !== undefined && (
              <div style={{ margin: "3px 0" }}>
                <Meter part={done} />
              </div>
            )}
          </>
        )}
        {(game.save || game.missing) && (
          <Text size={12} color={game.save?.status === "synced" ? ACCENT : save.color}>
            {game.save?.status === "synced" ? "Save đã đồng bộ" : save.text}
          </Text>
        )}
      </div>
      <span style={{ color: SUB, fontSize: "20px", flex: "none" }}>›</span>
    </Press>
  );
}

/** Only what asks for something, or is the user's own: a picture without a
 * sign is a game that is fine. */
function Signs({ game, look }: { game: Whole; look: boolean }) {
  const list = [
    isPinned(state.settings, game) && <LuStar key="pin" color={AMBER} fill={AMBER} />,
    look && <LuCloud key="save" color={AMBER} />,
  ].filter(Boolean);
  if (!list.length) return null;
  return <div style={{ position: "absolute", right: "5px", top: "5px", display: "flex", gap: "5px", padding: "4px 5px", borderRadius: "9px", background: "#0b0d12d0", fontSize: "11px" }}>{list}</div>;
}

export function Library({ go }: { go: Go }) {
  const [, again] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const set = (next: Partial<typeof view>) => {
    Object.assign(view, { shown: AT_ONCE }, next);
    again((count) => count + 1);
  };
  const { asked, group, order, shown } = view;
  const layout = state.settings.libraryLayout ?? "list";
  usePageActs({ y: [() => change({ ...state.settings, libraryLayout: AFTER[layout] }), LOOKS[AFTER[layout]]] });
  useEffect(() => {
    loadDownloads();
    loadOwned();
    loadSupport();
  }, []);
  const look = (game: Whole) => (!!game.save && NEEDS_USER.includes(game.save.status)) || (!!game.missing && !game.save);
  const all = games();
  const knows = { look, unread: (game: Whole) => reads(game, state.support) === "no", nowMs: Date.now() };
  const wanted = choose(all, asked, group, order, state.settings, knows);
  const groups = groupsOf(state.settings).filter(([name]) => name === "all" || name === group || all.some((game) => belongs(name, game, state.settings, knows)));
  const quick: Group[] = ["all", "here", "cloud", "get", "pinned"];
  const chips = groups.filter(([name]) => quick.includes(name) || name === group).sort(([a], [b]) => (quick.indexOf(a) + 9) % 9 - ((quick.indexOf(b) + 9) % 9));
  const hidden = state.settings.hidden ?? [];
  const further = () => {
    const before = shown;
    set({ shown: shown + AT_ONCE });
    // the pad goes on with the next game, not with what stands below
    requestAnimationFrame(() => {
      const next = box.current?.children[before] as HTMLElement | undefined;
      const press = next?.matches(".gh-press") ? next : next?.querySelector<HTMLElement>(".gh-press");
      press?.focus({ preventScroll: true });
      press?.scrollIntoView({ block: "center" });
    });
  };
  const filter = () =>
    showContextMenu(
      <Menu label="Lọc và sắp xếp">
        {ORDERS.map(([name, label]) => (
          <MenuItem key={name} onSelected={() => set({ order: name })}>
            {name === order ? "✓ " : ""}Xếp: {label}
          </MenuItem>
        ))}
        {groups
          .filter(([name]) => !quick.includes(name))
          .map(([name, label]) => (
            <MenuItem key={name} onSelected={() => set({ group: name })}>
              {name === group ? "✓ " : ""}Lọc: {label}
            </MenuItem>
          ))}
        {(Object.keys(LOOKS) as (keyof typeof LOOKS)[]).map((name) => (
          <MenuItem key={name} onSelected={() => change({ ...state.settings, libraryLayout: name })}>
            {name === layout ? "✓ " : ""}Kiểu xem: {LOOKS[name]}
          </MenuItem>
        ))}
        {hidden.length > 0 && <MenuItem onSelected={() => change({ ...state.settings, hidden: [] })}>Hiện lại {hidden.length} game đã ẩn</MenuItem>}
      </Menu>,
    );
  const add = () => void addProgram(() => void loadDownloads());
  useHead([{ icon: <LuPlus />, name: "Thêm game từ file EXE", open: add }]);
  return (
    <>
      <Focusable flow-children="horizontal" style={{ display: "flex", alignItems: "center", gap: "7px" }}>
        <div className="gh-search" style={grow}>
          <TextField {...({ placeholder: "Tìm trong thư viện" } as object)} value={asked} bShowClearAction onChange={(event) => set({ asked: event.target.value })} />
        </div>
        <IconButton open={filter} name="Lọc và sắp xếp">
          <LuFilter />
        </IconButton>
      </Focusable>
      <Chips value={group} options={chips.map(([name, label]) => [name, `${label} ${name === "all" ? all.length : all.filter((game) => belongs(name, game, state.settings, knows)).length}`])} change={(name) => set({ group: name })} />
      {!wanted.length && (
        <>
          <Empty>
            {asked ? `Không tìm thấy “${asked}” trong thư viện.` : all.length ? "Không có game nào trong nhóm này." : "Thư viện trống. Thêm game từ file EXE, hoặc tìm game trong Khám phá."}
          </Empty>
          <Button main icon={<LuCompass />} open={() => go({ name: "discover" })}>
            Mở Khám phá
          </Button>
        </>
      )}
      {!!wanted.length && layout === "list" && (
        <Focusable ref={box} style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
          {wanted.slice(0, shown).map((game) => (
            <GameLine key={game.key} game={game} go={go} />
          ))}
        </Focusable>
      )}
      {!!wanted.length && layout !== "list" && (
        <Focusable ref={box} flow-children="grid" style={{ display: "grid", gridTemplateColumns: `repeat(${layout === "tiles" ? 3 : 2}, minmax(0, 1fr))`, gap: "12px 9px" }}>
          {wanted.slice(0, shown).map((game) => {
            const [words, color] = under(game);
            return (
              <div key={game.key} style={{ minWidth: 0 }}>
                <Press
                  open={() => go({ name: "game", key: game.key })}
                  more={[() => gameMenu(game, go), "Tùy chọn"]}
                  className="gh-press gh-tile"
                  style={{ position: "relative", overflow: "hidden", padding: 0, aspectRatio: layout === "tiles" ? "1" : "2 / 3" }}
                >
                  <Art title={game.title} steam={game.steam} shape="tall" style={{ position: "absolute", inset: 0, fontSize: "20px" }} />
                  <Signs game={game} look={look(game)} />
                </Press>
                <div onClick={() => go({ name: "game", key: game.key })} style={{ paddingTop: "6px" }}>
                  <Text size={12} bold>
                    {game.title}
                  </Text>
                  <Text size={11} color={color}>
                    {words}
                  </Text>
                </div>
              </div>
            );
          })}
        </Focusable>
      )}
      {wanted.length > shown && (
        <Bar2>
          <Button open={further}>Xem thêm {wanted.length - shown} game ⌄</Button>
        </Bar2>
      )}
      <Button icon={<LuPlus />} open={add}>
        Thêm game thủ công
      </Button>
    </>
  );
}
