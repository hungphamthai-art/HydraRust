import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { DialogButton, Focusable, ModalRoot, Navigation, showModal, staticClasses } from "@decky/ui";
import { FileSelectionType, addEventListener, callable, openFilePicker, removeEventListener } from "@decky/api";

import { RUNNER_NAME, notify } from "./data";
import { shortcutOf } from "./kit";
import { explain, say, size } from "./shared";

/**
 * From a finished download to a game in Steam. Steam runs the installer, with
 * Proton and in the prefix the game will have: only what Steam starts gets
 * the screen in Gaming Mode.
 */

export interface StoreGame {
  shop: string;
  objectId: string;
  title: string;
}
interface Plan {
  installer?: string;
  program?: string;
  programs?: string[];
  cleaned?: boolean;
  error?: string;
}
interface Job extends StoreGame {
  app: number;
  since: number;
  /** The folder it was told to install into, without questions. */
  to?: string;
}
type Pictures = Partial<Record<"tall" | "hero" | "logo" | "wide", [data: string, kind: "jpg" | "png"]>>;

export const ask = callable<[what: string, details: object], any>("store");
const getArt = callable<[steam: number], Pictures>("art");
const steam = () => (window as any).SteamClient;

// ---- the installers that run: also known after Steam restarted

const JOBS = "gamehub-installers";
export function jobs(): Job[] {
  try {
    return JSON.parse(localStorage.getItem(JOBS) ?? "[]");
  } catch {
    return [];
  }
}
const setJobs = (list: Job[]) => localStorage.setItem(JOBS, JSON.stringify(list));
export const jobOf = (game: StoreGame) => jobs().find((one) => one.objectId === game.objectId && one.shop === game.shop);

// ---- Steam

const KINDS = { tall: 0, hero: 1, logo: 2, wide: 3 } as const;
const quoted = (path: string) => `"${path}"`;
const folder = (path: string) => path.slice(0, path.lastIndexOf("/"));
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
/** Steam's long number of a shortcut. */
const gameId = (id: number) => ((BigInt(id >>> 0) << 32n) | 0x02000000n).toString();

/** Newest first: GE-Proton10-4 before GE-Proton9-27. */
const newer = (a: string, b: string) => b.localeCompare(a, undefined, { numeric: true });

async function useProton(id: number): Promise<void> {
  const { Apps } = steam();
  try {
    const tools: { strToolName: string }[] = (await Apps.GetAvailableCompatTools(id)) ?? [];
    const names = tools.map((tool) => tool.strToolName);
    const pick =
      names.filter((name) => /^GE-Proton/i.test(name)).sort(newer)[0] ??
      names.find((name) => name === "proton_experimental") ??
      names.filter((name) => /^proton/i.test(name)).sort(newer)[0];
    if (pick) Apps.SpecifyCompatTool(id, pick);
  } catch (error) {
    console.warn("[Game Hub] Proton", error);
  }
}

const QUIET = "/SUPPRESSMSGBOXES";

/** The game's place in Steam, made when there is none; it runs `program`. */
async function shortcut(name: string, program: string, known?: number, options?: string): Promise<number> {
  const { Apps } = steam();
  let id = known ?? shortcutOf(name);
  if (!id) {
    id = (await Apps.AddShortcut(name, program, folder(program), "")) as number;
    // Steam names it after the file at first, and takes a moment
    await wait(700);
    Apps.SetShortcutName(id, name);
    if (/\.exe$/i.test(program)) await useProton(id);
  }
  Apps.SetShortcutExe(id, quoted(program));
  Apps.SetShortcutStartDir(id, quoted(folder(program)));
  // a game never starts with what its installer was told
  const before: string = (window as any).appDetailsStore?.GetAppDetails?.(id)?.strLaunchOptions ?? "";
  const stale = before.includes(QUIET) || jobs().some((one) => one.app === id && one.to);
  if (options !== undefined || stale) {
    Apps.SetAppLaunchOptions(id, options ?? "");
    Apps.SetShortcutLaunchOptions?.(id, options ?? "");
  }
  await wait(500);
  return id;
}

