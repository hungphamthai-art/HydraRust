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
import { useCallback, useEffect, useState } from "react";
import { FaCloudUploadAlt } from "react-icons/fa";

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
  system: string;
  status: Status;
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

interface Info {
  connected?: boolean;
  device?: string;
  auto?: boolean;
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
const status = callable<[], Outcome>("status");
const sync = callable<[], Outcome>("sync");
const choose = callable<[game: string, system: string, version: string], { error?: string }>("choose");
const confirm = callable<[game: string], { error?: string }>("confirm");
const ignore = callable<[game: string], { error?: string }>("ignore");
const connect = callable<[], { open?: string; error?: string }>("connect");

const WORDS: Record<Status, string> = {
  synced: "Đã đồng bộ",
  "local-newer": "Save mới trên máy này",
  "cloud-newer": "Save mới trên Drive",
  conflict: "Xung đột, cần bạn chọn",
  "local-missing": "Save trên máy này đã mất",
  "not-installed": "Chưa cài game",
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

function explain(error: string): string {
  if (error.startsWith("not-connected")) return "Chưa đăng nhập Google Drive.";
  if (error.includes("client_secret")) return "Chưa thấy file client_secret….json trong thư mục Downloads.";
  if (error.startsWith("busy:")) return "Đang đồng bộ, thử lại sau.";
  return error;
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
          <DialogButton disabled={working} onClick={() => act(confirm(game.game), "Đã xác nhận.")}>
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

function Content() {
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
  const refresh = useCallback(async () => {
    const next = await info();
    setAbout(next);
    if (next.connected) await load(status);
  }, [load]);

  useEffect(() => {
    refresh();
    const connected = addEventListener<[{ error?: string | null }]>("connected", ({ error }) => {
      say("Google Drive", error ? explain(error) : "Đã đăng nhập.");
      refresh();
    });
    const synced = addEventListener<[Synced]>("synced", () => refresh());
    return () => {
      removeEventListener("connected", connected);
      removeEventListener("synced", synced);
    };
  }, [refresh]);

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
      <PanelSection title="Google Drive">
        <PanelSectionRow>
          <Field
            label="Chưa đăng nhập"
            description="Chép file client_secret….json của bạn vào thư mục Downloads trên máy này, rồi bấm Đăng nhập."
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem layout="below" onClick={signIn}>
            Đăng nhập Google Drive
          </ButtonItem>
        </PanelSectionRow>
      </PanelSection>
    );
  }

  const games = [...(outcome?.games ?? [])].sort(
    (a, b) => ORDER.indexOf(a.status) - ORDER.indexOf(b.status) || a.title.localeCompare(b.title),
  );
  const problem = outcome?.error ?? outcome?.offline;
  return (
    <>
      <PanelSection title="Đồng bộ save">
        <PanelSectionRow>
          <ToggleField
            label="Tự động"
            description="Đồng bộ khi đóng game và mỗi 10 phút."
            checked={about.auto ?? true}
            onChange={async (on) => {
              setAbout({ ...about, auto: on });
              await setAuto(on);
            }}
          />
        </PanelSectionRow>
        <PanelSectionRow>
          <ButtonItem layout="below" disabled={working} onClick={() => load(sync)}>
            {working ? "Đang quét…" : "Quét và đồng bộ ngay"}
          </ButtonItem>
        </PanelSectionRow>
        <PanelSectionRow>
          <Field label="Lần cuối" description={problem ? explain(problem) : undefined}>
            {time(outcome?.lastSyncMs ?? 0)}
          </Field>
        </PanelSectionRow>
      </PanelSection>
      <PanelSection title={`Game có save (${games.length})`}>
        {games.map((game) => (
          <PanelSectionRow key={`${game.game}/${game.system}`}>
            <ButtonItem
              layout="below"
              description={WORDS[game.status]}
              onClick={() => showModal(<GameModal game={game} done={refresh} />)}
            >
              {game.title}
              {game.system === "linux" ? " (Linux)" : ""}
            </ButtonItem>
          </PanelSectionRow>
        ))}
      </PanelSection>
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
