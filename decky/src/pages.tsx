import { ConfirmModal, Focusable, Menu, MenuItem, showContextMenu, showModal } from "@decky/ui";
import { FileSelectionType, openFilePicker } from "@decky/api";
import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { LuAlertTriangle, LuCheck, LuCloud, LuGamepad2, LuHistory, LuMonitor, LuRefreshCw, LuTrophy, LuUploadCloud, LuSettings } from "react-icons/lu";
import { FaGoogleDrive } from "react-icons/fa";

import { callable } from "./calls";
import { entriesOf, games, loadPlay, loadSaves, loadSupport, loadTrophies, notify, setNotices, state, waiting } from "./data";
import type { Notice } from "./data";
import { ACCENT, AMBER, BLUE, Button, CARD, Card, Dot, Empty, GREEN, Head, LINE, List, ListRow, Press, RED, SUB, Tabs, Text, grow, layout, line, useHead, usePageActs } from "./kit";
import { Small, opens, press, signIn } from "./parts";
import type { Go, Page } from "./parts";
import { FindCard, GameModal, MissingModal, UnknownModal } from "./places";
import { EntryRow, FILTERS, day, long } from "./play";
import type { Entry } from "./play";
import { ScanCard } from "./scan";
import { COLORS, LiveHero, NEEDS_USER, ORDER, WORDS, ago, time, confirm, explain, say, size } from "./shared";
import type { Game } from "./shared";
import { plain } from "./steamtime";
import { MarkSign } from "./support";
import { trackFor } from "./track";

/** Of the games here: whose achievements are read, and whose aren't yet. */
const readsOf = () => {
  const here = games().filter((game) => game.installed);
  const of = (...what: (string | undefined)[]) => here.filter((game) => what.includes(trackFor(game)?.mark));
  return { yes: of("proven", "ready"), step: of("step"), no: of("no", "none"), unknown: of(undefined) };
};

function ReadsCard({ go }: { go: Go }) {
  const { yes, step, no: without, unknown } = readsOf();
  const no = [...step, ...without];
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
  const [shown, setShown] = useState<keyof typeof lists>("yes");
  useEffect(() => void loadSupport(), []);
  const all: [keyof typeof lists, string][] = [
    ["yes", "Đọc được"],
    ["step", "Cần làm"],
    ["no", "Không có"],
    ["unknown", "Chưa xem"],
  ];
  const options = all
    .filter(([key]) => key === "yes" || key === "step" || key === "no" || lists[key].length)
    .map(([key, name]): [keyof typeof lists, string] => [key, `${name} ${lists[key].length}`]);
  return (
    <>
      <Tabs value={shown} change={setShown} options={options} />
      {shown === "step" && lists.step.some((game) => state.support[game.steam ?? 0]?.step === "off") && <RecordButton />}
      {!lists[shown].length && <Empty>Không có game nào loại này.</Empty>}
      <List>
        {lists[shown].map((game) => {
          const track = trackFor(game);
          const own = game.trophies;
          return (
            <ListRow
              key={game.key}
              left={<Small title={game.title} steam={game.steam} />}
              title={game.title}
              text={own?.complete ? `${own.unlocked}/${own.total} cúp` : "Chưa có danh sách"}
              right={<MarkSign track={track} word />}
              open={() => go({ name: "game-trophies", key: game.key })}
            />
          );
        })}
      </List>
      <ScanCard />
    </>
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
      notify("save", "Đã nhập save", `${answer.added.length} game. Save được khôi phục khi game được cài đặt.`);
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
                ? `Đã nhập save cho ${done.added.length} game`
                : "Không có save nào cần nhập"}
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

const systemOf = (name: string) => (/pc|desktop|windows/i.test(name) ? <LuMonitor /> : <LuGamepad2 />);

/** How the saves are, and how much of them there is. */
function CloudState({ saves, problem }: { saves: Game[]; problem?: string | null }) {
  const { outcome } = state;
  const needed = waiting();
  if (layout.new) {
    const all = saves.flatMap((game) => game.versions).reduce((sum, one) => sum + one.size, 0);
    return (
      <div style={{ ...line, gap: "9px", minHeight: "42px" }}>
        <div style={grow}>
          <Text size={15} bold color={problem ? AMBER : undefined}>
            {problem ? "Chưa đồng bộ được" : all ? `${size(all)} trên Drive` : "Đã nối Google Drive"}
          </Text>
          <Text size={12} color={SUB}>
            {problem ? explain(problem) : `${saves.filter((game) => game.versions.length).length} game · ${state.about?.auto===false?"Tự động tắt":outcome.lastSyncMs?ago(outcome.lastSyncMs):"chưa đồng bộ"}`}
          </Text>
        </div>
        <div style={{ width: "124px", flex: "none", display: "flex" }}>
          <Button main disabled={state.working} icon={<LuRefreshCw className={state.working ? "gamehub-spin" : undefined} />} open={press}>
            Đồng bộ
          </Button>
        </div>
      </div>
    );
  }
  const [color, Icon, title] = problem
    ? ([AMBER, LuAlertTriangle, "Chưa đồng bộ được"] as const)
    : needed
      ? ([AMBER, LuAlertTriangle, `${needed} game cần xác nhận`] as const)
      : !outcome.lastSyncMs
        ? ([BLUE, LuCloud, "Chưa đồng bộ lần nào"] as const)
        : ([GREEN, LuCloud, "Lần đồng bộ trước"] as const);
  const versions = saves.flatMap((game) => game.versions);
  return (
    <Card style={{ borderColor: `${color}66`, background: `radial-gradient(130% 120% at 8% 0%, ${color}38, transparent 62%), var(--gh-card)` }}>
      <div style={{ ...line, gap: "13px" }}>
        <span style={{ width: "50px", height: "50px", flex: "none", borderRadius: "15px", display: "flex", alignItems: "center", justifyContent: "center", fontSize: "27px", color, background: `${color}2b` }}>
          <Icon />
        </span>
        <div style={grow}>
          <Text size={16} bold wrap>
            {title}
          </Text>
          <Text size={12} color={SUB} wrap>
            {problem ? explain(problem) : outcome.lastSyncMs ? `Google Drive · ${ago(outcome.lastSyncMs)}` : "Google Drive đã kết nối"}
          </Text>
        </div>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "8px", margin: "12px 0", paddingTop: "10px", borderTop: "1px solid #ffffff1f" }}>
        {(
          [
            [String(saves.filter((game) => game.versions.length).length), "Game đã sao lưu"],
            [size(versions.reduce((sum, one) => sum + one.size, 0)), "Dung lượng"],
          ] as const
        ).map(([value, name]) => (
          <div key={name} style={{ minWidth: 0 }}>
            <div style={{ fontSize: "20px", lineHeight: "26px", fontWeight: 700 }}>{value}</div>
            <Text size={12} color={SUB}>
              {name}
            </Text>
          </div>
        ))}
      </div>
      <Button main disabled={state.working} icon={<LuRefreshCw className={state.working ? "gamehub-spin" : undefined} />} open={press}>
        Đồng bộ ngay
      </Button>
    </Card>
  );
}

