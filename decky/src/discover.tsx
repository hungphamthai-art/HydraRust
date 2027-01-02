import { Focusable, ModalRoot, TextField, Menu, MenuItem, showContextMenu, showModal, staticClasses } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import { LuBookmark, LuDownload, LuSearch, LuSettings2 } from "react-icons/lu";

import { callable } from "./calls";
import { isOver, change, games, meet, state as hub } from "./data";
import type { Found } from "./data";
import { layout, Art, Bar2, Button, Card, Chips, Empty, GREEN, Head, Press, SUB, Tabs, Text, line, pad, useHead, usePageActs } from "./kit";
import { firstNew } from "./focus";
import type { Go } from "./parts";
import { AMBER, explain, say } from "./shared";
import { get, isWished, steamOf, wish } from "./store";
import { Styles } from "./theme";

/** A store to look around in. What it shows are lists others keep: Steam's
 * own, and those of the catalogue. Nothing is called popular here that nobody
 * counted. */

interface Page {
  games?: Found[];
  next?: number;
  total?: number;
  error?: string;
}
const catalogue = callable<[shelf: string, start: number, tag: number], Page>("catalogue");
const findGames = callable<[text: string], Found[] | { error: string }>("find_games");
const suggest = callable<[text: string], { id: number; name: string }[] | { error: string }>("search_steam");

interface Shelf {
  id: string;
  name: string;
  /** Whose list it is, for who wonders. */
  of: string;
  steam: boolean;
}
const SHELVES: Shelf[] = [
  { id: "hot", name: "Xu hướng", of: "Được tìm nhiều trong ngày, theo Hydra", steam: false },
  { id: "top", name: "Bán chạy", of: "Bảng xếp hạng doanh thu của Steam", steam: true },
  { id: "weekly", name: "Trong tuần", of: "Được tìm nhiều trong tuần, theo Hydra", steam: false },
  { id: "new", name: "Mới ra mắt", of: "Game mới được quan tâm trên Steam", steam: true },
  { id: "loved", name: "Đánh giá cao", of: "Theo đánh giá của người chơi trên Steam", steam: true },
  { id: "deals", name: "Giảm giá", of: "Khuyến mãi đang bán chạy trên Steam", steam: true },
  { id: "achievements", name: "Săn thành tựu", of: "Game được săn thành tựu nhiều, theo Hydra", steam: false },
  { id: "soon", name: "Sắp phát hành", of: "Được chờ đợi nhiều trên Steam", steam: true },
];
const shelfNamed = (id: string) => SHELVES.find((one) => one.id === id)!;
/** The same lists as the page of 1.4.1 has them: four first, and by kind. */
const NOW: Shelf[] = [
  { ...shelfNamed("hot"), name: "Xu hướng" },
  { ...shelfNamed("new"), name: "Mới" },
  { ...shelfNamed("loved"), name: "Phổ biến", of: "Được đánh giá cao trên Steam" },
  { ...shelfNamed("top"), id: "kinds", name: "Thể loại", of: "Bán chạy trên Steam theo từng thể loại" },
  shelfNamed("weekly"),
  shelfNamed("deals"),
  shelfNamed("achievements"),
  shelfNamed("soon"),
];
const listOf = (shelf: Shelf) => (shelf.id === "kinds" ? "top" : shelf.id);
const KINDS: [string, string][] = [
  ["0", "Tất cả"],
  ["19", "Hành động"],
  ["122", "Nhập vai"],
  ["1695", "Thế giới mở"],
  ["29482", "Soulslike"],
  ["1685", "Co-op"],
  ["1667", "Kinh dị"],
  ["1743", "Đối kháng"],
  ["699", "Đua xe"],
  ["701", "Thể thao"],
  ["1742", "Cốt truyện"],
  ["492", "Indie"],
];

const GENRES: Record<number, string> = {
  122: "Nhập vai", 19: "Hành động", 1695: "Thế giới mở", 29482: "Soulslike", 1667: "Kinh dị", 1743: "Đối kháng", 699: "Đua xe", 701: "Thể thao",
  9: "Chiến thuật", 599: "Mô phỏng", 1662: "Sinh tồn", 1663: "Bắn súng", 1774: "Bắn súng", 21: "Phiêu lưu", 1716: "Roguelike", 1685: "Co-op", 492: "Indie",
};

