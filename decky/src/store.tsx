import { ConfirmModal, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { addEventListener, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import { LuDownload, LuPause, LuPlay, LuPlus, LuRefreshCw, LuSearch, LuTrash2, LuX } from "react-icons/lu";

import { addGame, ask, finish, install, jobOf } from "./install";
import type { StoreGame } from "./install";
import { Folders, openAt } from "./folders";
import { toSteam } from "./game";
import { ACCENT, Art, Banner, Button, Card, Empty, Facts, GREEN, Graph, Head, List, ListRow, Meter, Press, SUB, Tabs, Text, line, shortcutOf } from "./kit";
import { Styles } from "./theme";
import { AMBER, explain, say, size } from "./shared";

/**
 * Finding, downloading and installing games without leaving the menu. Where
 * they come from is up to the user: the sources they added here or on the PC.
 */

interface Found extends StoreGame {
  sources?: string[];
}
interface Way {
  id: number;
  name: string;
  ready: boolean;
}
interface Option {
  id: string;
  title: string;
  source: string;
  size: string | null;
  date: string | null;
  best: number | null;
  ways: Way[];
}
interface Loading extends StoreGame {
  step: "loading" | "unpacking" | "done" | "waiting" | "queued" | "paused";
  part: number | null;
  speed: number | null;
  leftMs: number | null;
  size: number | null;
  way: string | null;
  error: string | null;
  /** Of the one that loads now. */
  speeds: number[] | null;
  peak: number | null;
  server: string | null;
  links: number | null;
  seeds: number | null;
  peers: number | null;
  note: "reconnecting" | "checking" | "metadata" | null;
  folder: string | null;
}
interface Owned extends Found {
  /** Steam has it: its own, or a shortcut to this very file. */
  inSteam: boolean;
  program: string | null;
}
interface State {
  sources: { id: string; name: string; url: string; count: number; pending: boolean }[];
  realDebrid: boolean;
  folder: string;
  free: number | null;
  places: { path: string; free: number | null }[];
}
type View = "find" | "loading" | "library" | "files" | "setup";

/** Where the user was: the menu closes when a game or an installer starts. */
let view: View = "find";
let looked: { text: string; list: Found[] } | undefined;
let opened: Found | undefined;

const refused = (answer: any): string | undefined => (answer && typeof answer.error === "string" ? answer.error : undefined);
async function get<T>(what: string, details: object = {}): Promise<T> {
  const answer = await ask(what, details);
  const error = refused(answer);
  if (error) throw new Error(error);
  return answer as T;
}
const why = (error: unknown) => explain(error instanceof Error ? error.message : String(error));

/** Asks again whenever the store says that something changed. */
function useStore<T>(what: string, details: object = {}, everyMs = 0): [T | undefined, string, () => void] {
  const [value, setValue] = useState<T>();
  const [problem, setProblem] = useState("");
  const key = JSON.stringify(details);
  const load = useCallback(() => {
    get<T>(what, details).then(
      (next) => {
        setValue(next);
        setProblem("");
      },
      (error) => setProblem(why(error)),
    );
  }, [what, key]);
  useEffect(() => {
    load();
    const said = addEventListener<[{ event: string }]>("store", ({ event }) => event !== "ready" && load());
    const timer = everyMs ? setInterval(load, everyMs) : undefined;
    return () => {
      removeEventListener("store", said);
      clearInterval(timer);
    };
  }, [load, everyMs]);
  return [value, problem, load];
}

const steamOf = (game: StoreGame) => (game.shop === "steam" ? Number(game.objectId) : null);
const Small = ({ game }: { game: StoreGame }) => (
  <Art
    title={game.title}
    steam={game.shop === "steam" ? Number(game.objectId) : null}
    shape="small"
    style={{ width: "74px", height: "35px", borderRadius: "6px", flex: "none" }}
  />
);

function Typing(props: { title: string; label: string; secret?: boolean; done: (text: string) => void; closeModal?: () => void }) {
  const [text, setText] = useState("");
  const send = () => {
    props.closeModal?.();
    if (text.trim()) props.done(text.trim());
  };
  return (
    <ModalRoot closeModal={props.closeModal}>
      <Styles />
      <div className={staticClasses.Title}>{props.title}</div>
      <TextField
        label={props.label}
        value={text}
        bIsPassword={props.secret}
        focusOnMount
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event: any) => event.key === "Enter" && send()}
      />
      <div style={{ height: "10px" }} />
      <Button main open={send}>
        Xong
      </Button>
    </ModalRoot>
  );
}

