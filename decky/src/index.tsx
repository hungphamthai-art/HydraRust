import {
  ButtonItem,
  Field,
  Navigation,
  PanelSection,
  PanelSectionRow,
  Spinner,
  ToggleField,
  showModal,
  staticClasses,
} from "@decky/ui";
import { addEventListener, definePlugin, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useRef, useState } from "react";
import { FaBroom, FaCheck, FaCloudUploadAlt, FaExclamation, FaGoogleDrive, FaSync } from "react-icons/fa";
import type { ReactNode } from "react";

import { CleanModal } from "./clean";
import { FindCard, GameModal, MissingModal, PathRow, UnknownModal } from "./places";
import { PlaySection, PlaySettings, patchGamePage } from "./play";
import { TrophySection } from "./trophies";
import { startSteamTime } from "./steamtime";
import {
  Playing,
  nowPlaying,
  describePlaying,
  Finding,
  Game,
  Outcome,
  Live,
  Info,
  Update,
  Synced,
  info,
  setAuto,
  getLive,
  status,
  sync,
  confirm,
  checkUpdate,
  downloadUpdate,
  connect,
  ORDER,
  size,
  ago,
  explain,
  GREEN,
  BLUE,
  AMBER,
  GREY,
  NEEDS_USER,
  CSS,
  row,
  Bar,
  Hero,
  LiveHero,
  Stat,
  GameRow,
  say,
} from "./shared";

// Decky Loader's own installer: it asks the user, checks the hash, and
// replaces the plugin
const INSTALL_AS_UPDATE = 2;
function installUpdate(update: Update, path: string): Promise<void> {
  const backend = (window as any).DeckyBackend;
  if (!backend?.call) return Promise.reject(new Error("no installer"));
  return backend.call(
    "utilities/install_plugin",
    `file://${path}`,
    "Game Hub",
    update.version,
    update.sha256,
    INSTALL_AS_UPDATE,
  );
}

function useUpdate() {
  const [update, setUpdate] = useState<Update>();
  /** 0 to 1 while the new version comes down. */
  const [part, setPart] = useState<number>();
  useEffect(() => {
    const listener = addEventListener<[{ done: number; total: number }]>("updating", ({ done, total }) =>
      setPart(total ? done / total : 0),
    );
    return () => removeEventListener("updating", listener);
  }, []);
  const check = useCallback(async () => {
    setUpdate(undefined);
    setUpdate(await checkUpdate().catch((error) => ({ error: String(error) })));
  }, []);
  useEffect(() => {
    check();
  }, [check]);
  const press = async () => {
    if (!update?.newer) return check();
    if (part !== undefined) return;
    setPart(0);
    const answer = await downloadUpdate().catch((error) => ({ error: String(error), path: undefined }));
    setPart(undefined);
    if (!answer.path) {
      say("Game Hub", "Chưa tải xong bản mới. Bấm lại để tải tiếp.");
      return;
    }
    try {
      await installUpdate(update, answer.path);
    } catch {
      say("Game Hub", "Không mở được trình cài của Decky. Hãy cài lại từ file zip.");
    }
  };
  return { update, press, part };
}