/** Looked at once while Steam runs: coming back finds it all there. */
interface Kept {
  list: Found[];
  next: number;
  total: number;
  atMs: number;
}
const shelves = new Map<string, Kept>();
const AN_HOUR = 3_600_000;
const HYDRA_PAGE = 24;

async function more(shelf: Shelf, tag: number): Promise<Kept> {
  const key = `${listOf(shelf)}/${tag}`;
  const before = shelves.get(key) ?? { list: [], next: 0, total: 0, atMs: Date.now() };
  let found: Found[] = [];
  let next = 0;
  let { total } = before;
  if (shelf.steam) {
    const answer = await catalogue(listOf(shelf), before.next, tag);
    if (answer.error || !answer.games) throw new Error(answer.error ?? "offline");
    found = answer.games;
    next = answer.next ?? 0;
    total = answer.total ?? 0;
  } else {
    const answer = await get<Found[]>("home", { list: shelf.id, skip: before.next });
    found = Array.isArray(answer) ? answer : [];
    // a page that isn't full is the last
    next = found.length >= HYDRA_PAGE ? before.next + HYDRA_PAGE : 0;
  }
  const known = new Set(before.list.map((one) => one.shop + one.objectId));
  const fresh = found.filter((one) => !known.has(one.shop + one.objectId) && known.add(one.shop + one.objectId));
  // the same games again: the list has no more
  const kept = { list: [...before.list, ...fresh], next: fresh.length ? next : 0, total, atMs: Date.now() };
  shelves.set(key, kept);
  return kept;
}

/** One list, as far as it was looked at. */
function useShelf(shelf: Shelf, tag = 0) {
  const key = `${listOf(shelf)}/${tag}`;
  const [, again] = useState(0);
  const [problem, setProblem] = useState("");
  const [working, setWorking] = useState(false);
  const busy = useRef("");
  const load = async () => {
    if (busy.current === key) return;
    busy.current = key;
    setWorking(true);
    setProblem("");
    try {
      await more(shelf, tag);
    } catch (error) {
      setProblem(explain(error instanceof Error ? error.message : String(error)));
    }
    if (busy.current === key) busy.current = "";
    setWorking(false);
    again((count) => count + 1);
  };
  useEffect(() => {
    const kept = shelves.get(key);
    if (kept && Date.now() - kept.atMs > AN_HOUR) shelves.delete(key);
    if (!shelves.has(key)) void load();
  }, [key]);
  return { kept: shelves.get(key), problem, working, load };
}

/** What is said under a game's picture. */
const under = (game: Found, here: Set<number | null>): [string, string] =>
  here.has(steamOf(game)) ? ["Trong thư viện", GREEN] : game.sources?.length ? ["Tải được", GREEN] : game.off ? [`Giảm ${game.off}%`, AMBER] : game.liked ? [`${game.liked}% tích cực`, SUB] : ["", SUB];

const nameOfTags = (game: Found) =>
  (game.tags ?? [])
    .map((tag) => GENRES[tag])
    .filter(Boolean)
    .slice(0, 2)
    .join(" · ");

