import { orderByRarity } from "./evidence";
import { Focusable, Menu, MenuItem, ModalRoot, showContextMenu, showModal } from "@decky/ui";
import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { LuEyeOff, LuLock } from "react-icons/lu";

import { openDiagnosis } from "./diagnose";
import { Trials } from "./honours";
import { trials } from "./marks";
import { Badge, CUPS, CupIcon, CupRow, NAMES, ORDER, cupOf, dayOf, isLast, isRare, metalOf } from "./cups";
import { loadSupport, loadTrophies, state } from "./data";
import type { Milestone, Whole } from "./data";
import { ACCENT, Art, Button, Empty, Head, Meter, Press, usePageActs, SUB, Tabs, Text, grow, line } from "./kit";
import { PickGame } from "./pick";
import { GREEN } from "./shared";
import { CopyBox, TrackBox, trackFor } from "./track";
import { refreshSteam, steamTrophies } from "./steamtrophies";
import { Styles } from "./theme";
import { scanTrophies, learnTrophies } from "./trophies";
import type { GameTrophies, Trophy } from "./trophies";

/** The user's collection, and one game's part of it. What a page shows is the
 * game: pictures, metal and days. How any of it was read is for the settings. */

const DARK = "#0d1117";

export const share = (trophy: Trophy) =>
  typeof trophy.percent === "number" ? `${trophy.percent.toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%` : "";
const far = (one: Trophy) => (one.need ? (one.have ?? 0) / one.need : 0);
export const lately = (list: Trophy[]) =>
  list.filter((one) => one.unlock && !one.hub).sort((a, b) => (b.unlock?.atMs ?? 0) - (a.unlock?.atMs ?? 0));
export const partOf = (game: GameTrophies) => (game.complete ? game.unlocked / Math.max(1, game.total) : 0);