/** Which devices saves came from, and what came last. */
function CloudPast({ saves }: { saves: Game[] }) {
  const versions = saves.flatMap((game) => game.versions.map((one) => ({ game, one }))).sort((a, b) => b.one.createdMs - a.one.createdMs);
  if (!versions.length) return null;
  const devices = new Map<string, number>();
  for (const { one } of versions) devices.set(one.device, Math.max(devices.get(one.device) ?? 0, one.createdMs));
  return (
    <>
      <Head>Thiết bị của tôi</Head>
      <List>
        {[...devices].map(([name, last]) => (
          <ListRow
            key={name}
            left={<span style={{ display: "flex", fontSize: "18px", color: "var(--gh-accent2)", flex: "none" }}>{systemOf(name)}</span>}
            title={name}
            text={`Tải lên gần nhất ${ago(last)}`}
            right={name === state.about?.device ? <span style={{ flex: "none", fontSize: "12px", color: GREEN }}>Máy này</span> : <span />}
          />
        ))}
      </List>
      <Head>Bản sao lưu gần đây</Head>
      <List>
        {versions.slice(0, 5).map(({ game, one }) => (
          <ListRow
            key={game.game + one.id}
            left={<LuUploadCloud size={21} color={ACCENT} style={{ flex: "none" }} />}
            title={game.title+" · #"+one.id.slice(-8)}
            text={[one.device,time(one.createdMs),one.files+" file",size(one.size)].join(" · ")}
            open={() => showModal(<GameModal game={game} done={loadSaves} />)}
          />
        ))}
      </List>
    </>
  );
}