/** A card with the game's cover, its name and what it is. */
function Tile({ game, open, here }: { game: Found; open: () => void; here: Set<number | null> }) {
  const [, again] = useState(0);
  const [words, color] = under(game, here);
  const kind = nameOfTags(game);
  return (
    <Press
      open={open}
      className="gh-press gh-tile"
      more={[
        () => {
          wish(game);
          again((count) => count + 1);
        },
        isWished(game) ? "Bỏ Muốn chơi" : "Muốn chơi",
      ]}
      style={{ position: "relative", minWidth: 0, padding: 0, display: "flex", flexDirection: "column" }}
    >
      <Art title={game.title} steam={steamOf(game)} shape="tall" style={{ width: "100%", aspectRatio: "3 / 4", height: "auto", borderRadius: "var(--gh-radius) var(--gh-radius) 0 0", fontSize: "24px" }} />
      {isWished(game) && (
        <span style={{ position: "absolute", right: "7px", top: "7px", padding: "5px", borderRadius: "50%", background: "#0b0d12d0", display: "flex", fontSize: "13px" }}>
          <LuBookmark color={AMBER} fill={AMBER} />
        </span>
      )}
      <div style={{ padding: layout.new ? "6px 7px 7px" : "8px 10px 10px", minWidth: 0 }}>
        <div style={{ fontSize: layout.new ? "12.5px" : "14px", lineHeight: layout.new ? "16px" : "18px", height: layout.new ? "32px" : "36px", fontWeight: 600, display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{game.title}</div>
        {kind && !layout.new && (
          <Text size={12} color={SUB}>
            {kind}
          </Text>
        )}
        <div style={{ minHeight: "16px" }}>
          <Text size={12} color={color}>
            {words}
          </Text>
        </div>
      </div>
    </Press>
  );
}

const inLibrary = () => new Set(games().map((game) => game.steam));

/** What is typed is looked for at once. */
function Search(props: { start: string; open: (game: Found) => void; all: (text: string) => void; closeModal?: () => void }) {
  const [text, setText] = useState(props.start);
  const [list, setList] = useState<Found[]>([]);
  const [note, setNote] = useState("");
  const asked = useRef(0);
  useEffect(() => {
    const wanted = text.trim();
    const now = ++asked.current;
    if (wanted.length < 2) {
      setList([]);
      setNote("");
      return undefined;
    }
    const timer = setTimeout(async () => {
      setNote("Đang tìm");
      const answer = await suggest(wanted).catch((error) => ({ error: String(error) }));
      if (now !== asked.current) return;
      if (!Array.isArray(answer)) return setNote("Chưa có gợi ý. Chọn Tìm tất cả để thử tiếp.");
      setList(answer.slice(0, 7).map((one) => ({ shop: "steam", objectId: String(one.id), title: one.name })));
      setNote(answer.length ? "" : "Không có kết quả gần đúng. Thử từ khoá ngắn hơn.");
    }, 280);
    return () => clearTimeout(timer);
  }, [text]);
  const all = (words = text) => {
    if (!words.trim()) return;
    const kept = [words.trim(), ...(hub.settings.searched ?? []).filter((one) => one.toLowerCase() !== words.trim().toLowerCase())];
    change({ ...hub.settings, searched: kept.slice(0, 6) });
    props.closeModal?.();
    props.all(words.trim());
  };
  return (
    <ModalRoot closeModal={props.closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Tìm game</div>
      <TextField
        label="Tên game hoặc mã AppID của Steam"
        value={text}
        focusOnMount
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event: any) => event.key === "Enter" && all()}
      />
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "6px", margin: "10px 0" }}>
        {list.map((game) => (
          <Press
            key={game.objectId}
            open={() => {
              props.closeModal?.();
              props.open(game);
            }}
            style={{ ...line, gap: "12px", padding: "6px" }}
          >
            <Art title={game.title} steam={steamOf(game)} shape="small" style={{ width: "108px", height: "50px", borderRadius: "6px" }} />
            <Text size={15} bold>
              {game.title}
            </Text>
          </Press>
        ))}
        {note && <Text color={SUB}>{note}</Text>}
        {!text.trim() && !!hub.settings.searched?.length && (
          <>
            <Head>Tìm kiếm gần đây</Head>
            <Focusable style={{ display: "flex", flexWrap: "wrap", gap: "7px" }}>
              {hub.settings.searched.map((words) => (
                <Press key={words} open={() => all(words)} style={{ padding: "6px 12px" }}>
                  <Text size={13}>{words}</Text>
                </Press>
              ))}
            </Focusable>
          </>
        )}
      </Focusable>
      <Button main disabled={!text.trim()} icon={<LuSearch />} open={() => all()}>
        Tìm tất cả
      </Button>
    </ModalRoot>
  );
}

/** Where the user was: the page is left for a game's and come back to. */
let looked: { text: string; list: Found[] } | undefined;
let whole = "hot";
let kind = "0";
let only = false;

