import {
  ButtonItem,
  ConfirmModal,
  DialogButton,
  Field,
  Focusable,
  ModalRoot,
  Navigation,
  PanelSection,
  PanelSectionRow,
  Spinner,
  ToggleField,
  showModal,
  staticClasses,
} from "@decky/ui";
import { addEventListener, callable, definePlugin, removeEventListener, toaster } from "@decky/api";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  FaCheck,
  FaCloudDownloadAlt,
  FaCloudUploadAlt,
  FaExclamation,
  FaGamepad,
  FaGoogleDrive,
  FaSearch,
  FaSync,
} from "react-icons/fa";
import type { CSSProperties, ReactNode } from "react";

type Status =
  | "synced"
  | "local-newer"
  | "cloud-newer"
  | "conflict"
  | "local-missing"
  | "not-installed"
  | "needs-confirmation"
  | "ignored"
  | "busy"
  | "blocked";

interface Version {
  id: string;
  device: string;
  createdMs: number;
  files: number;
  size: number;
  newest: boolean;
}

interface Game {
  game: string;
  title: string;
  steamId: number | null;
  system: string;
  status: Status;
  confidence: "high" | "medium" | "low" | null;
  places: string[];
  localFiles: number;
  localSize: number;
  localModifiedMs: number;
  versions: Version[];
  message: string | null;
}

interface Outcome {
  games?: Game[];
  uploaded?: string[];
  restored?: string[];
  offline?: string | null;
  lastSyncMs?: number;
  error?: string;
}

interface Live {
  phase: "done" | "checking" | "scanning" | "uploading" | "downloading";
  title: string;
  files: number;
  size: number;
  done: number;
  total: number;
  outcome: Outcome;
}

interface Info {
  connected?: boolean;
  device?: string;
  auto?: boolean;
  error?: string;
}

interface Update {
  version?: string;
  url?: string;
  sha256?: string;
  current?: string;
  newer?: boolean;
  error?: string;
}

interface Synced {
  uploaded?: string[];
  restored?: string[];
  conflicts?: string[];
  error?: string;
}

const info = callable<[], Info>("info");
const setAuto = callable<[on: boolean], void>("set_auto");
const getLive = callable<[], { running?: boolean; live?: Live; error?: string }>("live");
const status = callable<[], Outcome>("status");
const sync = callable<[], Outcome>("sync");
const choose = callable<[game: string, system: string, version: string], { error?: string }>("choose");
const confirm = callable<[games: string[]], { error?: string }>("confirm");
const ignore = callable<[game: string], { error?: string }>("ignore");
const checkUpdate = callable<[], Update>("check_update");
const connect = callable<[], { open?: string; error?: string }>("connect");

const WORDS: Record<Status, string> = {
  synced: "Đã đồng bộ",
  "local-newer": "Save mới trên máy này",
  "cloud-newer": "Save mới trên Drive",
  conflict: "Xung đột, cần bạn chọn",
  "local-missing": "Save trên máy này đã mất",
  "not-installed": "Chưa cài game, save chờ sẵn trên Drive",
  "needs-confirmation": "Cần xác nhận đúng game",
  ignored: "Đã bỏ qua",
  busy: "Game đang chạy",
  blocked: "Chưa làm được",
};
// what needs the user comes first
const ORDER: Status[] = [
  "conflict",
  "needs-confirmation",
  "blocked",
  "local-missing",
  "busy",
  "cloud-newer",
  "local-newer",
  "synced",
  "not-installed",
  "ignored",
];

const size = (bytes: number) =>
  bytes < 1024 * 1024 ? `${Math.ceil(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
const time = (ms: number) => (ms ? new Date(ms).toLocaleString("vi-VN") : "chưa có");
function ago(ms: number): string {
  if (!ms) return "chưa lần nào";
  const minutes = Math.max(0, Math.floor((Date.now() - ms) / 60000));
  if (minutes < 1) return "vừa xong";
  if (minutes < 60) return `${minutes} phút trước`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)} giờ trước`;
  return `${Math.floor(minutes / 1440)} ngày trước`;
}