export function Saves({ go }: { go: Go }) {
  const [filter, setFilter] = useState<"all" | "look" | "none">("all");
  const { about, live, outcome } = state;
  useHead([{ icon: <LuSettings />, name: "Cài đặt đồng bộ", open: () => { opens.settings = "sync"; go({ name: "settings" }); } }]);
  if (about && !about.connected) return <SignIn />;
  const saves = [...(outcome.games ?? [])].sort(
    (a, b) => ORDER.indexOf(a.status) - ORDER.indexOf(b.status) || b.localModifiedMs - a.localModifiedMs,
  );
  // a game may keep a save as a Windows and as a Linux program: one line, and
  // which of the two is asked when it is pressed
  const twins = (game: Game) => saves.filter((one) => one.game === game.game);
  const single = (list: Game[]) => list.filter((game, at) => list.findIndex((one) => one.game === game.game) === at);
  const openSaveOf = (game: Game) => (game.status === "conflict" && state.settings.classic !== true ? go({ name: "conflict", key: plain(game.title) }) : showModal(<GameModal game={game} done={loadSaves} />));
  const openOne = (game: Game) => {
    const all = twins(game);
    if (all.length < 2) return openSaveOf(game);
    return showContextMenu(
      <Menu label={game.title}>
        {all.map((one) => (
          <MenuItem key={one.system} onSelected={() => openSaveOf(one)}>
            {one.system === "linux" ? "Chỗ lưu của Steam (Linux)" : "Chỗ lưu trong Proton (Windows)"}: {WORDS[one.status]}
          </MenuItem>
        ))}
      </Menu>,
    );
  };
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
  const shown = single(filter === "look" ? needing : saves);
  return (
    <>
      {live && live.phase !== "done" ? (
        <LiveHero live={live} />
      ) : (
        <CloudState saves={saves} problem={problem} />
      )}
      <FindCard done={loadSaves} />
      {about?.auto===false&&<Button open={()=>{opens.settings="sync";go({name:"settings"})}}>Tự đồng bộ đang tắt · Cài đặt</Button>}
      <Tabs
        value={filter}
        change={setFilter}
        options={[
          ["all", `Tất cả ${single(saves).length}`],
          ["look", `${layout.new ? "Cần xem" : "Cần xác nhận"} ${needing.length + found.length}`],
          ["none", `${layout.new ? "Chưa nhận" : "Chưa nhận diện"} ${without.length + unknown.length}`],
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
          Đồng bộ cả {sure.length} save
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
                text="Đã tìm thấy vị trí, cần xác nhận"
                color={AMBER}
                open={() => showModal(<MissingModal game={game} done={loadSaves} />)}
              />
            ))}
          </List>
        </>
      )}
      {filter !== "none" && !shown.length && !found.length && (
        <Empty>{filter === "look" ? "Không có save nào cần xác nhận." : "Chưa nhận diện được save nào. Chọn Đồng bộ ngay để quét."}</Empty>
      )}
      {filter !== "none" && shown.length > 0 && (
        <List>
          {shown.map((game) => (
            <ListRow
              key={`${game.game}/${game.system}`}
              left={<Small title={game.title} steam={game.steamId} />}
              title={game.title}
              text={[(game.status==="blocked"?"Kiểm tra lại":game.status==="synced"?(problem?"Chưa xác minh":"Khớp lần trước"):WORDS[game.status]),game.status==="blocked"?"":"Máy "+game.localFiles+" file","Drive "+game.versions.length].filter(Boolean).join(" · ")}
              color={problem&&game.status==="synced"?AMBER:COLORS[game.status]}
              open={() => openOne(game)}
            />
          ))}
        </List>
      )}
      {filter === "none" && !without.length && !unknown.length && <Empty>Mọi game đều đã nhận diện được save.</Empty>}
      {filter === "none" && without.length > 0 && (
        <List>
          {without.map((game) => (
            <ListRow
              key={game.game}
              left={<Small title={game.title} steam={game.steamId} />}
              title={game.title}
              text="Tìm tự động hoặc chọn thư mục"
              open={() => showModal(<MissingModal game={game} done={loadSaves} />)}
            />
          ))}
        </List>
      )}
      {filter === "none" && unknown.length > 0 && (
        <>
          <Head right={unknown.length}>Save chưa gắn với game</Head>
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
      {filter === "all" && <CloudPast saves={saves} />}
      <Button icon={<LuHistory />} open={() => go({ name: "timeline" })}>
        Lịch sử và khôi phục
      </Button>
      <ImportCard />
    </>
  );
}

