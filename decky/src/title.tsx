import {openPerformance} from "./performance";
import { Focusable, Menu, MenuItem, ModalRoot, Navigation, showContextMenu, showModal } from "@decky/ui";
import { verifyGame } from "./session";
import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { LuChevronRight, LuMonitorUp, LuBookmark, LuClock, LuCloud, LuDownload, LuFolder, LuFolderOpen, LuGamepad2, LuHardDrive, LuLibrary, LuListTree, LuMoreHorizontal, LuPackage, LuPencil, LuPlay, LuPlus, LuSettings, LuStar, LuStethoscope, LuTrophy } from "react-icons/lu";

import { callable } from "./calls";
import { isOver, change, games, loadDownloads, loadOwned, loadTrophies, state, storeOf } from "./data";
import type { Whole } from "./data";
import { openDiagnosis } from "./diagnose";
import { openAt } from "./folders";
import { chooseProgram, toSteam } from "./game";
import { ask, changeExe, install } from "./install";
import { ACCENT, AMBER, Art, BLUE, Button, GREEN, List, Meter, Nav, Press, SUB, Text, grow, line, useHead } from "./kit";
import { graphicsOn } from "./graphics";
import { isPinned } from "./library";
import { Facts, profileOf, saveShort } from "./modern";
import { Act, Acts, Behind, Icon, Item, PadRow, Row, T } from "./panel";
import { shortcutExe } from "./live";
import { NoteModal, SetsModal, Shares, daysAgo, hoursOf, isNow, openSave, pin, platformOf, saveWords, start, starts, toggled } from "./parts";
import type { Go } from "./parts";
import { PickGame } from "./pick";
import { removeGame } from "./remove";
import { openRuntimes } from "./runtimes";
import { day } from "./play";
import { ago, say, size } from "./shared";
import { isWished, wish } from "./store";
import { MarkSign, cupsOf, reads, supportOf } from "./support";
import { trackFor } from "./track";
import { Styles } from "./theme";
import { learnTrophies } from "./trophies";
import { GameViet } from "./viet";

/** One page for a game, wherever it was opened from: the library, the store
 * or a download. What stands first is the one thing to do next. */

const there = callable<[program: string], "yes" | "no" | "drive">("program_there");
/** What was seen of a game's file, for coming back to its page. */
const seen = new Map<string, "yes" | "no" | "drive">();

function Quick({ icon, name, open, off }: { icon: ReactNode; name: string; open: () => void; off?: boolean }) {
  return (
    <Press open={open} disabled={off} style={{ minHeight: "66px", padding: "9px 6px", display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: "7px", textAlign: "center" }}>
      <span style={{ display: "flex", flex: "none", fontSize: "21px", color: ACCENT }}>{icon}</span>
      <Text size={13} wrap>
        {name}
      </Text>
    </Press>
  );
}

function Fact({ icon, value, color }: { icon: ReactNode; value: string; color?: string }) {
  return (
    <span style={{ display: "inline-flex", alignItems: "center", gap: "5px", fontSize: "12px", color: color ?? "#dfe5ee", whiteSpace: "nowrap" }}>
      <span style={{ display: "flex", color: color ?? "var(--gh-accent2)" }}>{icon}</span>
      {value}
    </span>
  );
}

const findProgram = callable<[program: string], { found?: string[] }>("find_program");