function explain(error: string): string {
  if (error.startsWith("not-connected")) return "Chưa đăng nhập Google Drive.";
  if (error.includes("client_secret")) return "Chưa thấy file client_secret….json trong thư mục Downloads.";
  if (error.startsWith("busy:")) return "Đang đồng bộ, thử lại sau.";
  return error;
}

// ---- how it looks

const GREEN = "#4fd18b";
const BLUE = "#4aa8ff";
const AMBER = "#ffb84d";
const RED = "#ff6472";
const GREY = "#8b95a5";

const COLORS: Record<Status, string> = {
  synced: GREEN,
  "local-newer": BLUE,
  "cloud-newer": BLUE,
  conflict: RED,
  "local-missing": AMBER,
  "not-installed": GREY,
  "needs-confirmation": AMBER,
  ignored: GREY,
  busy: BLUE,
  blocked: AMBER,
};
const NEEDS_USER: Status[] = ["conflict", "needs-confirmation", "blocked", "local-missing"];

const CSS = `
@keyframes gamehub-spin { to { transform: rotate(360deg); } }
@keyframes gamehub-slide { from { transform: translateX(-100%); } to { transform: translateX(350%); } }
.gamehub-spin { animation: gamehub-spin 1.2s linear infinite; }
.gamehub-slide { animation: gamehub-slide 1.4s ease-in-out infinite; }
`;

const row: CSSProperties = { display: "flex", alignItems: "center", gap: "10px" };
const oneLine: CSSProperties = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" };
const minor: CSSProperties = { fontSize: "11px", lineHeight: "15px", color: "#aab4c3" };

/** `part` is 0 to 1, or undefined while the length isn't known. */
function Bar({ part, color }: { part?: number; color: string }) {
  return (
    <div style={{ height: "6px", borderRadius: "3px", background: "#ffffff1f", overflow: "hidden" }}>
      {part === undefined ? (
        <div
          className="gamehub-slide"
          style={{ height: "100%", width: "30%", borderRadius: "3px", background: color }}
        />
      ) : (
        <div
          style={{
            height: "100%",
            width: `${Math.max(3, part * 100)}%`,
            borderRadius: "3px",
            background: color,
            transition: "width .4s",
          }}
        />
      )}
    </div>
  );
}

/** What goes on, in one look. */
function Hero(props: {
  color: string;
  icon: ReactNode;
  spin?: boolean;
  title: string;
  text: string;
  detail?: string;
  children?: ReactNode;
}) {
  return (
    <div
      style={{
        padding: "12px",
        borderRadius: "12px",
        background: `linear-gradient(135deg, ${props.color}40, #1a212d 65%)`,
        border: `1px solid ${props.color}55`,
        display: "flex",
        flexDirection: "column",
        gap: "10px",
      }}
    >
      <div style={row}>
        <div
          style={{
            width: "36px",
            height: "36px",
            flex: "none",
            borderRadius: "50%",
            background: props.color,
            color: "#0e141b",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: "17px",
          }}
        >
          <div className={props.spin ? "gamehub-spin" : undefined} style={{ display: "flex" }}>
            {props.icon}
          </div>
        </div>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: "15px", lineHeight: "19px", fontWeight: 700, color: "#fff" }}>{props.title}</div>
          <div style={{ ...minor, ...oneLine }}>{props.text}</div>
        </div>
      </div>
      {props.children}
      {props.detail && <div style={minor}>{props.detail}</div>}
    </div>
  );
}

