import { useEffect, useState } from "react";
import { LuFlame, LuTrophy } from "react-icons/lu";

import { Chart, HoursChart, longHours, monthsOf } from "./chart";
import { games, state } from "./data";
import { ask } from "./install";
import { ACCENT, AMBER, Card, Empty, Head, List, ListRow, Meter, SUB, Tabs, Text, line } from "./kit";
import { Numbers, Shares, Small } from "./parts";
import type { Go } from "./parts";
import { brief, day, long } from "./play";
import type { Part, Summary } from "./play";
import { size } from "./shared";

const DAY = 86_400_000;
const nameOf = (date: Date) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
const WEEKS = 26;

/** Half a year, a square a day and a column a week, as deep as the hours. */
function Calendar({ days }: { days: Part[] }) {
  const of = new Map(days.map((one) => [one.name, one.playedMs]));
  const today = new Date();
  today.setHours(12, 0, 0, 0);
  // Monday on top
  const first = new Date(today.getTime() - ((WEEKS - 1) * 7 + ((today.getDay() + 6) % 7)) * DAY);
  const depth = (ms: number) => (ms >= 4 * 3600000 ? 1 : ms >= 2 * 3600000 ? 0.75 : ms >= 3600000 ? 0.5 : 0.3);
  const months: [number, string][] = [];
  const cells = Array.from({ length: WEEKS * 7 }, (_, at) => {
    const date = new Date(first.getTime() + at * DAY);
    if (date.getDate() <= 7 && at % 7 === 0) months.push([at / 7, `Th ${date.getMonth() + 1}`]);
    const ms = of.get(nameOf(date)) ?? 0;
    return (
      <div key={at} style={{ aspectRatio: "1", borderRadius: "2px", position: "relative", overflow: "hidden", background: date > today ? "transparent" : "#ffffff17" }}>
        {ms > 0 && <div style={{ position: "absolute", inset: 0, background: ACCENT, opacity: depth(ms) }} />}
      </div>
    );
  });
  return (
    <div>
      <div style={{ display: "grid", gridAutoFlow: "column", gridTemplateRows: "repeat(7, auto)", gridTemplateColumns: `repeat(${WEEKS}, minmax(0, 1fr))`, gap: "2px" }}>{cells}</div>
      <div style={{ position: "relative", height: "15px", marginTop: "4px", fontSize: "11px", color: SUB }}>
        {months.map(([week, name]) => (
          <span key={week} style={{ position: "absolute", left: `${(week / WEEKS) * 100}%`, whiteSpace: "nowrap" }}>
            {week < WEEKS - 2 ? name : ""}
          </span>
        ))}
      </div>
    </div>
  );
}

function Most({ summary, go }: { summary: Summary; go: Go }) {
  const most = [...summary.games].sort((a, b) => b.totalMs - a.totalMs).slice(0, 8);
  return (
    <>
      <Head>Chơi nhiều nhất</Head>
      <List>
        {most.map((game) => {
          const whole = games().find((one) => one.play?.title === game.title);
          return (
            <ListRow
              key={game.title}
              left={<Small title={game.title} steam={game.steam ?? whole?.steam ?? null} />}
              title={game.title}
              text={<Meter part={game.totalMs / most[0].totalMs} />}
              right={<span style={{ fontSize: "12px", flex: "none" }}>{brief(game.totalMs)}</span>}
              open={whole ? () => go({ name: "game", key: whole.key }) : undefined}
            />
          );
        })}
      </List>
    </>
  );
}

const SYSTEMS: Record<string, string> = { linux: "Bazzite", windows: "Windows" };