/** One game large. It is called the week's only when the week's list says so. */
function Stage({ open }: { open: (game: Found) => void }) {
  const week = useShelf(shelfNamed("weekly"));
  const hot = useShelf(shelfNamed("hot"));
  const game = week.kept?.list[0] ?? hot.kept?.list[0];
  const kind = game && nameOfTags(game);
  return (
    <Press open={() => game && open(game)} disabled={!game} style={{ position: "relative", height: "158px", padding: 0, overflow: "hidden", borderColor: "transparent" }}>
      {game && <Art eager title={game.title} steam={steamOf(game)} shape="wide" style={{ position: "absolute", inset: 0, fontSize: "26px" }} />}
      <div style={{ position: "absolute", inset: 0, background: "linear-gradient(180deg,transparent 20%,#050a10ee 96%),linear-gradient(90deg,#0b0f1833,transparent)" }} />
      <div style={{ position: "absolute", left: "12px", right: "12px", bottom: "10px" }}>
        <Text size={11.5} color="var(--gh-accent2)">
          {week.kept?.list.length ? "Nổi bật trong tuần" : "Phổ biến"}
        </Text>
        <div style={{ fontSize: "19px", letterSpacing: "-.45px", lineHeight: "22px", fontWeight: 700, display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{game?.title ?? "Đang tải"}</div>
        {kind && (
          <Text size={12} color="#d5dded">
            {kind}
          </Text>
        )}
      </div>
    </Press>
  );
}

/** A whole list, as long as it is wished for. */
function Whole({ shelf, open }: { shelf: Shelf; open: (game: Found) => void }) {
  const [tag, setTag] = useState(kind);
  const { kept, problem, working, load } = useShelf(shelf, shelf.steam ? Number(tag) : 0);
  const [, again] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const here = inLibrary();
  const all = kept?.list ?? [];
  const ready = all.filter((game) => game.sources?.length);
  const shown = only && ready.length ? ready : all;
  usePageActs({
    x: [
      () =>
        showContextMenu(
          <Menu label={shelf.name}>
            <MenuItem
              onSelected={() => {
                only = !only;
                again((count) => count + 1);
              }}
            >
              {only ? "Hiện tất cả game" : `Chỉ hiện game tải được (${ready.length})`}
            </MenuItem>
          </Menu>,
        ),
      "Bộ lọc",
    ],
  });
  const further = async () => {
    const before = shown.map((game) => game.shop + game.objectId);
    await load();
    // the pad goes on where it was, to the first new one
    requestAnimationFrame(() => {
      const now = (shelves.get(`${listOf(shelf)}/${shelf.steam ? Number(tag) : 0}`)?.list ?? []).filter((game) => !only || !ready.length || game.sources?.length).map((game) => game.shop + game.objectId);
      const first = firstNew(before, now);
      const next = first === undefined ? undefined : box.current?.querySelectorAll<HTMLElement>(".gh-tile")[now.indexOf(first)];
      if (next) {
        next.focus({ preventScroll: true });
        next.scrollIntoView({ block: "nearest" });
      }
    });
  };
  return (
    <div ref={box} style={{ display: "flex", flexDirection: "column", gap: "var(--gh-gap)" }}>
      <div>
        <Text size={16} bold>
          {shelf.name}
        </Text>
        <Text size={12} color={SUB} wrap>
          {shelf.of}
        </Text>
      </div>
      {(hub.settings.classic ? shelf.steam : shelf.id === "kinds") && (
        <Chips
          value={tag}
          options={KINDS}
          change={(next) => {
            kind = next;
            setTag(next);
          }}
        />
      )}
      {!!shown.length && (
        <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: `repeat(${layout.new ? 3 : 2}, minmax(0, 1fr))`, gap: "9px" }}>
          {shown.map((game) => (
            <Tile key={game.objectId} game={game} here={here} open={() => open(game)} />
          ))}
        </Focusable>
      )}
      {problem && <Empty>{problem}</Empty>}
      {!all.length && !problem && <Empty>{working ? "Đang tải danh sách" : "Danh sách trống."}</Empty>}
      {(!!kept?.next || problem) && (
        <Bar2>
          <Button disabled={working} open={further}>
            {working ? "Đang tải thêm" : problem ? "Thử lại" : `Tải thêm trò chơi${kept?.total ? `, còn ${(kept.total - all.length).toLocaleString("vi-VN")}` : ""}`}
          </Button>
        </Bar2>
      )}
    </div>
  );
}