function LiveHero({ live }: { live: Live }) {
  if (live.phase === "checking" || live.phase === "scanning") {
    const checking = live.phase === "checking";
    return (
      <Hero
        color={BLUE}
        icon={checking ? <FaGoogleDrive /> : <FaSearch />}
        title={checking ? "Đang xem trên Drive" : "Đang tìm save"}
        text={checking ? "Xem máy khác đã gửi gì" : "Tìm trong mọi game trên máy này"}
      >
        <Bar color={BLUE} />
      </Hero>
    );
  }
  const up = live.phase === "uploading";
  return (
    <Hero
      color={BLUE}
      icon={up ? <FaCloudUploadAlt /> : <FaCloudDownloadAlt />}
      title={`${up ? "Đang tải lên" : "Đang lấy về"} ${live.done + 1}/${live.total}`}
      text={live.title}
      detail={`${live.files} file, ${size(live.size)}. Lần đầu có thể lâu, bạn cứ để máy bật.`}
    >
      <Bar part={live.done / Math.max(1, live.total)} color={BLUE} />
    </Hero>
  );
}

function Stat({ value, label, color }: { value: number; label: string; color: string }) {
  return (
    <div style={{ flex: 1, padding: "8px 4px", borderRadius: "10px", background: "#ffffff0d", textAlign: "center" }}>
      <div style={{ fontSize: "19px", lineHeight: "23px", fontWeight: 700, color }}>{value}</div>
      <div style={{ ...minor, fontSize: "10px" }}>{label}</div>
    </div>
  );
}

/** The store's picture of a game, or a gamepad. */
function Cover({ game }: { game: Game }) {
  const [failed, setFailed] = useState(false);
  const box: CSSProperties = {
    width: "72px",
    height: "34px",
    flex: "none",
    borderRadius: "5px",
    background: "#ffffff14",
    objectFit: "cover",
  };
  if (!game.steamId || failed) {
    return (
      <div style={{ ...box, display: "flex", alignItems: "center", justifyContent: "center", color: GREY }}>
        <FaGamepad />
      </div>
    );
  }
  return (
    <img
      src={`https://cdn.cloudflare.steamstatic.com/steam/apps/${game.steamId}/header.jpg`}
      loading="lazy"
      style={box}
      onError={() => setFailed(true)}
    />
  );
}

function GameRow({ game, moving, open }: { game: Game; moving: boolean; open: () => void }) {
  const [focused, setFocused] = useState(false);
  const color = moving ? BLUE : COLORS[game.status];
  const when = game.localFiles ? game.localModifiedMs : (game.versions[0]?.createdMs ?? 0);
  return (
    <Focusable
      onActivate={open}
      onClick={open}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{
        ...row,
        padding: "7px",
        marginBottom: "6px",
        borderRadius: "10px",
        borderLeft: `3px solid ${color}`,
        background: focused ? "#ffffff2e" : "#ffffff0d",
        cursor: "pointer",
      }}
    >
      <Cover game={game} />
      <div style={{ minWidth: 0, flex: 1 }}>
        <div style={{ ...oneLine, fontSize: "13px", lineHeight: "17px", fontWeight: 600, color: "#fff" }}>
          {game.title}
        </div>
        <div style={{ ...minor, ...oneLine, color }}>{moving ? "Đang chuyển…" : WORDS[game.status]}</div>
        <div style={{ ...minor, ...oneLine, fontSize: "10px" }}>
          {ago(when)}
          {game.system === "linux" ? ", bản Linux" : ""}
        </div>
      </div>
    </Focusable>
  );
}

const say = (title: string, body: string) => toaster.toast({ title, body });