/** A new version, first on the page. */
function NewVersion({ update, press, part }: ReturnType<typeof useUpdate>) {
  if (!update?.newer) return null;
  if (part !== undefined) {
    return (
      <PanelSection>
        <PanelSectionRow>
          <Hero
            color={BLUE}
            icon={<FaSync />}
            spin
            title={`Đang tải bản ${update.version}`}
            text={`${Math.round(part * 100)}%. Xong thì Decky hỏi cài.`}
          >
            <Bar part={part} color={BLUE} />
          </Hero>
        </PanelSectionRow>
      </PanelSection>
    );
  }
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

function Updates({ update, press, part }: ReturnType<typeof useUpdate>) {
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
        <ButtonItem layout="below" disabled={!update || part !== undefined} onClick={press}>
          {update?.newer ? `Cập nhật lên ${update.version}` : "Kiểm tra cập nhật"}
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}

/** The game that runs, and how its save is. */
function PlayingCard() {
  const [now, setNow] = useState<Playing | null>(null);
  useEffect(() => {
    nowPlaying().then(setNow, () => undefined);
    const listener = addEventListener<[Playing]>("game", (game) => setNow(game.step === "closed" ? null : game));
    return () => removeEventListener("game", listener);
  }, []);
  if (!now) return null;
  const color = { ready: GREEN, found: GREEN, written: BLUE, searching: BLUE }[now.step as string] ?? AMBER;
  return (
    <PanelSection title="Đang chơi">
      <PanelSectionRow>
        <Hero
          color={color}
          icon={now.step === "searching" ? <FaSync /> : color === AMBER ? <FaExclamation /> : <FaCheck />}
          spin={now.step === "searching"}
          title={now.title}
          text={now.files ? `${now.files} file save` : "Chưa thấy save"}
          detail={describePlaying(now)}
        />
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
  const known = useRef(false);
  // the background sync may be at work: show it instead of waiting for it
  const look = useCallback(async () => {
    const now = await getLive().catch(() => undefined);
    running.current = !!now?.running && !!now.live && now.live.phase !== "done";
    setLive(running.current ? now?.live : undefined);
    const found = now?.live?.outcome;
    if (found?.games?.length || found?.lastSyncMs) {
      known.current = true;
      setOutcome(found);
    }
    return running.current;
  }, []);
  const refresh = useCallback(async () => {
    const next = await info();
    setAbout(next);
    // what was found before; the background looks at what is new
    if (next.connected && !(await look()) && !known.current) await load(status);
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
        <PlaySection />
        <PlaySettings />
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
  const missing = (outcome?.withoutSaves ?? []).filter((game) => !game.inRegistry);
  missing.sort((a, b) => b.suggested.length - a.suggested.length || a.title.localeCompare(b.title));
  const unknown = outcome?.unknown ?? [];
  const suggested = missing.filter((game) => game.suggested.length > 0).length;
  const waiting = games.filter((game) => NEEDS_USER.includes(game.status));
  const needed = waiting.length + suggested;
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
  } else if (needed) {
    hero = (
      <Hero
        color={AMBER}
        icon={<FaExclamation />}
        title={`${needed} game cần bạn xem`}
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
      <FindCard done={refresh} />
      <PlayingCard />
      <PanelSection>
        <PanelSectionRow>{hero}</PanelSectionRow>
        <PanelSectionRow>
          <div style={{ display: "flex", gap: "6px", marginTop: "8px" }}>
            <Stat value={games.length} label="Có save" color="#fff" />
            <Stat value={synced} label="Đã đồng bộ" color={GREEN} />
            <Stat value={needed} label="Cần xem" color={needed ? AMBER : "#fff"} />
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
      <PlaySection />
      <TrophySection />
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
      {missing.length > 0 && (
        <PanelSection title={`Chưa thấy save (${missing.length})`}>
          {missing.map((game) => (
            <PathRow
              key={game.game}
              color={game.suggested.length ? AMBER : GREY}
              title={game.title}
              text={game.suggested.length ? "Có chỗ khả nghi, bấm để xem" : "Bấm để tìm hoặc chọn chỗ lưu"}
              open={() => showModal(<MissingModal game={game} done={refresh} />)}
            />
          ))}
        </PanelSection>
      )}
      {unknown.length > 0 && (
        <PanelSection title={`Save chưa rõ của game nào (${unknown.length})`}>
          {unknown.slice(0, 30).map((save) => (
            <PathRow
              key={save.path}
              color={GREY}
              title={save.maybe ? `${save.name} (có thể là ${save.maybe})` : save.name}
              text={`${save.files} file, ${size(save.size)}, ${ago(save.modifiedMs)}`}
              open={() => showModal(<UnknownModal save={save} games={games} missing={missing} done={refresh} />)}
            />
          ))}
        </PanelSection>
      )}
      <PanelSection title="Dọn dẹp máy">
        <PanelSectionRow>
          <ButtonItem
            layout="below"
            description="Xóa compatdata và shader cache thừa của game đã gỡ. Save được đưa lên Drive trước."
            onClick={() => showModal(<CleanModal />)}
          >
            <span style={{ ...row, justifyContent: "center", gap: "8px" }}>
              <FaBroom /> Xem có thể dọn gì
            </span>
          </ButtonItem>
        </PanelSectionRow>
      </PanelSection>
      <PlaySettings />
      <Updates {...updates} />
    </>
  );
}

export default definePlugin(() => {
  // the panel is closed most of the time: these are said from here
  let told = "";
  let foundTold = "";
  const synced = addEventListener<[Synced]>(
    "synced",
    ({ uploaded = [], restored = [], conflicts = [], found = [] }) => {
      if (restored.length) say("Đã lấy save mới", restored.join(", "));
      if (uploaded.length) say("Đã tải save lên Drive", uploaded.join(", "));
      const now = conflicts.join(", ");
      if (now && now !== told) say("Save xung đột, cần bạn chọn", now);
      told = now;
      const places = found.join(", ");
      if (places && places !== foundTold) say("Thấy chỗ có vẻ là save", `${places}. Mở Game Hub để xác nhận.`);
      foundTold = places;
    },
  );
  const finding = addEventListener<[Finding]>("finding", ({ step, title }) => {
    if (step === "waiting") say(title, "Sẵn sàng. Mở game và lưu một lần.");
    if (step === "found") say(title, "Đã tìm thấy save. Bạn có thể đóng game.");
    if (step === "nothing") say(title, "Chưa thấy save. Mở Game Hub để tự chọn.");
  });
  const playing = addEventListener<[Playing]>("game", (game) => {
    const text = describePlaying(game);
    if (text) say(game.title, text);
  });
  const reached = addEventListener<[{ game: string; earlier: boolean; trophies: { title: string }[] }]>(
    "reached",
    ({ game, earlier, trophies }) => {
      if (earlier) say(game, `Tìm thấy ${trophies.length} thành tựu bạn đã đạt từ trước.`);
      else trophies.slice(0, 3).forEach((one) => say(`Mở khóa: ${one.title}`, game));
    },
  );
  const stopSteamTime = startSteamTime();
  const unpatch = patchGamePage();
  return {
    name: "Game Hub",
    titleView: <div className={staticClasses.Title}>Game Hub</div>,
    content: <Content />,
    icon: <FaCloudUploadAlt />,
    onDismount: () => {
      removeEventListener("synced", synced);
      removeEventListener("finding", finding);
      removeEventListener("game", playing);
      removeEventListener("reached", reached);
      stopSteamTime();
      unpatch();
    },
  };
});