/** The achievement's own picture; without one its cup over the game's. */
export function Picture({ trophy, game, size }: { trophy: Trophy; game: { title: string; steam: number | null }; size: number | "100%" }) {
  const [broken, setBroken] = useState(false);
  const off = !trophy.unlock;
  const secret = trophy.hidden && off && !state.settings.spoilers;
  const cup = cupOf(trophy) ?? "bronze";
  const part = (of: number) => (size === "100%" ? `${Math.round(of * 100)}%` : Math.round(size * of));
  const radius = size === "100%" ? "inherit" : `${Math.round(size * 0.18)}px`;
  const rare = !off && isRare(trophy);
  return (
    <div
      style={{
        position: "relative",
        width: size,
        // inside a column its height is its width, whatever the picture is
        ...(size === "100%" ? { aspectRatio: "1" } : { height: size }),
        flex: "none",
        borderRadius: radius,
        overflow: "hidden",
        background: DARK,
        boxShadow: off ? "0 0 0 1px #2c343f" : rare ? `0 0 0 2px ${CUPS[cup]}, 0 0 16px -2px ${CUPS[cup]}99` : `0 0 0 1px ${CUPS[cup]}88`,
      }}
    >
      {secret ? null : trophy.icon && !broken ? (
        <img
          src={trophy.icon}
          loading="lazy"
          decoding="async"
          onError={() => setBroken(true)}
          style={{ position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover", filter: off ? "grayscale(1) brightness(.38)" : undefined }}
        />
      ) : (
        <>
          <Art title={game.title} steam={game.steam} shape="tall" style={{ position: "absolute", inset: 0, fontSize: 0, filter: off ? "grayscale(1) brightness(.35)" : "brightness(.5)" }} />
          {!off && (
            <div style={{ position: "absolute", inset: 0, display: "flex", alignItems: "center", justifyContent: "center" }}>
              <CupIcon cup={cup} size={part(0.58)} />
            </div>
          )}
        </>
      )}
      {off && (
        <div style={{ position: "absolute", inset: 0, display: "flex", alignItems: "center", justifyContent: "center", color: "#aab3c0" }}>
          {secret ? <LuEyeOff size={part(0.36)} /> : <LuLock size={part(0.34)} />}
        </div>
      )}
    </div>
  );
}

/** One of them, large. */
function Close({ trophy, game, closeModal }: { trophy: Trophy; game: { title: string; steam: number | null }; closeModal?: () => void }) {
  const off = !trophy.unlock;
  const secret = trophy.hidden && off && !state.settings.spoilers;
  const cup = cupOf(trophy);
  const date = trophy.unlock?.atMs ? new Date(trophy.unlock.atMs) : undefined;
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <Focusable onActivate={closeModal} onClick={closeModal} style={{ position: "relative", textAlign: "center", padding: "6px 0 2px" }}>
        <div style={{ display: "flex", justifyContent: "center", marginBottom: "14px" }}>
          <Picture trophy={trophy} game={game} size={132} />
        </div>
        <Text size={21} bold wrap>
          {secret ? "Thành tựu ẩn" : trophy.title}
        </Text>
        <div style={{ margin: "4px auto 14px", maxWidth: "420px" }}>
          <Text size={14} color="#c3c9d6" wrap>
            {secret ? "Tiếp tục chơi để khám phá." : trophy.description}
          </Text>
        </div>
        <div style={{ display: "flex", justifyContent: "center", gap: "18px",flexWrap:"wrap" }}>
          {cup && (
            <div>
              <div style={{ display: "flex", justifyContent: "center", height: "30px", alignItems: "center" }}>
                <CupIcon cup={cup} size={28} off={off} />
              </div>
              <Text size={12} color={off ? SUB : CUPS[cup]}>
                {NAMES[cup]}
              </Text>
            </div>
          )}
          {share(trophy) && (
            <div>
              <div style={{ height: "30px", lineHeight: "30px", fontSize: "20px", fontWeight: 700 }}>{share(trophy)}</div>
              <Text size={12} color={SUB}>
                người chơi đạt được
              </Text>
            </div>
          )}
          {off && (
            <div>
              <div style={{ height: "30px", lineHeight: "30px", fontSize: "20px", fontWeight: 700 }}>
                {(trophy.need ?? 0) > 1 ? `${Math.floor(far(trophy) * 100)}%` : <LuLock style={{ marginTop: "5px" }} />}
              </div>
              <Text size={12} color={SUB}>
                {(trophy.need ?? 0) > 1 ? `${Math.floor(trophy.have ?? 0)}/${Math.floor(trophy.need ?? 1)}` : "Chưa đạt"}
              </Text>
            </div>
          )}
        </div>
        {!off && (
          <div style={{ marginTop: "12px" }}>
            <Text size={13} color={GREEN} bold wrap>
              {date ? `Đạt lúc ${date.toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" })}, ngày ${date.toLocaleDateString("vi-VN", { day: "numeric", month: "numeric", year: "numeric" })}` : "Đã đạt"}
            </Text>
          </div>
        )}
        <div style={{ marginTop: "2px" }}>
          <Text size={12} color={SUB}>
            {game.title}
          </Text>
        </div>
      </Focusable>
    </ModalRoot>
  );
}

export const openTrophy = (trophy: Trophy, game: { title: string; steam: number | null }) => showModal(<Close trophy={trophy} game={game} />);

function Row({ trophy, game }: { trophy: Trophy; game: { title: string; steam: number | null } }) {
  const off = !trophy.unlock;
  const secret = trophy.hidden && off && !state.settings.spoilers;
  const cup = cupOf(trophy);
  const rare = !off && isRare(trophy);
  const color = cup ? CUPS[cup] : ACCENT;
  return (
    <Press
      className="gh-row gh-card"
      open={() => openTrophy(trophy, game)}
      style={{
        ...line,
        gap: "12px",
        padding: "10px 11px",
        borderRadius: "var(--gh-radius)",
        background: off ? "#10151c8c" : `linear-gradient(90deg, ${rare ? `${CUPS[cup!]}2e` : "#ffffff17"}, #ffffff0a)`,
        borderLeft: `3px solid ${off ? "transparent" : color}`,
      }}
    >
      <Picture trophy={trophy} game={game} size={54} />
      <div style={grow}>
        <div
          style={{
            fontSize: "14px",
            lineHeight: "18px",
            fontWeight: 700,
            color: off ? "#8d96a4" : "#fff",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
            overflow: "hidden",
          }}
        >
          {secret ? "Thành tựu ẩn" : trophy.title}
        </div>
        <div
          style={{
            fontSize: "11.5px",
            lineHeight: "15px",
            marginTop: "2px",
            color: off ? "#b1bbca" : "#b4bcc9",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
            overflow: "hidden",
          }}
        >
          {secret ? "Tiếp tục chơi để khám phá" : trophy.description}
        </div>
        {off && !secret && (trophy.need ?? 0) > 1 && (
          <div style={{ ...line, gap: "8px", marginTop: "6px" }}>
            <div style={grow}>
              <Meter part={far(trophy)} />
            </div>
            <span style={{ fontSize: "11px", color: "#b4bcc9", flex: "none" }}>
              {Math.floor(trophy.have ?? 0)}/{Math.floor(trophy.need ?? 1)}
            </span>
          </div>
        )}
      </div>
      <div style={{ flex: "none", width: "46px", display: "flex", flexDirection: "column", alignItems: "center", gap: "4px" }}>
        {cup && <CupIcon cup={cup} size={24} off={off} />}
        <span style={{ fontSize: "11px", lineHeight: "13px", fontWeight: off ? 400 : 700, color: off ? "#b1bbca" : "#e8ecf2" }}>
          {share(trophy)}
        </span>
      </div>
    </Press>
  );
}

/** Only its picture: many at once, as in a cabinet. */
function Tile({ trophy, game, reached }: { reached?:()=>void; trophy: Trophy; game: { title: string; steam: number | null } }) {
  return (
    <Press
      className="gh-row" reached={reached}
      open={() => openTrophy(trophy, game)}
      style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: "4px", padding: "3px 3px 5px" }}
    >
      <Picture trophy={trophy} game={game} size="100%" />
      <span style={{ fontSize: "11px", lineHeight: "13px", color: trophy.unlock ? "#e8ecf2" : "#68717e" }}>
        {share(trophy) || (trophy.unlock ? "Đã đạt" : "")}
      </span>
    </Press>
  );
}