function GameModal({ game, closeModal, done }: { game: Game; closeModal?: () => void; done: () => void }) {
  const [working, setWorking] = useState(false);
  const act = async (work: Promise<{ error?: string }>, text: string) => {
    setWorking(true);
    const answer = await work.catch((error) => ({ error: String(error) }));
    setWorking(false);
    say(game.title, answer?.error ? explain(answer.error) : text);
    if (!answer?.error) {
      closeModal?.();
      done();
    }
  };
  const ask = (version: Version | null) =>
    showModal(
      <ConfirmModal
        strTitle={game.title}
        strDescription={
          version
            ? `Dùng save từ ${version.device}, ${time(version.createdMs)}? Save hiện tại trên máy này được giữ lại trên Drive.`
            : "Dùng save trên máy này làm bản mới nhất? Các bản khác vẫn còn trên Drive."
        }
        strOKButtonText="Dùng bản này"
        strCancelButtonText="Hủy"
        onOK={() => act(choose(game.game, game.system, version?.id ?? ""), "Đã chọn xong.")}
      />,
    );
  const unlinked = game.status === "needs-confirmation" || game.status === "ignored";
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{game.title}</div>
      <div>
        {WORDS[game.status]}
        {game.message ? `: ${game.message}` : ""}
      </div>
      {game.places.map((place) => (
        <div key={place} style={{ fontSize: "0.75em", opacity: 0.7, wordBreak: "break-all" }}>
          {place}
        </div>
      ))}
      {working && <Spinner style={{ height: "2em" }} />}
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "8px", marginTop: "12px" }}>
        {unlinked && (
          <DialogButton disabled={working} onClick={() => act(confirm([game.game]), "Đã xác nhận.")}>
            Đúng là save của game này
          </DialogButton>
        )}
        {!unlinked && game.localFiles > 0 && (
          <DialogButton disabled={working} onClick={() => ask(null)}>
            Máy này: {time(game.localModifiedMs)}, {size(game.localSize)}
          </DialogButton>
        )}
        {!unlinked &&
          game.versions.slice(0, 20).map((version) => (
            <DialogButton key={version.id} disabled={working} onClick={() => ask(version)}>
              {version.newest ? "★ " : ""}
              {version.device}: {time(version.createdMs)}, {size(version.size)}
            </DialogButton>
          ))}
        {game.status !== "ignored" && (
          <DialogButton disabled={working} onClick={() => act(ignore(game.game), "Đã bỏ qua.")}>
            Không đồng bộ game này
          </DialogButton>
        )}
      </Focusable>
    </ModalRoot>
  );
}

// Decky Loader's own installer: it asks the user, checks the hash, and
// replaces the plugin
const INSTALL_AS_UPDATE = 2;
function installUpdate(update: Update): Promise<void> {
  const backend = (window as any).DeckyBackend;
  if (!backend?.call) return Promise.reject(new Error("no installer"));
  return backend.call(
    "utilities/install_plugin",
    update.url,
    "Game Hub",
    update.version,
    update.sha256,
    INSTALL_AS_UPDATE,
  );
}

function useUpdate() {
  const [update, setUpdate] = useState<Update>();
  const check = useCallback(async () => {
    setUpdate(undefined);
    setUpdate(await checkUpdate().catch((error) => ({ error: String(error) })));
  }, []);
  useEffect(() => {
    check();
  }, [check]);
  const press = async () => {
    if (!update?.newer) return check();
    try {
      await installUpdate(update);
    } catch {
      say("Game Hub", "Không mở được trình cài của Decky. Hãy cài lại từ file zip.");
    }
  };
  return { update, press };
}

