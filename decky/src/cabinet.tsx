import { Focusable, Menu, MenuItem, showContextMenu } from "@decky/ui";
import { useEffect, useState } from "react";
import { LuChevronRight, LuEyeOff, LuFilter, LuGem, LuTrophy } from "react-icons/lu";

import { Picture, lately, openTrophy, partOf, share } from "./achieve";
import { Chart } from "./chart";
import { CUPS, CupIcon, NAMES, ORDER, cupOf, isRare } from "./cups";
import type { Cup } from "./cups";
import { games, level, state } from "./data";
import { Spotlight } from "./highlight";
import { ACCENT, Art, Bar2, Button, Empty, Head, List, ListRow, Meter, Press, SUB, Tabs, Text, grow, layout, line, useHead, usePageActs } from "./kit";
import { isWhole } from "./marks";
import type { Go } from "./parts";
import { Icon, Item, Line, Pill, Row, T, Thumb } from "./panel";
import { Profile } from "./profile";
import { ScanButton, ScanLine } from "./scan";
import { AMBER } from "./shared";
import { reads } from "./support";
import type { GameTrophies, Trophy } from "./trophies";

/** All that was reached, of every game. */

/** As a player's page in a store: the game, how far, and the last ones. */
function GameCard({ game, open }: { game: GameTrophies; open: () => void }) {
  const part = partOf(game);
  const whole = part === 1;
  const last = lately(game.trophies).slice(0, 5);
  const more = game.unlocked - last.length;
  return (
    <Press
      open={open}
      style={{ position: "relative", overflow: "hidden", padding: "11px", borderRadius: "var(--gh-radius)", ...(whole ? { borderColor: `${CUPS.platinum}aa` } : {}) }}
    >
      <Art title={game.title} steam={game.steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: 0, opacity: 0.42 }} />
      <div style={{ position: "absolute", inset: 0, background: "linear-gradient(90deg,#0d1218f2 20%,#0d1218a8)" }} />
      <div style={{ position: "relative", ...line, gap: "12px" }}>
        <Art title={game.title} steam={game.steam} shape="tall" style={{ width: "58px", height: "87px", borderRadius: "8px", boxShadow: "0 4px 12px #0009" }} />
        <div style={grow}>
          <div style={{ ...line, justifyContent: "space-between" }}>
            <Text size={14} bold>
              {game.title}
            </Text>
            {whole && <CupIcon cup="platinum" size={22} />}
          </div>
          <div style={{ ...line, justifyContent: "space-between", margin: "3px 0 5px" }}>
            <Text size={11} color="#b4bcc9">
              {game.complete ? `${game.unlocked}/${game.total}` : `${game.unlocked} đã đạt`}
            </Text>
            {game.complete && <span style={{ fontSize: "12px", fontWeight: 700 }}>{Math.floor(part * 100)}%</span>}
          </div>
          {game.complete && <Meter part={part} color={whole ? CUPS.platinum : ACCENT} />}
          <div style={{ display: "flex", flexWrap: "wrap", overflow: "hidden", gap: "5px", marginTop: "7px", height: "32px", padding: "2px" }}>
            {last.map((one) => (
              <Picture key={one.name} trophy={one} game={game} size={28} />
            ))}
            {more > 0 && (
              <span style={{ width: "28px", height: "28px", borderRadius: "5px", background: "#ffffff1a", fontSize: "11px", lineHeight: "28px", textAlign: "center", color: "#c3c9d6" }}>
                +{more}
              </span>
            )}
          </div>
        </div>
      </div>
    </Press>
  );
}

const WEEK = 7 * 86_400_000;

/** What came in lately, week by week: the last bar is this week. */
function Weeks({ times }: { times: number[] }) {
  const today = new Date();
  today.setHours(24, 0, 0, 0);
  const end = today.getTime();
  const short = (ms: number) => `${new Date(ms).getDate()}/${new Date(ms).getMonth() + 1}`;
  const bars = Array.from({ length: 8 }, (_, n) => {
    const [from, to] = [end - (8 - n) * WEEK, end - (7 - n) * WEEK];
    return { label: n % 2 ? short(to - 1) : "", value: times.filter((at) => at >= from && at < to).length, full: n === 7 ? "7 ngày gần nhất" : `${short(from)} đến ${short(to - 1)}` };
  });
  const all = bars.reduce((sum, one) => sum + one.value, 0);
  return <Chart title={`${all} thành tựu`} span="8 tuần gần nhất" unit="Thành tựu mỗi tuần" bars={bars} say={(value) => `${value} thành tựu`} short="" height={78} />;
}