async function addPictures(id: number, number: number): Promise<void> {
  const pictures = await getArt(number).catch(() => ({}) as Pictures);
  for (const [name, kind] of Object.entries(KINDS)) {
    const picture = pictures[name as keyof typeof KINDS];
    if (picture) await steam().Apps.SetCustomArtworkForApp(id, picture[0], picture[1], kind).catch(() => undefined);
  }
}

const playing = () => !!(window as any).SteamUIStore?.MainRunningApp;

// ---- the steps

/** The place its installer ran in, if it is still in Steam. */
function placeOf(game: StoreGame): number | undefined {
  const app = jobOf(game)?.app;
  return app && (window as any).appStore?.GetAppOverviewByAppID?.(app) ? app : undefined;
}

/** The game is there: Steam starts it from now on, and what it came in goes. */
export async function addGame(game: StoreGame, program: string): Promise<void> {
  const id = await shortcut(game.title, program, placeOf(game));
  if (game.shop === "steam") await addPictures(id, Number(game.objectId));
  setJobs(jobs().filter((one) => one.objectId !== game.objectId));
  const cleaned: Plan = await ask("clean", game).catch((error) => ({ error: String(error) }));
  notify(
    "done",
    game.title,
    cleaned?.cleaned ? "Đã cài và thêm vào Steam. File cài đã xóa." : "Đã thêm vào Steam, chơi được rồi.",
    game.title,
  );
}

function Programs(props: { game: StoreGame; list: string[]; closeModal?: () => void }) {
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>File nào mở {props.game.title}?</div>
      <div style={{ fontSize: "13px", margin: "4px 0 10px" }}>File lớn nhất ở trên cùng, thường là đúng.</div>
      <Rows>
        {props.list.map((path) => (
          <DialogButton
            key={path}
            style={{ textAlign: "left" }}
            onClick={async () => {
              props.closeModal?.();
              const answer: Plan = await ask("choose", { ...props.game, program: path });
              if (answer.error) say(props.game.title, explain(answer.error));
              else await addGame(props.game, path);
            }}
          >
            <div>{path.slice(path.lastIndexOf("/") + 1)}</div>
            <div style={{ fontSize: "11px", opacity: 0.7, overflowWrap: "anywhere" }}>{folder(path)}</div>
          </DialogButton>
        ))}
      </Rows>
    </ModalRoot>
  );
}

/** A long list goes along with what the stick or the D-pad is on. */
function Rows({ children, style }: { children: ReactNode; style?: CSSProperties }) {
  return (
    <Focusable
      style={{ display: "flex", flexDirection: "column", gap: "6px", maxHeight: "52vh", overflowY: "auto", ...style }}
      onFocusCapture={(event: any) => event.target?.scrollIntoView?.({ block: "nearest", behavior: "smooth" })}
    >
      {children}
    </Focusable>
  );
}

const pick = (game: StoreGame, list: string[]) => showModal(<Programs game={game} list={list} />);

async function runInstaller(game: StoreGame, installer: string, alone?: { to: string; args: string }): Promise<void> {
  const app = await shortcut(game.title, installer, undefined, alone?.args ?? "");
  const job: Job = { ...game, app, since: Date.now(), to: alone?.to };
  setJobs([...jobs().filter((one) => one.objectId !== game.objectId), job]);
  Navigation.CloseSideMenus();
  steam().Apps.RunGame(gameId(app), "", -1, 100);
  say(
    game.title,
    alone
      ? "Đang tự cài. Bạn không cần bấm gì, xong app sẽ báo."
      : "Giữ nút Steam (hoặc PS, Xbox): cần phải là chuột, R2 là bấm, thêm X hoặc ô vuông là bàn phím.",
  );
}

interface Place {
  path: string;
  free?: number;
}

/** Where to install, picked with the controller; the installer then asks
 * nothing. */