/** A new version, first on the page. */
function NewVersion({ update, press }: ReturnType<typeof useUpdate>) {
  if (!update?.newer) return null;
  return (
    <PanelSection>
      <PanelSectionRow>
        <ButtonItem layout="below" description="Decky sẽ hỏi lại trước khi cài." onClick={press}>
          Cập nhật lên {update.version}
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}

function Updates({ update, press }: ReturnType<typeof useUpdate>) {
  const words = !update
    ? "Đang kiểm tra…"
    : update.error
      ? "Không kiểm tra được. Xem lại mạng."
      : update.newer
        ? `Có bản ${update.version}.`
        : "Đang dùng bản mới nhất.";
  return (
    <PanelSection title="Cập nhật">
      <PanelSectionRow>
        <Field label={`Phiên bản ${update?.current ?? ""}`} description={words} />
      </PanelSectionRow>
      <PanelSectionRow>
        <ButtonItem layout="below" disabled={!update} onClick={press}>
          {update?.newer ? `Cập nhật lên ${update.version}` : "Kiểm tra cập nhật"}
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}

function Content() {
  const updates = useUpdate();
  const [about, setAbout] = useState<Info>();
  const [outcome, setOutcome] = useState<Outcome>();
  const [working, setWorking] = useState(false);

  const load = useCallback(async (work: () => Promise<Outcome>) => {
    setWorking(true);
    try {
      setOutcome(await work());
    } catch (error) {
      setOutcome({ error: String(error) });
    }
    setWorking(false);
  }, []);
  const [live, setLive] = useState<Live>();
  const running = useRef(false);
  // the background sync may be at work: show it instead of waiting for it
  const look = useCallback(async () => {
    const now = await getLive().catch(() => undefined);
    running.current = !!now?.running && !!now.live && now.live.phase !== "done";
    setLive(running.current ? now?.live : undefined);
    if (running.current && now?.live?.outcome.games?.length) setOutcome(now.live.outcome);
    return running.current;
  }, []);
  const refresh = useCallback(async () => {
    const next = await info();
    setAbout(next);
    if (next.connected && !(await look())) await load(status);
  }, [load, look]);

  useEffect(() => {
    refresh();
    const connected = addEventListener<[{ error?: string | null }]>("connected", ({ error }) => {
      say("Google Drive", error ? explain(error) : "Đã đăng nhập.");
      refresh();
    });
    const synced = addEventListener<[Synced]>("synced", () => refresh());
    const timer = setInterval(async () => {
      const before = running.current;
      if (!(await look()) && before) refresh();
    }, 2000);
    return () => {
      clearInterval(timer);
      removeEventListener("connected", connected);
      removeEventListener("synced", synced);
    };
  }, [refresh, look]);

  if (!about) return <Spinner style={{ height: "3em" }} />;

  const signIn = async () => {
    const answer = await connect();
    if (answer.open) {
      Navigation.CloseSideMenus();
      Navigation.NavigateToExternalWeb(answer.open);
    } else {
      say("Google Drive", explain(answer.error ?? "Không mở được trang đăng nhập."));
    }
  };

  if (!about.connected) {
    return (
      <>
        <style>{CSS}</style>
        <NewVersion {...updates} />
        <PanelSection>
          <PanelSectionRow>
            <Hero
              color={BLUE}
              icon={<FaGoogleDrive />}
              title="Nối Google Drive"
              text="Để save theo bạn qua mọi máy"
              detail="Chép file client_secret….json vào thư mục Downloads trên máy này, rồi bấm Đăng nhập."
            />
          </PanelSectionRow>
          <PanelSectionRow>
            <ButtonItem layout="below" onClick={signIn}>
              Đăng nhập Google Drive
            </ButtonItem>
          </PanelSectionRow>
        </PanelSection>
        <Updates {...updates} />
      </>
    );
  }

  const games = [...(outcome?.games ?? [])].sort(
    (a, b) => ORDER.indexOf(a.status) - ORDER.indexOf(b.status) || a.title.localeCompare(b.title),
  );
  const problem = live ? undefined : (outcome?.error ?? outcome?.offline);
  const sure = games
    .filter((game) => game.status === "needs-confirmation" && game.confidence === "medium")
    .map((game) => game.game);
  const confirmAll = async () => {
    const answer = await confirm(sure);
    if (answer?.error) say("Game Hub", explain(answer.error));
    await load(sync);
  };
  const waiting = games.filter((game) => NEEDS_USER.includes(game.status));
  const others = games.filter((game) => !NEEDS_USER.includes(game.status));
  const synced = games.filter((game) => game.status === "synced").length;
  const busy = working || !!live;
  const list = (some: Game[]) =>
    some.map((game) => (
      <GameRow
        key={`${game.game}/${game.system}`}
        game={game}
        moving={!!live?.total && live.title === game.title && game.status !== "synced"}
        open={() => showModal(<GameModal game={game} done={refresh} />)}
      />
    ));
  let hero: ReactNode;
  if (live) {
    hero = <LiveHero live={live} />;
  } else if (working) {
    hero = (
      <Hero color={BLUE} icon={<FaSync />} spin title="Đang quét save" text="Chờ một chút">
        <Bar color={BLUE} />
      </Hero>
    );
  } else if (problem) {
    hero = (
      <Hero
        color={AMBER}
        icon={<FaExclamation />}
        title="Chưa đồng bộ được"
        text="Bấm nút dưới để thử lại"
        detail={explain(problem)}
      />
    );
  } else if (waiting.length) {
    hero = (
      <Hero
        color={AMBER}
        icon={<FaExclamation />}
        title={`${waiting.length} game cần bạn xem`}
        text={`Đồng bộ ${ago(outcome?.lastSyncMs ?? 0)}`}
      />
    );
  } else {
    hero = (
      <Hero
        color={GREEN}
        icon={<FaCheck />}
        title={games.length ? "Mọi save đều mới nhất" : "Chưa thấy save nào"}
        text={`Đồng bộ ${ago(outcome?.lastSyncMs ?? 0)}`}
      />
    );
  }
  return (
    <>
      <style>{CSS}</style>
      <NewVersion {...updates} />
      <PanelSection>
        <PanelSectionRow>{hero}</PanelSectionRow>
        <PanelSectionRow>
          <div style={{ display: "flex", gap: "6px", marginTop: "8px" }}>
            <Stat value={games.length} label="Có save" color="#fff" />
            <Stat value={synced} label="Đã đồng bộ" color={GREEN} />
            <Stat value={waiting.length} label="Cần xem" color={waiting.length ? AMBER : "#fff"} />
          </div>
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem layout="below" disabled={busy} onClick={() => load(sync)}>
            <span style={{ ...row, justifyContent: "center", gap: "8px" }}>
              <FaSync className={busy ? "gamehub-spin" : undefined} />
              {busy ? "Đang đồng bộ…" : "Đồng bộ ngay"}
            </span>
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <ToggleField
            label="Tự động"
            description="Khi đóng game và mỗi 10 phút"
            checked={about.auto ?? true}
            onChange={async (on) => {
              setAbout({ ...about, auto: on });
              await setAuto(on);
            }}
          />
        </PanelSectionRow>
      </PanelSection>
      {waiting.length > 0 && (
        <PanelSection title={`Cần bạn xem (${waiting.length})`}>
          {sure.length > 1 && (
            <PanelSectionRow>
              <ButtonItem
                layout="below"
                disabled={busy}
                description="Save nằm đúng chỗ, nhưng game đã gỡ hoặc không rõ cài từ đâu."
                onClick={confirmAll}
              >
                Đưa cả {sure.length} save lên Drive
              </ButtonItem>
            </PanelSectionRow>
          )}
          {list(waiting)}
        </PanelSection>
      )}
      {others.length > 0 && <PanelSection title={`Game (${others.length})`}>{list(others)}</PanelSection>}
      <Updates {...updates} />
    </>
  );
}

export default definePlugin(() => {
  // the panel is closed most of the time: these are said from here
  let told = "";
  const synced = addEventListener<[Synced]>("synced", ({ uploaded = [], restored = [], conflicts = [] }) => {
    if (restored.length) say("Đã lấy save mới", restored.join(", "));
    if (uploaded.length) say("Đã tải save lên Drive", uploaded.join(", "));
    const now = conflicts.join(", ");
    if (now && now !== told) say("Save xung đột, cần bạn chọn", now);
    told = now;
  });
  return {
    name: "Game Hub",
    titleView: <div className={staticClasses.Title}>Game Hub</div>,
    content: <Content />,
    icon: <FaCloudUploadAlt />,
    onDismount: () => removeEventListener("synced", synced),
  };
});