export function Discover({ go }: { go: Go }) {
  const [, again] = useState(0);
  const [working, setWorking] = useState(false);
  const top = useRef<HTMLDivElement>(null);
  const draw = () => again((count) => count + 1);
  const open = (game: Found) => go({ name: "game", key: meet(game) });
  const show = (next = "hot") => {
    whole = next;
    looked = undefined;
    kind = "0";
    draw();
    // another view starts on top, with the pad on its first button
    requestAnimationFrame(() => {
      top.current?.scrollIntoView({ block: "nearest" });
    });
  };
  const lists = hub.settings.classic ? SHELVES : NOW;
  const shelf = lists.find((one) => one.id === whole) ?? lists[0];
  const inside = !!looked || whole === "wished";
  useEffect(() => {
    if (!inside) return undefined;
    const leave = () => {
      show();
      return true;
    };
    pad.back = leave;
    return () => {
      if (pad.back === leave) pad.back = undefined;
    };
  }, [inside]);
  const search = async (text: string) => {
    setWorking(true);
    const answer = await findGames(text).catch((error) => ({ error: String(error) }));
    if (Array.isArray(answer)) {
      looked = { text, list: answer };
    } else say("Tìm game", explain(answer.error));
    setWorking(false);
  };
  const find = () => showModal(<Search start={looked?.text ?? ""} open={open} all={search} />);
  useHead([
    ...(hub.settings.classic ? [] : [{ icon: <LuSearch />, name: "Tìm game", open: find }]),
    { icon: <LuBookmark />, name: "Muốn chơi", open: () => show("wished") },
    { icon: <LuSettings2 />, name: "Nguồn tải và nơi lưu", open: () => go({ name: "sources" }) },
    { icon: <LuDownload />, name: "Tải xuống", open: () => go({ name: "downloads" }), badge: hub.downloads.filter((one) => !isOver(one)).length },
  ]);
  const here = inLibrary();
  const wished: Found[] = hub.settings.wished ?? [];
  const grid = (list: Found[]) => (
    <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: `repeat(${layout.new ? 3 : 2}, minmax(0, 1fr))`, gap: "9px" }}>
      {list.map((game) => (
        <Tile key={game.shop + game.objectId} game={game} here={here} open={() => open(game)} />
      ))}
    </Focusable>
  );
  return (
    <div ref={top} style={{ display: "flex", flexDirection: "column", gap: "var(--gh-gap)" }}>
      {!hub.settings.classic && !inside && !working && <Stage open={open} />}
      {(hub.settings.classic || inside || working) && <Press
        open={find}
        disabled={working}
        style={{ ...line, minHeight: "42px", padding: "6px 13px" }}
      >
        <LuSearch size={18} style={{ flex: "none" }} />
        <Text size={13} color={looked ? undefined : SUB}>
          {working ? "Đang tìm" : looked ? looked.text : "Tìm game trên Steam và nguồn tải"}
        </Text>
      </Press>}
      {!inside && (hub.settings.classic ? <Chips value={whole} options={SHELVES.map((one) => [one.id, one.name])} change={show} /> : <Tabs value={shelf.id} options={lists.map((one) => [one.id, one.name])} change={show} />)}
      {looked ? (
        <>
          <Head right={looked.list.length}>Kết quả</Head>
          {looked.list.length ? grid(looked.list) : <Empty>Không tìm thấy game phù hợp. Thử tên tiếng Anh ngắn hơn.</Empty>}
        </>
      ) : whole === "wished" ? (
        <>
          <Head right={wished.length}>Muốn chơi</Head>
          {wished.length ? grid(wished) : <Card><Text wrap>Chưa lưu game nào. Mở một game rồi chọn Muốn chơi để lưu vào đây.</Text></Card>}
        </>
      ) : (
        shelf && <Whole key={shelf.id} shelf={shelf} open={open} />
      )}
    </div>
  );
}