/** Two in a row, with room for the picture. */
function Plate({ trophy, game }: { trophy: Trophy; game: { title: string; steam: number | null } }) {
  const off = !trophy.unlock;
  const secret = trophy.hidden && off && !state.settings.spoilers;
  const cup = cupOf(trophy);
  return (
    <Press
      className="gh-row gh-card"
      open={() => openTrophy(trophy, game)}
      style={{
        position: "relative",
        padding: "15px 9px 11px",
        borderRadius: "var(--gh-radius)",
        textAlign: "center",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        gap: "10px",
        background: off ? "#10151c99" : `linear-gradient(180deg, ${cup ? CUPS[cup] : "#ffffff"}30, #0f141ccc 62%)`,
      }}
    >
      <Picture trophy={trophy} game={game} size={82} />
      <div style={{ width: "100%" }}>
        <Text size={13} bold color={off ? "#8d96a4" : "#fff"}>
          {secret ? "Thành tựu ẩn" : trophy.title}
        </Text>
        <div style={{ display: "flex", justifyContent: "center", alignItems: "center", gap: "5px", marginTop: "4px" }}>
          {cup && <CupIcon cup={cup} size={16} off={off} />}
          <span style={{ fontSize: "11px", color: off ? "#b1bbca" : "#c3c9d6" }}>{share(trophy)}</span>
        </div>
      </div>
    </Press>
  );
}

type Layout = "tiles" | "list" | "poster";
let lastLayout: Layout = "tiles";
try {
  const value = localStorage.getItem("gh-trophy-layout");
  if (value === "list" || value === "poster") lastLayout = value;
} catch { /* session preference only */ }
export function Some({ list, game, layout }: { list: Trophy[]; game: { title: string; steam: number | null }; layout: Layout }) {
  const [selected, select] = useState("");
  const one = list.find(t => t.name === selected) ?? list[0];
  if (!one) return null;
  if (layout === "list") return <Focusable style={{ display: "flex", flexDirection: "column", gap: "7px" }}>{list.map(t => <Row key={t.name} trophy={t} game={game}/>)}</Focusable>;
  const hide = one.hidden && !one.unlock && !state.settings.spoilers;
  return <div className="gh-gallery">
    <Focusable flow-children="grid" style={{display:"grid",gridTemplateColumns:layout==="tiles"?"repeat(4,minmax(0,1fr))":"repeat(2,minmax(0,1fr))",gap:7}}>
      {list.map(t => layout === "tiles" ?
        <Tile key={t.name} trophy={t} game={game} reached={()=>select(t.name)}/> :
        <Plate key={t.name} trophy={t} game={game}/>)}
    </Focusable>
    {layout==="tiles" && <div className="gh-preview">
      <div style={{...line,justifyContent:"space-between"}}>
        <Text size={14} bold wrap>{hide?"Thành tựu ẩn":one.title}</Text>
        <span style={{flex:"none",color:ACCENT}}>{share(one)}</span>
      </div>
      <Text size={12} color={SUB} wrap>{hide?"Tiếp tục chơi để khám phá":one.description}</Text>
      {!hide && !one.unlock && !!one.need && one.need>1 && <><Meter part={Math.max(0,Math.min(1,far(one)))}/><Text>{one.have??0}/{one.need}</Text></>}
    </div>}
  </div>;
}