interface Weight {
  title: string;
  steam: number | null;
  bytes: number;
  key?: string;
}
/** How much every game here takes, measured one after the other. */
function Disk({ go }: { go: Go }) {
  const [list, setList] = useState<Weight[]>([]);
  const [left, setLeft] = useState(1);
  const [roots, setRoots] = useState<{ path: string; free: number | null }[]>([]);
  useEffect(() => {
    let gone = false;
    const add = (one: Weight) => !gone && setList((now) => [...now, one].sort((a, b) => b.bytes - a.bytes));
    void (async () => {
      for (const game of games()) {
        if (!game.steams || !game.installed) continue;
        const bytes = Number((window as any).appStore?.GetAppOverviewByAppID?.(game.steams.appid)?.size_on_disk ?? 0);
        if (bytes) add({ title: game.title, steam: game.steam, bytes, key: game.key });
      }
      const here = await ask("places", {}).catch(() => undefined);
      if (gone) return;
      setRoots(here?.roots ?? []);
      const own: { title: string; path: string; steam?: number | null }[] = here?.games ?? [];
      setLeft(own.length);
      for (const [at, one] of own.entries()) {
        const answer = await ask("size", { path: one.path }).catch(() => undefined);
        if (gone) return;
        if (answer?.size) add({ title: one.title, steam: one.steam ?? null, bytes: answer.size, key: games().find((game) => game.title === one.title)?.key });
        setLeft(own.length - at - 1);
      }
    })();
    return () => void (gone = true);
  }, []);
  const most = Math.max(1, ...list.map((one) => one.bytes));
  return (
    <>
      <Numbers list={[[size(list.reduce((sum, one) => sum + one.bytes, 0)), `${list.length} game`], ...roots.slice(0, 2).map((one): [string, string] => [size(one.free ?? 0), `Trống, ${one.path.split("/").pop() || one.path}`])]} />
      {left > 0 && <Empty>Đang đo dung lượng{left > 1 ? `, còn ${left} game` : ""}</Empty>}
      {!left && !list.length && <Empty>Chưa có game nào cài trên máy này.</Empty>}
      {!!list.length && (
        <List>
          {list.map((one) => (
            <ListRow
              key={one.title}
              left={<Small title={one.title} steam={one.steam} />}
              title={one.title}
              text={<Meter part={one.bytes / most} />}
              right={<span style={{ fontSize: "12px", flex: "none" }}>{size(one.bytes)}</span>}
              open={one.key ? () => go({ name: "game", key: one.key! }) : undefined}
            />
          ))}
        </List>
      )}
    </>
  );
}

type Tab = "now" | "year" | "devices" | "disk";
/** What was played and reached on one day. */
function OneDay({ back, go }: { back: number; go: Go }) {
  const from = new Date();
  from.setHours(0, 0, 0, 0);
  from.setDate(from.getDate() - back);
  const to = new Date(from);
  to.setDate(to.getDate() + 1);
  const within = (ms?: number) => !!ms && ms >= from.getTime() && ms < to.getTime();
  const played = new Map<string, number>();
  for (const one of state.timeline.entries ?? []) if (one.kind === "played" && within(one.startedMs)) played.set(one.title, (played.get(one.title) ?? 0) + one.playedMs);
  const cups = state.trophies.flatMap((game) => game.trophies.filter((one) => one.unlock && !one.own && !one.hub && within(one.unlock.atMs)).map((one) => ({ game, one })));
  if (!played.size && !cups.length) return null;
  return (
    <>
      <Head>{day(from.getTime())}</Head>
      <List>
        {[...played].sort((a, b) => b[1] - a[1]).slice(0, 5).map(([title, ms]) => {
          const game = games().find((one) => one.title === title);
          return <ListRow key={title} left={<Small title={title} steam={game?.steam ?? null} />} title={title} text={long(ms)} open={game ? () => go({ name: "game", key: game.key }) : undefined} />;
        })}
        {cups.slice(0, 5).map(({ game, one }) => (
          <ListRow key={game.key + one.name} left={<LuTrophy size={19} color={AMBER} style={{ flex: "none" }} />} title={one.title} text={game.title} />
        ))}
      </List>
    </>
  );
}