function Setup(props: { game: StoreGame; installer: string; closeModal?: () => void }) {
  const [places, setPlaces] = useState<Place[]>([]);
  const [can, setCan] = useState<boolean>();
  useEffect(() => {
    ask("unattended", { installer: props.installer, title: props.game.title })
      .then((answer) => setCan(!!answer?.can))
      .catch(() => setCan(false));
    ask("state", {})
      .then((state) => setPlaces(state?.places ?? []))
      .catch(() => undefined);
  }, []);
  const alone = async (to: string) => {
    props.closeModal?.();
    try {
      const answer = await ask("unattended", { installer: props.installer, title: props.game.title, to });
      if (answer?.args) await runInstaller(props.game, props.installer, answer);
      else say(props.game.title, explain(answer?.error ?? "Trình cài này không tự chạy được."));
    } catch (error) {
      say(props.game.title, `Không mở được trình cài: ${error}`);
    }
  };
  const other = async () => {
    const start = places[0]?.path.split("/").slice(0, -2).join("/") || "/home";
    const chosen = await openFilePicker(FileSelectionType.FOLDER, start, false, true).catch(() => null);
    if (chosen) await alone(chosen.realpath || chosen.path);
  };
  const small = { fontSize: "11px", opacity: 0.7, overflowWrap: "anywhere" } as const;
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>Cài {props.game.title}</div>
      <div style={{ fontSize: "13px", margin: "4px 0 10px" }}>
        {can === undefined
          ? "Đang xem trình cài…"
          : can
            ? "Chọn chỗ cài. Trình cài sẽ tự chạy hết, không cần chuột."
            : "Trình cài này không tự chạy được. Mở nó rồi giữ nút Steam (hoặc PS, Xbox): cần phải là chuột, R2 là bấm."}
      </div>
      <Rows>
        {can &&
          places.map((place) => (
            <DialogButton key={place.path} style={{ textAlign: "left" }} onClick={() => alone(place.path)}>
              <div>{place.path.startsWith("/home/") || place.path.startsWith("/var/home/") ? "Ổ trong máy" : "Ổ gắn ngoài"}{place.free ? `, còn ${size(place.free)}` : ""}</div>
              <div style={small}>{place.path}</div>
            </DialogButton>
          ))}
        {can && (
          <DialogButton style={{ textAlign: "left" }} onClick={other}>
            Thư mục khác
          </DialogButton>
        )}
        <DialogButton
          style={{ textAlign: "left" }}
          onClick={() => {
            props.closeModal?.();
            runInstaller(props.game, props.installer).catch((error) =>
              say(props.game.title, `Không mở được trình cài: ${error}`),
            );
          }}
        >
          <div>Mở trình cài</div>
          <div style={small}>Tự bấm từng bước trong cửa sổ của nó</div>
        </DialogButton>
      </Rows>
    </ModalRoot>
  );
}

export const openInstaller = (game: StoreGame, installer: string) =>
  showModal(<Setup game={game} installer={installer} />);

/** Runs any program, in a prefix that all of them share. */
export async function runProgram(program: string): Promise<void> {
  const id = await shortcut(RUNNER_NAME, program);
  Navigation.CloseSideMenus();
  steam().Apps.RunGame(gameId(id), "", -1, 100);
}

interface File {
  path: string;
  installer: boolean;
}
function Files(props: { game: StoreGame; list: File[]; closeModal?: () => void }) {
  const run = async ({ path, installer }: File) => {
    props.closeModal?.();
    try {
      if (installer) {
        openInstaller(props.game, path);
        return;
      }
      const answer: Plan = await ask("choose", { ...props.game, program: path });
      if (answer.error) say(props.game.title, explain(answer.error));
      else await addGame(props.game, path);
    } catch (error) {
      say(props.game.title, `Không mở được: ${error}`);
    }
  };
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>Chọn file của {props.game.title}</div>
      <Rows style={{ marginTop: "8px" }}>
        {props.list.map((file) => (
          <DialogButton key={file.path} style={{ textAlign: "left" }} onClick={() => run(file)}>
            <div>
              {file.installer ? "Cài: " : "Chơi luôn: "}
              {file.path.slice(file.path.lastIndexOf("/") + 1)}
            </div>
            <div style={{ fontSize: "11px", opacity: 0.7, overflowWrap: "anywhere" }}>{folder(file.path)}</div>
          </DialogButton>
        ))}
      </Rows>
    </ModalRoot>
  );
}