// ---- Game Hub's marks

function Mark({ mark, game, closeModal }: { mark: Milestone; game: string; closeModal?: () => void }) {
  const cup = metalOf(mark);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <Focusable onActivate={closeModal} onClick={closeModal} style={{ textAlign: "center" }}>
        <Badge mark={mark} size={140} style={{ margin: "0 auto 12px" }} />
        <Text size={21} bold>
          {mark.title}
        </Text>
        <Text size={14} color="#c3c9d6">
          {mark.description}
        </Text>
        <div style={{ height: "8px" }} />
        <Text size={13} color={mark.atMs === null ? SUB : CUPS[cup]}>
          {mark.atMs === null ? `${mark.have}/${mark.need}` : [NAMES[cup], dayOf(mark.atMs)].filter(Boolean).join(", ")}
        </Text>
        <Text size={12} color={SUB}>
          {game}
        </Text>
      </Focusable>
    </ModalRoot>
  );
}

function Marks({ game }: { game: Whole }) {
  const list = state.milestones[game.key] ?? [];
  if (!list.length) return null;
  const done = list.filter((one) => one.atMs !== null).length;
  return (
    <>
      <Head right={`${done}/${list.length}`}>Chặng đường</Head>
      <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "8px" }}>
        {list.map((mark) => (
          <Press
            key={mark.name}
            open={() => showModal(<Mark mark={mark} game={game.title} />)}
            style={{ padding: "11px 4px 9px", display: "flex", flexDirection: "column", alignItems: "center", gap: "7px", textAlign: "center" }}
          >
            <Badge mark={mark} />
            <div style={{ width: "100%" }}>
              <Text size={11} wrap bold color={mark.atMs === null ? "#8d96a4" : "#fff"}>
                {mark.title}
              </Text>
              <Text size={10} color={mark.atMs === null ? "#68717e" : CUPS[metalOf(mark)]}>
                {mark.atMs === null ? `${mark.have}/${mark.need}` : dayOf(mark.atMs) || "Đã đạt"}
              </Text>
            </div>
          </Press>
        ))}
      </Focusable>
    </>
  );
}

// ---- one game

/** Asked for once while the plugin runs. */
const learned = new Set<number>();

/** The wide picture on top, down to the page's own color. */
export function Hero({ title, steam, children, height = 104 }: { title: string; steam: number | null; children: ReactNode; height?: number }) {
  return (
    <div className="gh-card" style={{ position: "relative", minHeight: height, overflow: "hidden", display: "flex", flexDirection: "column", justifyContent: "flex-end", border: "1px solid var(--gh-line)" }}>
      <Art eager title={title} steam={steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: 0 }} />
      <div style={{ position: "absolute", inset: 0, background: "linear-gradient(180deg,#0b0f1540,#0b0f15d0 55%,#0b0f15f5 100%)" }} />
      <div style={{ position: "relative", padding: "11px 12px" }}>{children}</div>
    </div>
  );
}

type View = "done" | "left" | "doing" | "hidden" | "marks";
type Sort = "usual" | "old" | "rare" | "common" | "cup" | "near";
const SORTS: [Sort, string][] = [
  ["usual", "Mới nhất"],
  ["old", "Cũ nhất"],
  ["rare", "Hiếm nhất"],
  ["common", "Dễ nhất"],
  ["near", "Gần xong nhất"],
  ["cup", "Theo loại cúp"],
];
/** `list` comes in its usual order: what is equal stays in it. */
export function sortTrophies(list: Trophy[], sort: Sort): Trophy[] {
  const cup = (one: Trophy) => ORDER.indexOf(cupOf(one) ?? "bronze");
  const by: Partial<Record<Sort, (a: Trophy, b: Trophy) => number>> = {
    // a day nobody knows goes last both ways
    old: (a, b) => (a.unlock?.atMs || Infinity) - (b.unlock?.atMs || Infinity) || 0,
    common: (a, b) => (b.percent ?? -1) - (a.percent ?? -1),
    near: (a, b) => far(b) - far(a),
    cup: (a, b) => cup(a) - cup(b),
  };
  if (sort === "rare") return orderByRarity(list);
  return by[sort] ? [...list].sort(by[sort]) : list;
}
const LAYOUTS: Record<Layout, string> = { tiles: "Lưới", list: "Danh sách", poster: "Thẻ lớn" };
const NEXT: Record<Layout, Layout> = { tiles: "list", list: "poster", poster: "tiles" };