export function Stats({ go }: { go: Go }) {
  const [tab, setTab] = useState<Tab>("now");
  const { summary } = state.timeline;
  const tabs = (
    <Tabs
      value={tab}
      change={setTab}
      options={[
        ["now", "Gần đây"],
        ["year", "Cả năm"],
        ["devices", "Theo máy"],
        ["disk", "Dung lượng"],
      ]}
    />
  );
  if (tab === "disk") return <>{tabs}<Disk go={go} /></>;
  if (!summary?.games.length) {
    return (
      <>
        {tabs}
        <Empty>Chưa có số liệu. Giờ chơi được ghi lại tự động khi bạn chơi game.</Empty>
      </>
    );
  }
  const { streak = 0, longest = 0, best } = summary;
  return (
    <>
      {tabs}
      {tab === "now" && (
        <>
          <Numbers
            list={[
              [brief(summary.todayMs), "Hôm nay"],
              [brief(summary.weekMs), "Tuần này"],
              [brief(summary.monthMs), "Tháng này"],
            ]}
          />
          <HoursChart calendar={summary.calendar ?? []} months={summary.months ?? []} day={(back) => <OneDay back={back} go={go} />} />
          {longest > 0 && (
            <Card style={line}>
              <LuFlame size={22} color={streak ? AMBER : SUB} style={{ flex: "none" }} />
              <div style={{ minWidth: 0 }}>
                <Text bold>{streak ? `${streak} ngày liên tiếp` : "Chưa có chuỗi ngày nào đang chạy"}</Text>
                <Text size={12} color={SUB}>
                  Dài nhất {longest} ngày
                </Text>
              </div>
            </Card>
          )}
          <Most summary={summary} go={go} />
        </>
      )}
      {tab === "year" && (
        <>
          <Numbers
            list={[
              [brief(summary.yearMs ?? 0), "Năm nay"],
              [String(summary.sessions), "Phiên chơi"],
              [brief(summary.averageMs), "Mỗi phiên"],
            ]}
          />
          {!!summary.months?.length && (
            <Chart title={longHours(monthsOf(summary.months).reduce((s,b)=>s+b.value,0))}
              span="Theo tháng" unit="Thời gian chơi mỗi tháng · giờ"
              bars={monthsOf(summary.months)} say={longHours} short="h" />
          )}
          {summary.calendar && (
            <>
              <Head>Lịch chơi 6 tháng qua</Head>
              <Card>
                <Calendar days={summary.calendar} />
                <div style={{ display: "flex", alignItems: "center", gap: "5px", margin: "7px 0 5px", fontSize: "11px", color: SUB }}>
                  Ít
                  {[0, 0.3, 0.5, 0.75, 1].map((depth) => (
                    <span key={depth} style={{ width: "10px", height: "10px", borderRadius: "2px", background: depth ? ACCENT : "#ffffff17", opacity: depth || 1 }} />
                  ))}
                  Nhiều, từ 4 giờ một ngày
                </div>
                {best && (
                  <Text size={12} color={SUB} wrap>
                    Nhiều nhất: {day(new Date(`${best.name}T12:00`).getTime())}, {long(best.playedMs)}
                  </Text>
                )}
              </Card>
            </>
          )}
        </>
      )}
      {tab === "devices" && (
        <>
          <Numbers list={[[brief(summary.totalMs), "Tổng cộng"], [String(summary.devices.length), "Máy"]]} />
          <Head>Theo máy</Head>
          <Shares list={summary.devices} />
          {(summary.systems?.length ?? 0) > 1 && (
            <>
              <Head>Theo hệ điều hành</Head>
              <Shares list={summary.systems!.map((one) => ({ ...one, name: SYSTEMS[one.name] ?? one.name }))} />
            </>
          )}
          <Text size={12} color={SUB} wrap>
            Tổng cộng gồm cả giờ Steam đã ghi trước khi cài Game Hub. Biểu đồ ngày và tháng tính từ khi cài Game Hub.
          </Text>
        </>
      )}
    </>
  );
}