/** The user picks which file to install from, or to play. */
export async function chooseFile(game: StoreGame): Promise<void> {
  const answer: { files?: File[]; error?: string } = await ask("files", game);
  if (answer.error) say(game.title, explain(answer.error));
  else if (answer.files?.length) showModal(<Files game={game} list={answer.files} />);
  else say(game.title, "Bản tải này không có file .exe nào.");
}

/** Installs a finished download. */
export async function install(game: StoreGame): Promise<void> {
  const plan: Plan = await ask("plan", game).catch((error) => ({ error: String(error) }));
  try {
    if (plan.error) {
      say(game.title, explain(plan.error));
      return;
    }
    if (plan.program) {
      await addGame(game, plan.program);
      return;
    }
    if (!plan.installer) {
      if (plan.programs?.length) pick(game, plan.programs);
      else say(game.title, "Không thấy file cài hay file chạy nào trong bản tải này.");
      return;
    }
    openInstaller(game, plan.installer);
  } catch (error) {
    say(game.title, `Không mở được trình cài: ${error}`);
  }
}

/** The installer closed: what did it install? */
export async function finish(job: Job): Promise<void> {
  const answer: Plan = await ask("installed", job).catch((error) => ({ error: String(error) }));
  if (answer.error) {
    notify("warn", job.title, explain(answer.error));
  } else if (answer.program) {
    await addGame(job, answer.program);
  } else if (answer.programs?.length) {
    pick(job, answer.programs);
  } else {
    notify(
      "warn",
      job.title,
      job.to
        ? "Trình cài không tự cài được. Mở Tải game, bấm Cài rồi chọn Mở trình cài."
        : "Chưa thấy game được cài. Nếu lỡ thoát trình cài, mở Tải game rồi bấm Cài.",
    );
  }
}

interface Said {
  event: string;
  game?: string;
  title?: string;
  error?: string;
  device?: string;
  sources?: number;
  games?: number;
}

export function startInstalls(): () => void {
  const busy = new Set<number>();
  const unloading: { unregister?: () => void } | undefined = steam()?.GameSessions?.RegisterForAppLifetimeNotifications?.(
    (note: { unAppID: number; bRunning: boolean }) => {
      if (note.bRunning) return;
      const id = note.unAppID >>> 0;
      const job = jobs().find((one) => one.app >>> 0 === id);
      if (!job || busy.has(id)) return;
      busy.add(id);
      // Proton writes its last files a moment later
      setTimeout(() => finish(job).finally(() => busy.delete(id)), 2500);
    },
  );
  const ready = async (key: string) => {
    const list: (StoreGame & { step: string })[] = await ask("downloads", {}).catch(() => []);
    const game = Array.isArray(list) && list.find((one) => `${one.shop}:${one.objectId}` === key);
    if (!game || game.step !== "done" || jobOf(game)) return;
    // nothing jumps in front of a game
    if (playing()) notify("done", game.title, "Tải xong. Mở Tải game để cài.", game.title);
    else await install(game);
  };
  const said = addEventListener<[Said]>("store", (one) => {
    if (one.event === "unpacked" && one.game) ready(one.game);
    // without an archive nothing is unpacked
    if (one.event === "downloaded" && one.game) setTimeout(() => ready(one.game!), 6000);
    if (one.event === "failed") notify("warn", "Tải game", explain(one.error ?? ""));
    if (one.event === "setup") {
      notify("done", "Tải game", `Đã nhận từ ${one.device}: ${one.sources} nguồn tải, ${one.games} game.`);
    }
  });
  return () => {
    unloading?.unregister?.();
    removeEventListener("store", said);
  };
}