export function GameTrophiesPage({ game, all }: { game: Whole; /** Shown in place of all games' cups: the way to those. */ all?: () => void }) {
  const [view, setView] = useState<View>("done");
  const [layout, setLayout] = useState(lastLayout);
  const [sort, setSort] = useState<Sort>("usual");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const own = game.trophies;
  const steam = game.steam ?? own?.steam ?? null;
  const refresh = async () => {
    if (busy) return;
    setBusy(true);
    try {
      setMessage("Đang tải danh sách thành tựu…");
      const errors: string[] = [];
      if (steam) {
        const meta = await learnTrophies(own?.title ?? game.title, steam).catch(() => ({ error: "offline" }));
        if (meta?.error) errors.push("Chưa cập nhật được danh sách");
      }
      if (game.steams) {
        setMessage("Đang hỏi Steam…");
        const status = await refreshSteam(game.steams.appid);
        if (status) errors.push(status);
      }
      setMessage("Đang đọc file và save trên máy…");
      const result = await scanTrophies();
      if (result?.error) errors.push("Chưa đọc được dữ liệu trên máy");
      await Promise.all([loadTrophies(), loadSupport()]);
      setMessage(errors.join(". ") || "Đã quét xong.");
    } catch {
      setMessage("Quét bị gián đoạn. Hãy thử lại.");
    } finally {
      setBusy(false);
    }
  };
  usePageActs({
    x: [
      () =>
        showContextMenu(
          <Menu label="Tùy chọn">
            {SORTS.map(([name, label]) => (
              <MenuItem key={name} onSelected={() => setSort(name)}>
                {name === sort ? `✓ ${label}` : label}
              </MenuItem>
            ))}
            <MenuItem disabled={busy} onSelected={refresh}>
              Quét lại
            </MenuItem>
            <MenuItem onSelected={() => openDiagnosis(game)}>Kiểm tra toàn diện</MenuItem>
            {!game.steams && !state.epic[game.title] && <MenuItem onSelected={() => showModal(<PickGame title={game.title} />)}>Chọn lại game</MenuItem>}
          </Menu>,
        ),
      "Tùy chọn",
    ],
    y: [
      () => {
        lastLayout = NEXT[layout];
        setLayout(lastLayout);
        try {
          localStorage.setItem("gh-trophy-layout", lastLayout);
        } catch {
          // for this time only
        }
      },
      LAYOUTS[NEXT[layout]],
    ],
  });
  const rich = !!own?.complete && own.trophies.some((one) => one.percent !== undefined);
  useEffect(() => {
    if (steam && !rich && !learned.has(steam)) {
      learned.add(steam);
      setAsking(true);
      learnTrophies(own?.title ?? game.title, steam)
        .catch(() => undefined)
        .then(loadTrophies)
        .catch(()=>{learned.delete(steam);setMessage("Chưa tải được danh sách. Hãy quét lại.");})
        .finally(() => setAsking(false));
    }
    // Steam may know more since the last time
    if (game.steams) steamTrophies(game.steams.appid);
    else if (steam && !state.support[steam]) loadSupport();
  }, [steam]);
  const list = (own?.trophies ?? []).filter((one) => !one.own && !one.hub);
  const extra = (own?.trophies ?? []).filter((one) => !one.own && one.hub);
  const done = list
    .filter((one) => one.unlock)
    .sort((a, b) => Number(isLast(b)) - Number(isLast(a)) || (b.unlock?.atMs ?? 0) - (a.unlock?.atMs ?? 0));
  const left = list
    .filter((one) => !one.unlock && !one.hidden)
    .sort((a, b) => far(b) - far(a) || (b.percent ?? 0) - (a.percent ?? 0));
  const doing = left.filter((one) => (one.need ?? 0) > 1 && (one.have ?? 0) > 0 && far(one)<1).sort((a,b)=>far(b)-far(a));
  const hidden = list.filter((one) => !one.unlock && one.hidden).sort((a, b) => (b.percent ?? 0) - (a.percent ?? 0));
  const views: Record<View, Trophy[]> = { done, left, doing, hidden, marks: [] };
  const own_marks = trials(own);
  const marks = state.milestones[game.key]?.length || extra.length || own_marks.length;
  const options: [View, string][] = [
    ["done", `Đã đạt ${done.length}`],
    ["left", `Chưa đạt ${left.length}`],
    ...(doing.length ? [["doing", `Đang làm ${doing.length}`] as [View, string]] : []),
    ...(hidden.length ? [["hidden", `Ẩn ${hidden.length}`] as [View, string]] : []),
    ...(marks ? [["marks", "Dấu ấn"] as [View, string]] : []),
  ];
  // the chosen one may be gone after a scan
  const shown: View = options.some(([name]) => name === view) ? view : "done";
  const part = own?.complete ? own.unlocked / Math.max(1, own.total) : 0;
  const about = { title: game.title, steam };
  const asleep = !list.length && asking;
  const track = trackFor(game);
  return (
    <>
      <Hero title={game.title} steam={steam}>
        <div style={{ ...line, justifyContent: "space-between", alignItems: "flex-end", marginBottom: "7px" }}>
          <div style={grow}>
            <Text size={15} bold>
              {game.title}
            </Text>
            <Text size={12} color="#c3c9d6">
              {!own || !list.length ? "Chưa có danh sách" : own.complete ? `${own.unlocked} trên ${own.total}` : `${own.unlocked} đã đạt`}
            </Text>
          </div>
          {!!own?.complete && <span style={{ flex: "none", fontSize: "22px", lineHeight: "24px", fontWeight: 800 }}>{Math.floor(part * 100)}%</span>}
        </div>
        {!!own?.complete && <Meter part={part} color={part === 1 ? CUPS.platinum : ACCENT} />}
        {!!list.length && (
          <div style={{ marginTop: "9px" }}>
            <CupRow trophies={list} whole={!!own?.complete} size={18} />
          </div>
        )}
      </Hero>
      {/* until one was received, how it stands comes first */}
      {track?.mark !== "proven" && !game.steams && <TrackBox game={game} />}
      {!game.steams && <CopyBox game={game} />}
      {(busy || message) && (
        <Text size={12} wrap color={SUB}>
          {message}
        </Text>
      )}
      {!!doing.length && shown!=="doing" && <Button open={()=>{setSort("near");setView("doing")}}>Gần đạt · {doing[0].title} · {doing[0].have}/{doing[0].need} · {Math.floor(far(doing[0])*100)}%</Button>}
      {shown==="doing"&&!!doing.length&&<Text size={12} wrap color={SUB}>Còn {Math.ceil(doing[0].need!-doing[0].have!)} cho {doing[0].title} · {doing.length} mục đang có tiến độ</Text>}
      <Tabs value={shown} change={setView} options={options} />
      {asleep ? (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(4, minmax(0,1fr))", gap: "7px" }}>
          {Array.from({ length: 8 }, (_, n) => (
            <div key={n} className="gh-wait" style={{ aspectRatio: "1" }} />
          ))}
        </div>
      ) : shown === "marks" ? (
        <>
          <Trials list={own_marks} />
          <Marks game={game} />
          <Some layout={layout} game={about} list={extra} />
        </>
      ) : (
        <Some layout={layout} list={sortTrophies(views[shown], sort)} game={about} />
      )}
      {!asleep && shown === "done" && !done.length && <Empty>{list.length ? "Chưa tìm thấy thành tựu nào đã đạt." : "Chưa có danh sách thành tựu cho game này."}</Empty>}
      {shown === "left" && !left.length && !!list.length && <Empty>{hidden.length ? "Chỉ còn thành tựu ẩn." : "Đã đạt hết."}</Empty>}
      {track?.mark === "proven" && !game.steams && <TrackBox game={game} />}
      {all && <Button open={all}>Xem cúp của tất cả game</Button>}
    </>
  );
}