export function SignIn() {
  return (
    <>
      <Card>
        <Text size={15} bold>
          Nối Google Drive
        </Text>
        <Text size={12} color={SUB} wrap>
          Đặt file client_secret….json vào thư mục Downloads trên máy này, sau đó chọn Đăng nhập.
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
          {all.length ? "Không có mục nào loại này." : "Chưa có hoạt động nào. Phiên chơi được ghi lại tự động."}
        </Empty>
      )}
      {groups.map((group) => {
        const played = group.entries.reduce((sum, one) => sum + (one.kind === "played" ? one.playedMs : 0), 0);
        return (
          <div key={group.name} style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
            <Head right={played ? long(played) : undefined}>{group.name}</Head>
            <Focusable style={{ background: CARD, border: `1px solid ${LINE}`, borderRadius: "var(--gh-radius)", padding: "4px" }}>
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

const askStore = callable<[what: string, details: object], any>("store");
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
    void loadSupport();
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

/** Behind the collection: to look again, and to keep it. */
export function TrophyTools({ go }: { go: Go }) {
  return (
    <>
      <ScanCard />
      <Head>Nguồn đọc</Head>
      <ReadsCard go={go} />
      <RecordButton />
      <Head>Sao lưu</Head>
      <PackButtons />
    </>
  );
}

// ---- the rest

const NOTICE: Record<Notice["kind"], [ReactNode, string]> = {
  save: [<LuCloud />, BLUE],
  trophy: [<LuTrophy />, AMBER],
  warn: [<LuAlertTriangle />, AMBER],
  done: [<LuCheck />, GREEN],
};

export function Notices({ go, unread }: { go: Go; unread: Set<number> }) {
  const { notices } = state;
  const [tab,setTab]=useState<"all"|"new"|"warn"|"trophy"|"save">("all");
  const [only,setOnly]=useState("");
  // the same said again within the hour is one line
  const once=notices.filter((n,at)=>!notices.slice(0,at).some(o=>o.title===n.title&&o.text===n.text&&o.game===n.game&&o.at-n.at<3600000));
  const filtered=once.filter(n=>(tab==="all" || (tab==="new"?unread.has(n.id):n.kind===tab)) && (!only || n.game===only));
  const named=[...new Set(notices.map(n=>n.game).filter((g): g is string=>!!g))];
  usePageActs({ y: [() => showContextMenu(<Menu label="Thông báo của game nào?"><MenuItem onSelected={() => setOnly("")}>{only ? "Mọi game" : "✓ Mọi game"}</MenuItem>{named.slice(0,30).map(g=><MenuItem key={g} onSelected={() => setOnly(g)}>{g===only?`✓ ${g}`:g}</MenuItem>)}</Menu>), only ? "Đổi game" : "Lọc game"] });
  const open = (one: Notice) => {
    if (/tải xong|Tải xuống/i.test(`${one.title} ${one.text}`)) return go({ name: "downloads" });
    if (one.kind === "warn") return go({ name: "saves" });
    const game = one.game && games().find((other) => other.title === one.game);
    return game ? go({ name: "game", key: game.key }) : undefined;
  };
  if (!notices.length) return <Empty>Chưa có thông báo. Save, thành tựu và việc cần bạn xem sẽ hiện ở đây.</Empty>;
  return (
    <>
      {only && <Text size={12} color={SUB}>Chỉ hiện: {only}</Text>}
      <Tabs value={tab} change={setTab} options={[["all","Tất cả"],["new","Mới"],["warn","Cần xem"],["trophy","Cúp"],["save","Save"]]}/>
      {!filtered.length && <Empty>Không có thông báo trong nhóm này.</Empty>}
      <List>
        {filtered.slice(0, 50).map((one) => (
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
      <Button open={()=>showModal(<ConfirmModal strTitle="Xóa toàn bộ thông báo?" strDescription="Chỉ xóa lịch sử thông báo trong Game Hub." strOKButtonText="Xóa hết" strCancelButtonText="Giữ lại" bDestructiveWarning onOK={()=>setNotices([])}/>)}>Xóa hết thông báo</Button>
    </>
  );
}

export const TITLES: Record<Exclude<Page["name"], "home" | "game">, string> = {
  library: "Game",
  health: "Kiểm tra app",
  remote: "Remote PC",
  saves: "Cloud Save",
  viet: "Việt hoá",
  discover: "Khám phá",
  downloads: "Tải xuống",
  sources: "Nguồn tải",
  tools: "Công cụ",
  files: "Quản lý file",
  timeline: "Lịch sử",
  trophies: "Cúp",
  lab: "Game Analysis",
  stats: "Thống kê",
  clean: "Dọn dung lượng",
  reads: "Đọc thành tựu",
  "trophy-tools": "Nguồn đọc và sao lưu",
  marks: "Dấu ấn",
  graphics: "Đồ họa & Frame Gen",
  packages: "Quản lý gói",
  "graphics-game": "Đồ họa & Frame Gen",
  notices: "Thông báo",
  record: "Ghi lỗi",
  settings: "Cài đặt",
  "game-trophies": "Thành tựu",
  "game-timeline": "Lịch sử chơi",
  "game-download": "Chọn bản tải",
  "game-files": "File của game",
  conflict: "Xung đột save",
};