export function GamePage({ game, go, back }: { game: Whole; go: Go; back: () => void }) {
  const [file, setFile] = useState(seen.get(game.key));
  const [exe, setExe] = useState("");
  const [working, setWorking] = useState(false);
  const { trophies, save, download, owned, play } = game;
  const own = storeOf(game);
  const stored = own;
  const words = saveWords(game);
  const pinned = isPinned(state.settings, game);
  const note = state.settings.notes?.[game.key];
  const sources = game.found?.sources ?? owned?.sources ?? [];
  const known = games().some((one) => one.key === game.key);
  useEffect(() => {
    let gone = false;
    if (game.shortcut) {
      void (async () => {
        const program = await shortcutExe(game.shortcut!);
        if (gone || !program) return;
        setExe(program);
        const answer = await there(program).catch(() => undefined);
        if (gone || !answer) return;
        seen.set(game.key, answer);
        setFile(answer);
      })();
    }
    return () => void (gone = true);
  }, [game.shortcut]);
  const choose = async () => {
    setWorking(true);
    // its folder was moved or renamed: the same file is looked for first
    if (game.shortcut && exe && file === "no") {
      const answer = await findProgram(exe).catch(() => undefined);
      if (answer?.found?.length === 1 && (await changeExe(game.shortcut, answer.found[0]))) {
        seen.set(game.key, "yes");
        setExe(answer.found[0]);
        setFile("yes");
        say(game.title, `Đã tìm thấy và đổi sang: ${answer.found[0]}`);
        return setWorking(false);
      }
    }
    await chooseProgram(own, download?.folder ?? undefined, () => {
      seen.delete(game.key);
      void loadDownloads();
      void loadOwned(true);
    });
    setWorking(false);
  };
  const addToLibrary = async () => {
    setWorking(true);
    const answer = await ask("keep", own).catch((error) => ({ error: String(error) }));
    if (answer?.error) say(game.title, "Chưa thêm được vào thư viện.");
    else {
      await loadOwned(true);
      say(game.title, "Đã thêm vào thư viện.");
      if (game.steam) learnTrophies(game.title, game.steam).then(loadTrophies).catch(() => undefined);
    }
    setWorking(false);
  };
  const files = () => {
    const place = exe || owned?.program || "";
    const folder = place ? place.slice(0, place.lastIndexOf("/")) : download?.folder;
    if (!folder) return say(game.title, "Chưa xác định được thư mục game. Chọn EXE trước.");
    openAt(folder);
    go({ name: "files" });
  };

  // the one thing to do next
  const lost = !!game.shortcut && !isNow(game) && (file === "no" || file === "drive");
  const loading = !!download && !isOver(download);
  const first: [string, ReactNode, () => void, string?] = lost
    ? file === "drive"
      ? ["Kết nối lại ổ đĩa", <LuHardDrive />, async () => {
          const answer = await there(exe).catch(() => undefined);
          if (answer) {
            seen.set(game.key, answer);
            setFile(answer);
          }
          if (answer !== "yes") say(game.title, "Chưa thấy ổ đĩa chứa game này.");
        }, "Ổ đĩa chứa game chưa được kết nối"]
      : ["Tìm lại EXE", <LuFolder />, choose, "File chạy không còn ở vị trí cũ"]
    : starts(game)
      ? [isNow(game) ? "Trở lại game" : "Chơi game", <LuPlay />, () => start(game)]
      : loading
        ? [`Xem tiến trình, ${Math.floor((download.part ?? 0) * 100)}%`, <LuDownload />, () => go({ name: "downloads" })]
        : download?.offer?.gone
          ? ["Tải lại", <LuDownload />, () => go({name:"downloads"}), "File đã xóa · Xem mục Xong để tải lại"]
        : download
          ? ["Cài đặt", <LuPackage />, () => void install(download), "Đã tải xong"]
          : owned?.program
            ? ["Thêm vào Steam", <LuPlus />, () => toSteam({ game: own, program: owned.program! }), "Đã có file chạy, chưa có trong Steam"]
            : sources?.length
              ? ["Tải game", <LuDownload />, () => go({ name: "game-download", key: game.key }), `${sources.length} nguồn có game này`]
              : ["Chọn EXE", <LuFolder />, choose, "Chưa cài đặt trên máy này"];
  const reached = trophies ? (trophies.complete ? `${trophies.unlocked}/${trophies.total} đã đạt` : `${trophies.unlocked} đã đạt`) : "Chưa có danh sách";
  const support = supportOf(game, state.support);
  const quiet = !!state.settings.muted?.includes(game.key);
  const steamId = game.steam ?? game.trophies?.steam;
  const noCups = !!steamId && !!state.settings.cupsOff?.includes(steamId);
  const more = () =>
    showContextMenu(
      <Menu label={game.title}>
        <MenuItem onSelected={() => showModal(<SetsModal game={game} />)}>Bộ sưu tập</MenuItem>
        <MenuItem onSelected={() => showModal(<NoteModal game={game} />)}>Ghi chú</MenuItem>
        {(game.shortcut || owned?.program) && (
          <MenuItem onSelected={async () => toSteam({ game: own, id: game.shortcut, program: exe || owned?.program || (await shortcutExe(game.shortcut!)) })}>Đổi tên và tùy chọn khởi chạy</MenuItem>
        )}
        {!game.steams && !state.epic[game.title] && <MenuItem onSelected={() => showModal(<PickGame title={game.title} />)}>Sửa nhận diện và hình ảnh</MenuItem>}
        <MenuItem onSelected={() => openSave(game)}>Quản lý vị trí save</MenuItem>
        <MenuItem onSelected={() => verifyGame(game.title, exe || owned?.program, game.shortcut ? undefined : game.steams?.appid)}>Kiểm tra file game</MenuItem>
        {!game.steams && steamId && (
          <MenuItem onSelected={() => change({ ...state.settings, cupsOff: noCups ? state.settings.cupsOff!.filter((one) => one !== steamId) : [...(state.settings.cupsOff ?? []), steamId] })}>{noCups ? "Tự bật ghi cúp cho game này" : "Không tự bật ghi cúp cho game này"}</MenuItem>
        )}
        <MenuItem onSelected={() => change({ ...state.settings, muted: toggled(state.settings.muted, game.key, !quiet) })}>{quiet ? "Bật thông báo của game này" : "Tắt thông báo của game này"}</MenuItem>
        <MenuItem
          onSelected={() => {
            change({ ...state.settings, hidden: toggled(state.settings.hidden, game.key, true) });
            back();
          }}
        >
          Ẩn khỏi thư viện
        </MenuItem>
        <MenuItem onSelected={() => removeGame(game, back)}>{game.steams && !game.shortcut ? "Gỡ cài đặt trong Steam" : game.shortcut ? "Xóa khỏi Steam và thư viện" : "Xóa khỏi thư viện"}</MenuItem>
      </Menu>,
    );
  useHead([
    { icon: <LuStar color={pinned ? AMBER : undefined} fill={pinned ? AMBER : "none"} />, name: pinned ? "Bỏ yêu thích" : "Yêu thích", open: () => pin(game) },
    { icon: <LuMoreHorizontal />, name: "Tùy chọn khác", open: more },
  ]);
  if (state.settings.classic !== true) {
    const own = game.shortcut || game.steams;
    const steamPage = () => {
      Navigation.CloseSideMenus();
      Navigation.Navigate(`/library/app/${game.shortcut || game.steams!.appid}`);
    };
    const kept = saveShort(game);
    const done = trophies?.complete ? trophies.unlocked / Math.max(1, trophies.total) : 0;
    const track = trackFor(game);
    const profile = profileOf(game);
    const progress=(t:{have?:number;need?:number})=>t.need&&t.have&&t.have<t.need?t.have/t.need:0;
    const next = trophies?.trophies.filter((one) => !one.unlock && !one.hidden && !one.hub && !one.own).sort((a,b)=>progress(b)-progress(a)||(b.percent??0)-(a.percent??0))[0];
    /** One of the three things that are known of it, always at one place. */
    const cell = (icon: ReactNode, value: string, name: string, color: string, open: () => void, sign?: ReactNode, part?: number) => (
      <Press open={open} name={name} className="gh-press gh-box" style={{ position: "relative", flex: "1 1 0", minWidth: 0, height: "47px", minHeight: 0, padding: "6px 8px", gap: "1px", justifyContent: "center", overflow: "hidden" }}>
        <Row gap={5}>
          <Icon size={14} color={color}>{icon}</Icon>
          <T size={13} bold={700} style={{ flex: 1 }}>{value}</T>
        </Row>
        <Row gap={4}>
          {sign}
          <T size={10.5} color={SUB} style={{ flex: 1 }}>{name}</T>
        </Row>
        {part !== undefined && <span style={{ position: "absolute", left: 0, bottom: 0, height: "2px", width: `${part * 100}%`, background: "#f0c25a" }} />}
      </Press>
    );
    const arrow = <LuChevronRight size={14} color="#a7b0bf" style={{ flex: "none" }} />;
    return (
      <>
        <Behind title={game.title} steam={game.steam} high={158} />
        <div style={{ paddingTop: "10px" }}>
          <T size={20} bold={700}>
            {game.title}
          </T>
          {first[3] && !starts(game) ? (
            <T size={11.5} color={lost ? AMBER : "#e4e7ef"}>
              {first[3]}
            </T>
          ) : lost ? (
            <T size={11.5} color={AMBER}>
              {first[3]}
            </T>
          ) : (
            <Facts game={game} />
          )}
        </div>
        <PadRow gap={6} style={{ padding: 0, margin: 0 }}>
          {cell(<LuTrophy />, cupsOf(game, track, state.filed[String(game.shortcut ?? "")]), track?.short ?? "Đang xem", "#f0c25a", () => go({ name: "game-trophies", key: game.key }), <MarkSign track={track} size={12} />, trophies?.complete ? done : undefined)}
          {cell(<LuCloud />, save?.localFiles ? ago(save.localModifiedMs).replace(" trước", "") : game.save ? "Trên Drive" : "Chưa có", save?.localFiles ? (kept.text.startsWith("Lưu ") ? "Đã lưu" : kept.text) : "Save", kept.color, () => openSave(game))}
          {graphicsOn() && own ? cell(<LuMonitorUp />, profile && profile.status !== "off" ? (profile.multiplier > 1 ? `×${profile.multiplier}` : "Bật") : "Tắt", "Frame Gen", ACCENT, () => go({ name: "graphics-game", key: game.key })) : cell(<LuClock />, play ? `${play.sessions} lần` : "Chưa có", "Lịch sử", "#8fc7ff", () => go({ name: "game-timeline", key: game.key }))}
        </PadRow>
        <Acts>
          <Act first icon={first[1]} off={working} open={first[2]}>{starts(game) && !lost ? (isNow(game) ? "Trở lại" : "Chơi") : lost ? "Tìm lại" : loading ? `Tải ${Math.floor((download.part ?? 0) * 100)}%` : download?.offer?.gone ? "Xem bản tải" : download ? "Cài đặt" : owned?.program ? "Vào Steam" : sources?.length ? "Tải game" : "Chọn EXE"}</Act>
          <Act icon={<LuFolder />} off={working || (!!game.steams && !game.shortcut)} open={first[0] === "Chọn EXE" ? files : choose}>{first[0] === "Chọn EXE" ? "File" : game.shortcut ? "Đổi EXE" : "Chọn EXE"}</Act>
          {own ? <Act icon={<LuGamepad2 />} open={() => openRuntimes(game)}>Proton</Act> : <Act icon={<LuBookmark fill={isWished(stored) ? "currentColor" : "none"} />} open={() => wish(stored)}>{isWished(stored) ? "Đã lưu" : "Để dành"}</Act>}
          {own ? <Act icon={<LuLibrary />} open={steamPage}>Steam</Act> : known ? <Act icon={<LuStethoscope />} open={() => openDiagnosis(game)}>Kiểm tra</Act> : <Act icon={<LuLibrary />} off={working} open={addToLibrary}>Thư viện</Act>}
          <Act icon={<LuCloud />} color={kept.color} open={() => openSave(game)}>Save</Act>
          {graphicsOn() && own ? <Act icon={<LuMonitorUp />} color={ACCENT} open={() => go({ name: "graphics-game", key: game.key })}>Đồ họa</Act> : <Act icon={<LuClock />} open={() => go({ name: "game-timeline", key: game.key })}>Lịch sử</Act>}
          <Act icon={<LuTrophy />} open={() => go({ name: "game-trophies", key: game.key })}>Cúp</Act>
          <Act icon={<LuDownload />} open={() => go({ name: "game-download", key: game.key })}>{sources?.length ? "Bản tải" : "Nguồn tải"}</Act>
        </Acts>
        {next && (
          <Item
            left={next.icon ? <img src={next.icon} style={{ width: "28px", height: "28px", borderRadius: "6px", flex: "none", filter: "grayscale(1)", opacity: 0.8 }} /> : <Icon color="#f0c25a"><LuTrophy /></Icon>}
            title={next.title}
            text={progress(next)?`Gần đạt · ${next.have}/${next.need} · ${Math.floor(progress(next)*100)}%`:next.percent?`${Math.round(next.percent)}% người chơi đã đạt`:"Thành tựu còn lại"}
            right={arrow}
            open={() => go({ name: "game-trophies", key: game.key })}
          />
        )}
        <Item left={<Icon><LuMonitorUp/></Icon>} title="Hiệu năng" text="So sánh các phiên · Pin và công suất" right={arrow} open={()=>openPerformance(game)}/>
        <Item left={<Icon><LuClock /></Icon>} title="Lịch sử chơi" text={play ? `${play.sessions} lần, gần nhất ${daysAgo(play.lastMs).toLowerCase()}` : "Chưa có lần chơi nào"} right={arrow} open={() => go({ name: "game-timeline", key: game.key })} />
        <Item left={<Icon><LuFolderOpen /></Icon>} title="File của game" text={exe ? exe.split("/").pop() : "Mở thư mục"} right={arrow} open={files} />
        {own && <Item left={<Icon><LuPackage /></Icon>} title="Runtime" text="Visual C++, DirectX, .NET" right={arrow} open={() => openRuntimes(game)} />}
        {note && <Item left={<Icon><LuPencil /></Icon>} title="Ghi chú" text={note} right={arrow} open={() => showModal(<NoteModal game={game} />)} />}
        {known && <Item left={<Icon><LuStethoscope /></Icon>} title="Kiểm tra toàn diện" text="File chạy, save, cúp" right={arrow} open={() => openDiagnosis(game)} />}
        {known && <Item left={<Icon><LuListTree /></Icon>} title="Thông tin chi tiết" text="Mã Steam, phiên bản, thời gian" right={arrow} open={() => showModal(<About game={game} exe={exe} />)} />}
        <div className="gh-z"><GameViet game={game} go={go} /></div>
      </>
    );
  }
  return (
    <>
      <div className="gh-card" style={{ position: "relative", minHeight: "168px", display: "flex", alignItems: "flex-end", overflow: "hidden", border: "1px solid var(--gh-line)" }}>
        <Art eager title={game.title} steam={game.steam} shape="wide" style={{ position: "absolute", inset: 0, fontSize: "32px" }} />
        <div style={{ position: "absolute", inset: 0, background: "linear-gradient(180deg,#07090d10 20%,#07090dd9 78%,#07090df2)" }} />
        <div style={{ position: "relative", padding: "46px 12px 11px", width: "100%", boxSizing: "border-box" }}>
          <div style={{ fontSize: "19px", lineHeight: "24px", fontWeight: 700, overflowWrap: "anywhere", display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" }}>{game.title}</div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "4px 13px", marginTop: "5px" }}>
            {platformOf(game) && <Fact icon={<LuGamepad2 />} value={platformOf(game)} />}
            {(play || game.steams) && <Fact icon={<LuClock />} value={isNow(game) ? "Đang chơi" : hoursOf(game)} color={isNow(game) ? GREEN : undefined} />}
            {!!game.found?.liked && <Fact icon={<LuStar />} value={`${game.found.liked}% tích cực`} />}
          </div>
        </div>
      </div>
      {loading && <Meter part={download.part ?? 0} />}
      {first[3] && (
        <Text size={12} color={lost ? AMBER : SUB} wrap>
          {first[3]}
        </Text>
      )}
      <div style={{ display: "flex", gap: "8px" }}>
        <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px", width: "100%" }}>
          <Press open={first[2]} disabled={working} className="gh-press gh-main" style={{ ...line, flex: 1, minHeight: "48px", justifyContent: "center", fontSize: "15px", fontWeight: 700 }}>
            <span style={{ display: "flex", fontSize: "19px" }}>{first[1]}</span>
            {first[0]}
          </Press>
        </Focusable>
      </div>
      <Focusable flow-children="grid" className="gh-tiles">
        <Quick icon={<LuDownload />} name={sources?.length ? "Tải game" : "Nguồn tải"} open={() => go({ name: "game-download", key: game.key })} />
        <Quick icon={<LuFolder />} name={game.shortcut ? "Đổi EXE" : "Chọn EXE"} off={working || (!!game.steams && !game.shortcut)} open={choose} />
        {game.shortcut || game.steams ? (
          <Quick
            icon={<LuGamepad2 />}
            name="Trang Steam"
            open={() => {
              Navigation.CloseSideMenus();
              Navigation.Navigate(`/library/app/${game.shortcut || game.steams!.appid}`);
            }}
          />
        ) : known ? (
          <Quick icon={<LuPlus />} name="Thêm vào Steam" open={() => (owned?.program ? toSteam({ game: own, program: owned.program }) : void choose())} />
        ) : (
          <Quick icon={<LuLibrary />} name="Thêm vào thư viện" off={working} open={addToLibrary} />
        )}
        {game.shortcut || game.steams ? (
          <Quick icon={<LuPackage />} name="Proton" open={() => openRuntimes(game)} />
        ) : (
          <Quick icon={<LuBookmark fill={isWished(own) ? "currentColor" : "none"} />} name={isWished(own) ? "Đã lưu" : "Muốn chơi"} open={() => wish(own)} />
        )}
      </Focusable>
      <List>
        <Nav
          icon={<LuTrophy />}
          color={AMBER}
          title="Thành tựu"
          text={
            trophies?.complete ? (
              <span style={{ display: "block" }}>
                {reached}
                <span style={{ display: "block", marginTop: "5px" }}>
                  <Meter part={trophies.unlocked / Math.max(1, trophies.total)} color={AMBER} />
                </span>
              </span>
            ) : (
              reached
            )
          }
          open={() => go({ name: "game-trophies", key: game.key })}
        />
        <Nav icon={<LuCloud />} color={words.color === SUB ? BLUE : words.color} title="Cloud Save" text={save?.localFiles ? `${words.text}, lưu ${ago(save.localModifiedMs)}` : words.text} open={() => openSave(game)} />
        {graphicsOn() && (game.shortcut || game.steams) && <Nav icon={<LuMonitorUp />} title="Đồ họa & Frame Gen" text="Cấu hình riêng cho game này" open={() => go({ name: "graphics-game", key: game.key })} />}
        <Nav icon={<LuMonitorUp/>} title="Hiệu năng" open={()=>openPerformance(game)}/>
        <Nav icon={<LuClock />} title="Lịch sử chơi" text={play ? `${play.sessions} phiên chơi, gần nhất ${daysAgo(play.lastMs).toLowerCase()}` : "Chưa có phiên chơi"} open={() => go({ name: "game-timeline", key: game.key })} />
        <Nav icon={<LuFolderOpen />} title="Quản lý file game" text={exe ? exe.split("/").pop() : "Mở thư mục"} open={files} />
        {(game.shortcut || game.steams) && <Nav icon={<LuSettings />} title="Cấu hình khởi chạy" text="Proton · Runtime" open={() => openRuntimes(game)} />}
        {note && <Nav icon={<LuPencil />} title="Ghi chú" text={note} open={() => showModal(<NoteModal game={game} />)} />}
      </List>
      <GameViet game={game} go={go} />
      {known && (
        <List>
          <Nav
            icon={<LuStethoscope />}
            color={reads(game, state.support) === "no" ? AMBER : GREEN}
            title="Kiểm tra toàn diện"
            text={support?.short.replace("Thành tựu: ", "").replace(/^./, (c) => c.toUpperCase()) ?? "File chạy, save, thành tựu"}
            open={() => openDiagnosis(game)}
          />
          <Nav icon={<LuListTree />} title="Thông tin chi tiết" text="Mã Steam, phiên bản, thời gian" open={() => showModal(<About game={game} exe={exe} />)} />
        </List>
      )}
    </>
  );
}

/** All that is known of a game, for who wants to know. */
function About({ game, exe, closeModal }: { game: Whole; exe: string; closeModal?: () => void }) {
  const { play, save, trophies } = game;
  const versions = save?.versions ?? [];
  const list: [string, string | undefined][] = [
    ["Nguồn", game.steams ? "Mua trên Steam" : game.shortcut ? "Thêm vào Steam" : game.installed ? "Cài trên máy này" : game.download ? "Tải trong Game Hub" : "Thư viện"],
    ["Nền tảng", platformOf(game) || undefined],
    ["Mã Steam", game.steam ? String(game.steam) : undefined],
    ["Chơi lần đầu", play?.firstMs ? day(play.firstMs) : undefined],
    ["Chơi gần nhất", play?.lastMs || game.steams?.lastMs ? day(play?.lastMs || game.steams!.lastMs) : undefined],
    ["Số phiên", play?.sessions ? String(play.sessions) : undefined],
    ["Thành tựu", trophies ? `${trophies.unlocked} trên ${trophies.total}` : undefined],
    ["Save trên máy", save?.localFiles ? `${save.localFiles} file, ${size(save.localSize)}` : undefined],
    ["Phiên bản trên Drive", versions.length ? String(versions.length) : undefined],
    ["File chạy", exe || undefined],
  ];
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className="gh" style={{ padding: 0 }}>
        <Text size={18} bold wrap>
          {game.title}
        </Text>
        <div className="gh-card" style={{ background: "var(--gh-card)", border: "1px solid var(--gh-line)", padding: "11px 12px", display: "flex", flexDirection: "column", gap: "7px" }}>
          {list
            .filter(([, value]) => value)
            .map(([name, value]) => (
              <div key={name} style={{ ...line, justifyContent: "space-between", alignItems: "flex-start" }}>
                <span style={{ fontSize: "13px", color: SUB, flex: "none" }}>{name}</span>
                <span style={{ ...grow, fontSize: "13px", textAlign: "right", overflowWrap: "anywhere" }}>{value}</span>
              </div>
            ))}
        </div>
        {!!play && play.devices.length > 1 && <Shares list={play.devices} />}
        <Button open={() => closeModal?.()}>Đóng</Button>
      </div>
    </ModalRoot>
  );
}