// ---- finding

/** As in a store: pictures first, and whether the user's sources have it. */
function Games({ list, open }: { list: Found[]; open: (game: Found) => void }) {
  return (
    <Focusable style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "9px" }}>
      {list.map((game) => (
        <Press key={game.objectId} open={() => open(game)} style={{ overflow: "hidden", minWidth: 0 }}>
          <Art title={game.title} steam={steamOf(game)} shape="tall" style={{ width: "100%", height: "150px", fontSize: "26px" }} />
          <div style={{ padding: "7px 9px 9px" }}>
            <Text size={12} bold>
              {game.title}
            </Text>
            <Text size={10} color={game.sources?.length ? GREEN : SUB}>
              {game.sources?.length ? game.sources.join(", ") : "Chưa có nguồn"}
            </Text>
          </div>
        </Press>
      ))}
    </Focusable>
  );
}

function Find({ open }: { open: (game: Found) => void }) {
  const [found, setFound] = useState(looked);
  const [working, setWorking] = useState(false);
  const [hot, problem] = useStore<Found[]>("home", { list: "hot" });
  const search = async (text: string) => {
    setWorking(true);
    try {
      looked = { text, list: await get<Found[]>("search", { text }) };
      setFound(looked);
    } catch (error) {
      say("Tìm game", why(error));
    }
    setWorking(false);
  };
  return (
    <>
      <Button
        main
        disabled={working}
        icon={<LuSearch />}
        open={() => showModal(<Typing title="Tìm game" label="Tên game" done={search} />)}
      >
        {working ? "Đang tìm" : found ? `Tìm: ${found.text}` : "Tìm game"}
      </Button>
      {found && (
        <>
          <Head right={found.list.length}>Kết quả</Head>
          {found.list.length ? <Games list={found.list} open={open} /> : <Empty>Không thấy game nào tên này.</Empty>}
          <Button
            icon={<LuX />}
            open={() => {
              looked = undefined;
              setFound(undefined);
            }}
          >
            Bỏ kết quả tìm
          </Button>
        </>
      )}
      {!found && (
        <>
          <Head>Đang được chơi nhiều</Head>
          {hot ? <Games list={hot} open={open} /> : <Empty>{problem || "Đang lấy danh sách"}</Empty>}
        </>
      )}
    </>
  );
}