/** One reached lately, in a line of its own. */
function LatestRow({ trophy, game }: { trophy: Trophy; game: GameTrophies }) {
  const cup = cupOf(trophy);
  return (
    <Press className="gh-row" open={() => openTrophy(trophy, game)} style={{ ...line, gap: "13px", padding: "10px 11px", alignItems: "flex-start" }}>
      <Picture trophy={trophy} game={game} size={46} />
      <div style={grow}>
        <Text size={15} bold>
          {trophy.title}
        </Text>
        <Text size={12.5} color={SUB}>
          {game.title}
        </Text>
        <Text size={12.5} color={cup ? CUPS[cup] : SUB}>
          {[cup && NAMES[cup], share(trophy)].filter(Boolean).join(" · ")}
        </Text>
      </div>
    </Press>
  );
}

/** Another game on top each time the page opens, never the last one again. */
let onTop = "";
const topOf = (all: GameTrophies[]): GameTrophies | undefined => {
  const some = all.filter((game) => game.unlocked > 0);
  const list = some.length ? some : all;
  const fresh = list.filter((game) => game.key !== onTop);
  const one = (fresh.length ? fresh : list)[Math.floor(Math.random() * (fresh.length || list.length))];
  if (one) onTop = one.key;
  return one;
};

type Way = "recent" | "near" | "name" | "whole";
const SORTS: [Way, string][] = [
  ["recent", "Mới chơi"],
  ["near", "Gần xong"],
  ["whole", "Trọn bộ"],
  ["name", "Tên"],
];
let sorted: Way = "recent";
let shownPart: "games" | "latest" | "rare" = "games";
export function Trophies({ go }: { go: Go }) {
  const [sort, setSort] = useState(sorted);
  const [part, setPart] = useState(shownPart);
  const all = state.trophies.filter((game) => game.trophies.some((one) => !one.own && !one.hub));
  const mine = all.flatMap((game) => game.trophies.filter((one) => one.unlock && !one.own && !one.hub).map((trophy) => ({ game, trophy })));
  const count = (cup: Cup) => mine.filter((one) => cupOf(one.trophy) === cup).length;
  const latest = mine
    .filter((one) => one.trophy.unlock?.atMs)
    .sort((a, b) => (b.trophy.unlock?.atMs ?? 0) - (a.trophy.unlock?.atMs ?? 0))
    .slice(0, layout.new ? 20 : 5);
  const rarest = mine
    .filter((one) => typeof one.trophy.percent === "number" && one.trophy.percent > 0)
    .sort((a, b) => a.trophy.percent! - b.trophy.percent!)
    .slice(0, layout.new ? 20 : 5);
  const unread = games().filter((game) => game.installed && reads(game, state.support) === "no");
  const time = (game: GameTrophies) => lately(game.trophies)[0]?.unlock?.atMs ?? 0;
  const list = all
    .filter((game) => (sort === "whole" ? isWhole(game) : sort === "near" ? partOf(game) > 0 && partOf(game) < 1 : true))
    .sort((a, b) => {
      if (sort === "name") return a.title.localeCompare(b.title, "vi", { numeric: true });
      if (sort === "near") return partOf(b) - partOf(a) || b.unlocked - a.unlocked;
      return time(b) - time(a) || b.unlocked - a.unlocked;
    });
  const [shown, setShown] = useState(12);
  const arrange = (value: Way) => {
    sorted = value;
    setSort(value);
    setShown(12);
  };
  const open = (own: GameTrophies) => {
    const game = games().find((one) => one.trophies?.key === own.key);
    if (game) go({ name: "game-trophies", key: game.key });
  };
  usePageActs({
    x: [() => go({ name: "trophy-tools" }), "Nguồn đọc và sao lưu"],
    y: [() => go({ name: "marks" }), "Dấu ấn"],
  });
  useHead([
    {
      icon: <LuFilter />,
      name: "Lọc và công cụ",
      open: () =>
        showContextMenu(
          <Menu label="Thành tựu">
            {SORTS.map(([name, label]) => (
              <MenuItem key={name} onSelected={() => arrange(name)}>
                {name === sort ? "✓ " : ""}Xếp: {label}
              </MenuItem>
            ))}
            <MenuItem onSelected={() => go({ name: "reads" })}>Game nào đọc được thành tựu</MenuItem>
            <MenuItem onSelected={() => go({ name: "trophy-tools" })}>Nguồn đọc và sao lưu</MenuItem>
          </Menu>,
        ),
    },
  ]);
  const [front, setFront] = useState<GameTrophies>();
  useEffect(() => {
    if (!front && all.length) setFront(topOf(all));
  }, [all.length]);
  const row = (some: typeof mine) => (
    <Focusable flow-children="horizontal" className="gh-strip" style={{ gap: "7px" }}>
      {some.map(({ game, trophy }) => (
        <Press
          key={`${game.key}/${trophy.name}`}
          className="gh-row"
          open={() => openTrophy(trophy, game)}
          style={{ width: "calc((100% - 21px) / 4)", flex: "none", padding: "3px 3px 5px", textAlign: "center" }}
        >
          <Picture trophy={trophy} game={game} size="100%" />
          <div style={{ height: "5px" }} />
          <Text size={11}>{trophy.title}</Text>
          <Text size={11} color={isRare(trophy) ? AMBER : SUB}>
            {share(trophy)}
          </Text>
        </Press>
      ))}
    </Focusable>
  );
  if (layout.new) {
    const arrow = <LuChevronRight size={14} color="#a7b0bf" style={{ flex: "none" }} />;
    const { level: at } = level();
    return (
      <>
        <Row gap={10} style={{ height: "40px", padding: "0 2px" }}>
          <T size={30} bold={700} style={{ flex: "none", lineHeight: "36px" }}>{mine.length.toLocaleString("vi-VN")}</T>
          <div style={{ flex: 1, minWidth: 0 }}>
            <T size={12} bold>cúp đã mở</T>
            <T size={10.5} color={SUB}>Cấp {at}</T>
          </div>
          {ORDER.map((cup) => (
            <div key={cup} style={{ width: "25px", flex: "none", display: "flex", flexDirection: "column", alignItems: "center" }}>
              <Icon size={16} color={CUPS[cup]}><LuTrophy /></Icon>
              <T size={11} bold>{count(cup)}</T>
            </div>
          ))}
        </Row>
        <div className="gh-stick" style={{ margin: "0 -12px" }}>
          <Tabs value={part} change={(next) => { shownPart = next; setPart(next); }} options={[["games", `Game ${all.length}`], ["latest", "Mới mở"], ["rare", "Hiếm nhất"]]} />
        </div>
        <ScanLine />
        {!all.length && <Empty>Chưa có cúp nào. Quét để kiểm tra các game trên máy.</Empty>}
        {part === "games" && list.slice(0, shown).map((game) => (
          <Item key={game.key} keyed={game.key} high={48} open={() => open(game)} left={<Thumb title={game.title} steam={game.steam} w={30} h={38} />} title={game.title} text={game.complete ? `${game.unlocked}/${game.total} cúp` : `${game.unlocked} cúp`} right={game.complete ? (
            <Row gap={8} style={{ flex: "none" }}>
              <Line part={partOf(game)} color={isWhole(game) ? CUPS.platinum : undefined} style={{ width: "54px" }} />
              <T size={11} bold style={{ width: "30px", textAlign: "right" }}>{Math.floor(partOf(game) * 100)}%</T>
            </Row>
          ) : arrow} />
        ))}
        {part === "games" && list.length > shown && <Pill open={() => setShown(shown + 12)}>Xem thêm {list.length - shown} game</Pill>}
        {part !== "games" && (part === "latest" ? latest : rarest).map(({ game, trophy }) => {
          const cup = cupOf(trophy);
          return <Item key={`${game.key}/${trophy.name}`} high={50} open={() => openTrophy(trophy, game)} left={<Picture trophy={trophy} game={game} size={34} />} title={trophy.title} text={game.title} right={<T size={11} bold color={cup ? CUPS[cup] : SUB} style={{ flex: "none" }}>{share(trophy)}</T>} />;
        })}
        {part !== "games" && !(part === "latest" ? latest : rarest).length && <Empty>Chưa có cúp nào ở đây.</Empty>}
        <Item left={<Icon color={AMBER}><LuGem /></Icon>} title="Dấu ấn" text="Thử thách trên toàn bộ sưu tập" right={arrow} open={() => go({ name: "marks" })} />
        {unread.length > 0 && <Item left={<Icon color={AMBER}><LuEyeOff /></Icon>} title={`${unread.length} game chưa đọc được cúp`} text={unread.slice(0, 3).map((game) => game.title).join(", ")} right={arrow} open={() => go({ name: "reads" })} />}
        <div className="gh-z"><ScanButton /></div>
      </>
    );
  }
  return (
    <>
      <div className="gh-card" style={{ position: "relative", overflow: "hidden", background: "var(--gh-raise)" }}>
        {front && (
          <Art key={front.key} title={front.title} steam={front.steam} shape="wide" style={{ position: "absolute", right: 0, top: 0, width: "72%", height: "96px", fontSize: 0, opacity: 0.5, WebkitMaskImage: "linear-gradient(90deg,transparent,#000 85%),linear-gradient(180deg,#000 30%,transparent)", WebkitMaskComposite: "source-in" }} />
        )}
        <div style={{ position: "relative", padding: "13px 14px 14px" }}>
          <div style={{ fontSize: "30px", lineHeight: "36px", fontWeight: 600 }}>{mine.length.toLocaleString("vi-VN")}</div>
          <div style={{ marginTop: "7px" }}>
            <Text size={13.5} color="#c3cad5">
              Tổng thành tựu đã mở khóa
            </Text>
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(4, minmax(0, 1fr))", gap: "4px", marginTop: "13px" }}>
            {ORDER.map((cup) => (
              <div key={cup} style={{ display: "flex", flexDirection: "column", alignItems: "center", minWidth: 0 }}>
                <CupIcon cup={cup} size={36} />
                <div style={{ fontSize: "17px", lineHeight: "23px", fontWeight: 600, marginTop: "7px" }}>{count(cup)}</div>
                <Text size={12.5} color={SUB}>
                  {NAMES[cup]}
                </Text>
              </div>
            ))}
          </div>
        </div>
      </div>
      <Bar2>
        <ScanButton />
        <Button icon={<LuGem />} open={() => go({ name: "marks" })}>
          Dấu ấn
        </Button>
      </Bar2>
      <ScanLine />
      {!all.length && <Empty>Chưa có thành tựu nào. Chọn Quét toàn bộ để kiểm tra các game trên máy.</Empty>}
      <Spotlight />
      {latest.length > 0 && (
        <>
          <Head>Mở khóa gần đây</Head>
          <List>
            {latest.map(({ game, trophy }) => (
              <LatestRow key={`${game.key}/${trophy.name}`} game={game} trophy={trophy} />
            ))}
          </List>
          <Profile plain />
          <Weeks times={mine.map((one) => one.trophy.unlock?.atMs ?? 0).filter(Boolean)} />
        </>
      )}
      {rarest.length > 0 && (
        <>
          <Head>Hiếm nhất</Head>
          {row(rarest)}
        </>
      )}
      {unread.length > 0 && (
        <List>
          <ListRow left={<LuEyeOff color={AMBER} size={18} />} title={`${unread.length} game chưa đọc được thành tựu`} text={unread.slice(0, 3).map((game) => game.title).join(", ")} open={() => go({ name: "reads" })} />
        </List>
      )}
      {all.length > 0 && (
        <>
          <Head right={list.length}>Theo game</Head>
          <Tabs
            value={sort}
            change={arrange}
            options={SORTS}
          />
          {!list.length && <Empty>Chưa có game nào trong nhóm này.</Empty>}
          <Focusable style={{ display: "flex", flexDirection: "column", gap: "7px" }}>
            {list.slice(0, shown).map((game) => (
              <GameCard key={game.key} game={game} open={() => open(game)} />
            ))}
          </Focusable>
          {list.length > shown && <Button open={() => setShown(shown + 12)}>Xem thêm {list.length - shown} game</Button>}
        </>
      )}
    </>
  );
}