function Ways(props: { game: Found; option: Option; start: (way: Way) => void; closeModal?: () => void }) {
  return (
    <ModalRoot closeModal={props.closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Tải bằng gì?</div>
      <div style={{ fontSize: "13px", margin: "4px 0 10px" }}>{props.option.title}</div>
      <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
        {props.option.ways.map((way) => (
          <Button
            key={way.id}
            main={way.id === props.option.best}
            disabled={!way.ready}
            open={() => {
              props.closeModal?.();
              props.start(way);
            }}
          >
            {way.ready ? way.name : `${way.name}, chưa có tài khoản`}
          </Button>
        ))}
      </div>
    </ModalRoot>
  );
}

function GameOptions({ game, back, started }: { game: Found; back: () => void; started: () => void }) {
  const [answer, problem] = useStore<{ options: Option[]; pending: boolean }>("options", game);
  const [state] = useStore<State>("state");
  const [starting, setStarting] = useState("");
  const start = async (option: Option, way: Way) => {
    setStarting(option.id);
    try {
      await get("start", { ...game, option: option.id, way: way.id });
      started();
    } catch (error) {
      say(game.title, why(error));
    }
    setStarting("");
  };
  const options = answer?.options ?? [];
  return (
    <>
      <Banner title={game.title} steam={steamOf(game)}>
        <Text size={17} bold>
          {game.title}
        </Text>
      </Banner>
      {state && (
        <Card>
          <Facts
            list={[
              [size(state.free ?? 0), "Còn trống"],
              [state.realDebrid ? "Real-Debrid" : "Torrent, link thường", "Cách tải"],
            ]}
          />
          <div style={{ height: "7px" }} />
          <Text size={11} color={SUB} wrap>
            Tải vào {state.folder}
          </Text>
        </Card>
      )}
      {!answer && <Empty>{problem || "Đang xem các nguồn"}</Empty>}
      {answer && !options.length && (
        <Empty>
          {answer.pending
            ? "Nguồn tải đang được đọc, chờ một chút."
            : state && !state.sources.length
              ? "Chưa có nguồn tải nào. Thêm ở mục Nguồn, hoặc chuyển từ PC sang."
              : "Không nguồn nào của bạn có game này."}
        </Empty>
      )}
      {options.length > 0 && (
        <>
          <Head right={options.length}>Chọn bản để tải</Head>
          <List>
            {options.map((option) => (
              <ListRow
                key={option.id}
                title={option.title}
                text={
                  starting === option.id
                    ? "Đang chuẩn bị link"
                    : [option.size, option.source, option.date ? new Date(option.date).toLocaleDateString("vi-VN") : ""]
                        .filter(Boolean)
                        .join(", ")
                }
                right={<LuDownload color={GREEN} style={{ flex: "none" }} />}
                open={() =>
                  !starting && showModal(<Ways game={game} option={option} start={(way) => start(option, way)} />)
                }
              />
            ))}
          </List>
        </>
      )}
      <Button open={back}>Về danh sách</Button>
    </>
  );
}

// ---- what is on its way

const left = (ms: number) => {
  const minutes = Math.ceil(ms / 60000);
  return minutes < 60 ? `còn ${minutes} phút` : `còn ${Math.floor(minutes / 60)} giờ ${minutes % 60} phút`;
};

const NOTES = {
  reconnecting: "Mất kết nối, đang nối lại",
  checking: "Đang kiểm tra file đã tải",
  metadata: "Đang lấy thông tin torrent",
};
const percent = (one: Loading) => `${Math.floor((one.part ?? 0) * 100)}%`;

function words(one: Loading): string {
  if (one.error) return explain(one.error);
  switch (one.step) {
    case "loading":
      return one.note ? NOTES[one.note] : one.speed ? "Đang tải" : "Đang nối";
    case "unpacking":
      return "Đang giải nén";
    case "waiting":
      return `${one.way ?? "Dịch vụ"} đang chuẩn bị file, có thể mất vài phút`;
    case "queued":
      return "Đang chờ tới lượt";
    case "paused":
      return `Đang dừng ở ${percent(one)}`;
    default:
      return jobOf(one) ? "Trình cài đã mở" : "Tải xong, chờ cài";
  }
}

interface Speed {
  line: number;
  one: number;
  many: number;
  disk: number;
  now: number;
  open: number;
  ranges: boolean;
  why: "app" | "server" | "line" | "disk" | "one-connection" | "offline" | "no-server" | "no-download";
}
const WHY: Record<Speed["why"], string> = {
  app: "Lỗi ở app: cùng file này, cùng mạng này tải thử nhanh hơn hẳn. App vừa nối lại, nếu vẫn chậm thì chụp bảng này gửi mình.",
  server: "Do máy chủ của file: mạng của bạn nhanh hơn nhiều so với tốc độ máy chủ này gửi. Thử bản khác, hoặc đổi máy chủ trong tài khoản Real-Debrid.",
  "one-connection": "Do máy chủ chỉ cho tải một luồng với file này, nên không nhanh hơn được. Thử bản khác của game.",
  line: "Do mạng: máy đang tải gần hết tốc độ mạng hiện có. Thử lại gần Wi-Fi, dùng băng tần 5 GHz hoặc cắm dây.",
  disk: "Do ổ đĩa ghi không kịp. Chọn ổ khác ở mục Nguồn, phần Nơi tải về.",
  offline: "Không vào được mạng để đo.",
  "no-server": "Máy chủ của file không trả lời. Link có thể đã hết hạn, bấm Dừng rồi Tải tiếp.",
  "no-download": "Chỉ đo được mạng và ổ đĩa vì chưa có game nào đang tải.",
};

function SpeedTest() {
  const [working, setWorking] = useState(false);
  const [found, setFound] = useState<Speed>();
  const [problem, setProblem] = useState("");
  const measure = async () => {
    setWorking(true);
    setProblem("");
    try {
      setFound(await get<Speed>("speed"));
    } catch (error) {
      setProblem(why(error));
    }
    setWorking(false);
  };
  const rate = (speed: number) => (speed ? `${size(speed)}/giây` : "Không đo được");
  return (
    <>
      <Button disabled={working} open={measure}>
        {working ? "Đang đo, khoảng 25 giây" : "Kiểm tra vì sao chậm"}
      </Button>
      {problem && <Empty>{problem}</Empty>}
      {found && !working && (
        <Card>
          <Text size={13} bold wrap>
            {WHY[found.why]}
          </Text>
          <div style={{ height: "10px" }} />
          <Facts
            list={[
              [rate(found.line), "Mạng của máy"],
              [rate(found.now), "App đang tải"],
              [rate(found.one), "File này, 1 kết nối"],
              [rate(found.many), `File này, ${found.open} kết nối`],
              [rate(found.disk), "Ổ đĩa ghi"],
              [found.ranges ? "Có" : "Không", "Cho tải nhiều luồng"],
            ]}
          />
        </Card>
      )}
    </>
  );
}

/** Where a game is on its way into Steam. */
function Steps({ one }: { one: Loading }) {
  const at = one.step === "done" ? 2 : one.step === "unpacking" ? 1 : 0;
  return (
    <div style={{ display: "flex", gap: "5px" }}>
      {["Tải", "Giải nén", "Cài", "Vào Steam"].map((name, index) => (
        <div key={name} style={{ flex: 1, minWidth: 0 }}>
          <div style={{ height: "4px", borderRadius: "2px", background: index < at ? GREEN : index === at ? ACCENT : "#ffffff1c" }} />
          <Text size={10} color={index === at ? "#fff" : index < at ? GREEN : SUB}>
            {name}
          </Text>
        </div>
      ))}
    </div>
  );
}

function Downloads({ files }: { files: () => void }) {
  const [list, problem, load] = useStore<Loading[]>("downloads", {}, 2000);
  const [state] = useStore<State>("state");
  const [working, setWorking] = useState("");
  const act = async (one: Loading, work: () => Promise<unknown>) => {
    setWorking(one.objectId);
    try {
      await work();
    } catch (error) {
      say(one.title, why(error));
    }
    setWorking("");
    load();
  };
  const cancel = (one: Loading) =>
    showModal(
      <ConfirmModal
        strTitle={one.step === "done" ? `Xóa file tải của ${one.title}?` : `Hủy tải ${one.title}?`}
        strDescription="Phần đã tải sẽ bị xóa."
        strOKButtonText="Xóa"
        strCancelButtonText="Không"
        bDestructiveWarning
        onOK={() => act(one, () => get("cancel", one))}
      />,
    );
  if (!list) return <Empty>{problem || "Đang xem"}</Empty>;
  if (!list.length) return <Empty>Chưa tải game nào. Tải xong app tự giải nén và mở trình cài.</Empty>;

  const buttons = (one: Loading) => {
    const job = jobOf(one);
    const busy = working === one.objectId;
    return (
      <Focusable style={{ display: "flex", flexWrap: "wrap", gap: "8px", marginTop: "11px" }}>
        {(one.step === "loading" || one.step === "waiting") && (
          <Button disabled={busy} icon={<LuPause />} open={() => act(one, () => get("pause", one))}>
            Dừng
          </Button>
        )}
        {(one.step === "paused" || one.step === "queued") && (
          <Button main disabled={busy} icon={<LuPlay />} open={() => act(one, () => get("resume", one))}>
            {one.step === "queued" ? "Tải trước" : "Tải tiếp"}
          </Button>
        )}
        {one.step === "done" && one.error && (
          <Button disabled={busy} open={() => act(one, () => get("unpack", one))}>
            Giải nén lại
          </Button>
        )}
        {one.step === "done" && !one.error && (
          <Button main disabled={busy} open={() => act(one, () => install(one))}>
            {job ? "Mở lại trình cài" : "Cài"}
          </Button>
        )}
        {one.step !== "unpacking" && (
          <Button disabled={busy} icon={<LuTrash2 />} open={() => cancel(one)}>
            {one.step === "done" ? "Xóa" : "Hủy"}
          </Button>
        )}
        {one.step === "done" && one.folder && (
          <Button disabled={busy} open={() => toSteam({ folder: one.folder!, game: one, done: load })}>
            Chọn file chạy
          </Button>
        )}
        {one.step === "done" && one.folder && (
          <Button
            disabled={busy}
            open={() => {
              openAt(one.folder!);
              files();
            }}
          >
            Mở thư mục
          </Button>
        )}
        {one.step === "done" && job && (
          <Button disabled={busy} open={() => act(one, () => finish(job))}>
            Đã cài xong
          </Button>
        )}
      </Focusable>
    );
  };
  const active = list.filter((one) => one.step === "loading" || one.step === "unpacking" || one.step === "waiting");
  const next = list.filter((one) => one.step === "queued" || one.step === "paused");
  const done = list.filter((one) => one.step === "done");
  const card = (one: Loading) => (
    <Card key={one.objectId}>
      <div style={line}>
        <Small game={one} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <Text size={14} bold>
            {one.title}
          </Text>
          <Text size={11} color={one.error ? AMBER : SUB} wrap>
            {[words(one), one.size ? size(one.size) : "", one.error ? "" : one.way].filter(Boolean).join(", ")}
          </Text>
        </div>
      </div>
      <div style={{ height: "10px" }} />
      {one.step === "done" ? <Steps one={one} /> : <Meter part={one.part ?? 0} />}
      {buttons(one)}
    </Card>
  );
  return (
    <>
      {active.map((one) => (
        <Card key={one.objectId} style={{ padding: 0, overflow: "hidden" }}>
          <Banner title={one.title} steam={steamOf(one)} height={124} style={{ borderRadius: 0 }}>
            <div style={{ ...line, alignItems: "flex-end" }}>
              <div style={{ flex: 1, minWidth: 0 }}>
                <Text size={16} bold>
                  {one.title}
                </Text>
                <Text size={12} color={one.error ? AMBER : "#c3c9d6"} wrap>
                  {words(one)}
                </Text>
              </div>
              <Text size={24} bold>
                {percent(one)}
              </Text>
            </div>
          </Banner>
          <Meter part={one.part ?? 0} />
          <div style={{ padding: "11px" }}>
            {one.step === "loading" && (
              <>
                {(one.speeds?.length ?? 0) > 1 && (
                  <div style={{ marginBottom: "10px" }}>
                    <Graph list={one.speeds!} />
                  </div>
                )}
                <Facts
                  list={[
                    [one.speed ? `${size(one.speed)}/giây` : "0", "Tốc độ"],
                    [one.peak ? `${size(one.peak)}/giây` : "0", "Cao nhất"],
                    [
                      one.size ? `${size(one.size * (one.part ?? 0))} / ${size(one.size)}` : percent(one),
                      "Đã tải",
                    ],
                    [one.leftMs ? left(one.leftMs).replace("còn ", "") : "Đang tính", "Còn lại"],
                    [one.way ?? "", "Tải bằng"],
                    one.way === "Torrent"
                      ? [`${one.seeds ?? 0} / ${one.peers ?? 0}`, "Nguồn chia sẻ / máy nối"]
                      : [size(state?.free ?? 0), "Ổ còn trống"],
                    ...(one.way !== "Torrent" && one.server
                      ? ([
                          [String(one.links ?? 0), "Số kết nối"],
                          [one.server, "Máy chủ"],
                        ] as [string, string][])
                      : []),
                  ]}
                />
                <div style={{ height: "11px" }} />
              </>
            )}
            <Steps one={one} />
            {buttons(one)}
          </div>
        </Card>
      ))}
      {list.length > 0 && <SpeedTest />}
      {next.length > 0 && <Head right={next.length}>Tiếp theo</Head>}
      {next.map(card)}
      {done.length > 0 && <Head right={done.length}>Tải xong</Head>}
      {done.map(card)}
      {active.length === 0 && state && (
        <Text size={11} color={SUB}>
          Ổ còn trống {size(state.free ?? 0)}
        </Text>
      )}
    </>
  );
}

// ---- the library from Hydra

function Owned({ open }: { open: (game: Found) => void }) {
  const [list, problem] = useStore<Owned[]>("library");
  const [adding, setAdding] = useState("");
  if (!list) return <Empty>{problem || "Đang xem"}</Empty>;
  if (!list.length) return <Empty>Thư viện trống. Chuyển từ PC sang, hoặc tải một game.</Empty>;
  const add = async (game: Owned) => {
    setAdding(game.objectId);
    await addGame(game, game.program!).catch((error) => say(game.title, why(error)));
    setAdding("");
  };
  const waiting = list.filter((game) => game.program && !game.inSteam && !shortcutOf(game.title));
  const rest = list.filter((game) => !waiting.includes(game));
  return (
    <>
      {waiting.length > 0 && (
        <>
          <Head right={waiting.length}>Đã cài, chưa có trong Steam</Head>
          <List>
            {waiting.map((game) => (
              <ListRow
                key={game.objectId}
                left={<Small game={game} />}
                title={game.title}
                text={adding === game.objectId ? "Đang thêm" : "Bấm để thêm vào Steam"}
                right={<LuPlus color={GREEN} style={{ flex: "none" }} />}
                open={() => !adding && add(game)}
              />
            ))}
          </List>
        </>
      )}
      <Head right={rest.length}>Thư viện</Head>
      <List>
        {rest.map((game) => (
          <ListRow
            key={game.objectId}
            left={<Small game={game} />}
            title={game.title}
            text={
              game.inSteam || shortcutOf(game.title)
                ? "Có trong Steam"
                : game.sources?.length
                  ? `Tải được từ ${game.sources.join(", ")}`
                  : "Nguồn của bạn chưa có"
            }
            color={game.inSteam || shortcutOf(game.title) || game.sources?.length ? GREEN : SUB}
            open={() => open(game)}
          />
        ))}
      </List>
    </>
  );
}

// ---- sources, account, folder

function Setup() {
  const [state, problem, load] = useStore<State>("state");
  const [working, setWorking] = useState("");
  if (!state) return <Empty>{problem || "Đang xem"}</Empty>;
  const act = async (name: string, what: string, details: object, done?: string) => {
    setWorking(name);
    try {
      await get(what, details);
      if (done) say("Tải game", done);
    } catch (error) {
      say("Tải game", why(error));
    }
    setWorking("");
    load();
  };
  return (
    <>
      <Card>
        <Text size={13} bold wrap>
          Lấy từ Hydra trên PC
        </Text>
        <Text size={12} color={SUB} wrap>
          Trên PC mở Game Hub, vào Save game, bấm Chuyển Hydra sang máy khác. Rồi bấm nút dưới: nguồn tải, thư viện và
          Real-Debrid qua hết.
        </Text>
      </Card>
      <Button main disabled={!!working} icon={<LuRefreshCw />} open={() => act("sync", "sync", {}, "Đã xem lại.")}>
        {working === "sync" ? "Đang lấy" : "Lấy từ PC và làm mới nguồn"}
      </Button>
      <Head right={state.sources.length}>Nguồn tải</Head>
      {state.sources.length > 0 && (
        <List>
          {state.sources.map((source) => (
            <ListRow
              key={source.id}
              title={source.name}
              text={source.pending ? "Đang đọc" : `${source.count.toLocaleString("vi-VN")} bản tải`}
              right={<LuTrash2 color={SUB} style={{ flex: "none" }} />}
              open={() =>
                showModal(
                  <ConfirmModal
                    strTitle={`Bỏ nguồn ${source.name}?`}
                    strDescription={source.url}
                    strOKButtonText="Bỏ"
                    strCancelButtonText="Hủy"
                    onOK={() => act(source.id, "remove-source", { id: source.id })}
                  />,
                )
              }
            />
          ))}
        </List>
      )}
      <Button
        disabled={!!working}
        icon={<LuPlus />}
        open={() =>
          showModal(
            <Typing title="Thêm nguồn tải" label="Địa chỉ của nguồn" done={(url) => act("add", "add-source", { url }, "Đã thêm nguồn.")} />,
          )
        }
      >
        {working === "add" ? "Đang đọc nguồn" : "Thêm nguồn"}
      </Button>
      <Head>Real-Debrid</Head>
      <Button
        disabled={!!working}
        open={() =>
          showModal(
            <Typing
              title="Real-Debrid"
              label="API token, lấy ở real-debrid.com/apitoken"
              secret
              done={(token) => act("debrid", "real-debrid", { token }, "Đã lưu token trên máy này.")}
            />,
          )
        }
      >
        {state.realDebrid ? "Đã có tài khoản, bấm để đổi" : "Nhập token"}
      </Button>
      <Head>Nơi tải về</Head>
      <List>
        {state.places.map((place) => (
          <ListRow
            key={place.path}
            title={place.path}
            text={`Còn trống ${size(place.free ?? 0)}`}
            right={<span style={{ color: GREEN, flex: "none" }}>{place.path === state.folder ? "Đang dùng" : ""}</span>}
            open={() => act("folder", "folder", { path: place.path })}
          />
        ))}
      </List>
    </>
  );
}

export function Store() {
  const [, setCount] = useState(0);
  const show = (next: View, game?: Found) => {
    view = next;
    opened = game;
    setCount((count) => count + 1);
  };
  const open = (game: Found) => show(view, game);
  return (
    <>
      <Tabs<View>
        value={view}
        change={show}
        options={[
          ["find", "Tìm"],
          ["loading", "Tải"],
          ["library", "Thư viện"],
          ["files", "Thư mục"],
          ["setup", "Nguồn"],
        ]}
      />
      {opened ? (
        <GameOptions key={opened.objectId} game={opened} back={() => show(view)} started={() => show("loading")} />
      ) : view === "find" ? (
        <Find open={open} />
      ) : view === "loading" ? (
        <Downloads files={() => show("files")} />
      ) : view === "library" ? (
        <Owned open={open} />
      ) : view === "files" ? (
        <Folders />
      ) : (
        <Setup />
      )}
    </>
  );
}
