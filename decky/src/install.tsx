import { callable } from "./calls";
import { writeOptions } from "./launchOptions";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { DialogButton, Focusable, ModalRoot, Navigation, showModal, staticClasses } from "@decky/ui";
import { addEventListener, removeEventListener } from "@decky/api";

import { RUNNER_NAME, loadDownloads, loadTrophies, notify } from "./data";
import { catchLive } from "./live";
import { learnTrophies } from "./trophies";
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
  error?: string;
}
interface Job extends StoreGame {
  app: number;
  since: number;
  /** The folder it was told to install into, without questions. */
  to?: string;
  /** The user presses on in the installer's own window. */
  hand?: boolean;
}
type Pictures = Partial<Record<"tall" | "hero" | "logo" | "wide", [data: string, kind: "jpg" | "png"]>>;

export const ask = callable<[what: string, details: object], any>("store");
const getArt = callable<[steam: number], Pictures>("art");
const steam = () => (window as any).SteamClient;
/** All the power there is while an installer runs: asked for, never forced. */
const strong = callable<[on: boolean], { on: boolean }>("full_power");

// ---- the installers that run: also known after Steam restarted

/** A game no store knows: it only has a name. */
export const OWN = "own";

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

export interface Tool {
  strToolName: string;
  strDisplayName?: string;
}
/** The Protons there are. Steam wants a game's number to answer. */
export async function protons(id: number): Promise<Tool[]> {
  try {
    return ((await steam().Apps.GetAvailableCompatTools(id)) ?? []) as Tool[];
  } catch {
    return [];
  }
}

async function useProton(id: number): Promise<void> {
  const { Apps } = steam();
  try {
    const tools = await protons(id);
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
export async function shortcut(name: string, program: string, known?: number, options?: string): Promise<number> {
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
  if (options !== undefined || stale) await writeOptions(id, options ?? "");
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


// ---- the steps

/** The place its installer ran in, if it is still in Steam. */
function placeOf(game: StoreGame): number | undefined {
  const app = jobOf(game)?.app;
  return app && (window as any).appStore?.GetAppOverviewByAppID?.(app) ? app : undefined;
}

/** What the user set themselves. */
export interface Extra {
  /** The shortcut to change, instead of a new one. */
  id?: number;
  /** "": without Proton. */
  proton?: string;
  options?: string;
  /** Its pictures stay as they are. */
  keep?: boolean;
}

const inSteam = (id: number) => !!(window as any).appStore?.GetAppOverviewByAppID?.(id);
/** The shortcut that runs this very file. */
export async function sameProgram(program: string): Promise<number | undefined> {
  const answer = await ask("shortcuts", { path: program }).catch(() => undefined);
  const runner = shortcutOf(RUNNER_NAME);
  return (answer?.shortcuts ?? []).map((one: { id: number }) => one.id).find((id: number) => id !== runner && inSteam(id));
}

/** Keep the downloaded files until the user chooses to remove them. */
export async function addGame(game: StoreGame, program: string, more?: Extra): Promise<number> {
  // one game, one place in Steam: also when it has another name there
  const known = more?.id ?? placeOf(game) ?? shortcutOf(game.title) ?? (await sameProgram(program));
  const id = await shortcut(game.title, program, known, more?.options);
  if (known && more) steam().Apps.SetShortcutName(id, game.title);
  if (more?.proton !== undefined) steam().Apps.SpecifyCompatTool(id, more.proton);
  if (game.shop === "steam") {
    // pictures the user gave it stay
    if (!known || !more?.keep) await addPictures(id, Number(game.objectId));
    // its achievements are there before it is played
    learnTrophies(game.title, Number(game.objectId)).then(loadTrophies).catch(() => undefined);
  }
  setTimeout(catchLive, 3000);
  loadDownloads();
  if (game.shop === OWN) {
    notify("done", game.title, "Đã thêm vào Steam, sẵn sàng chơi.", game.title, { sort: "added", text: "Đã thêm vào Steam" });
    return id;
  }
  setJobs(jobs().filter((one) => one.objectId !== game.objectId || one.shop !== game.shop));
  notify("done", game.title, "Đã thêm vào Steam, sẵn sàng chơi.", game.title, { sort: "added", text: "Đã thêm vào Steam", steam: Number(game.objectId) });
  return id;
}

/** Another program for a shortcut; all else of it stays. */
export async function changeExe(id: number, program: string): Promise<boolean> {
  const { Apps } = steam();
  Apps.SetShortcutExe(id, quoted(program));
  Apps.SetShortcutStartDir(id, quoted(folder(program)));
  for (let n = 0; n < 12; n++) {
    await wait(250);
    const now = (window as any).appDetailsStore?.GetAppDetails?.(id)?.strShortcutExe ?? "";
    if (String(now).replace(/"/g, "") === program) return true;
  }
  return false;
}

/** One press from a finished download to a game in Steam. */
export async function useProgram(game: StoreGame, program: string): Promise<void> {
  const answer = await ask("choose", { shop: game.shop, objectId: game.objectId, title: game.title, program });
  if (answer?.error) throw new Error(answer.error);
  const id = await addGame(game, program, { keep: true });
  // what Steam says counts, not that it was asked
  for (let n = 0; n < 20 && !inSteam(id); n++) await wait(250);
  if (!inSteam(id)) throw new Error("steam-slow");
  await ask("offer-again", game).catch(() => undefined);
}

/** A long list goes along with what the stick or the D-pad is on. */
export function Rows({ children, style }: { children: ReactNode; style?: CSSProperties }) {
  return (
    <Focusable
      style={{ display: "flex", flexDirection: "column", gap: "6px", maxHeight: "52vh", overflowY: "auto", ...style }}
      onFocusCapture={(event: any) => event.target?.scrollIntoView?.({ block: "nearest", behavior: "smooth" })}
    >
      {children}
    </Focusable>
  );
}

/** The user says which file is the game: see game.tsx. */
let pick: (game: StoreGame, list: string[]) => void = () => undefined;
export function setPicker(own: typeof pick): void {
  pick = own;
}
/** browse.tsx gives this, so install.tsx need not import it (no import cycle). */
let folderPick: (title: string, button: string, start: string | undefined, done: (path: string) => void) => void = () => undefined;
export function setFolderPick(own: typeof folderPick): void {
  folderPick = own;
}

async function runInstaller(game: StoreGame, installer: string, alone?: { to: string; args: string }, hand?: boolean): Promise<void> {
  const app = await shortcut(game.title, installer, undefined, alone?.args ?? "");
  const job: Job = { ...game, app, since: Date.now(), to: alone?.to, hand };
  void strong(true).catch(() => undefined);
  setJobs([...jobs().filter((one) => one.objectId !== game.objectId), job]);
  Navigation.CloseSideMenus();
  steam().Apps.RunGame(gameId(app), "", -1, 100);
  say(
    game.title,
    alone && !hand
      ? "Đang cài đặt tự động. Sẽ có thông báo khi hoàn tất."
      : hand
        ? "Thư mục đã điền sẵn, cứ bấm Next. Giữ nút Steam (hoặc PS, Xbox): cần phải là chuột, R2 là bấm."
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
  const [hand, setHand] = useState(false);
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
      const answer = await ask("unattended", { installer: props.installer, title: props.game.title, to, hand });
      if (answer?.args) await runInstaller(props.game, props.installer, answer, hand);
      else say(props.game.title, explain(answer?.error ?? "Trình cài này không tự chạy được."));
    } catch (error) {
      say(props.game.title, `Không mở được trình cài: ${error}`);
    }
  };
  const other = () => folderPick("Cài vào đâu?", "Cài vào đây", undefined, (path) => void alone(path));
  const small = { fontSize: "11px", opacity: 0.7, overflowWrap: "anywhere" } as const;
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>Cài {props.game.title}</div>
      <div style={{ fontSize: "13px", margin: "4px 0 10px" }}>
        {can === undefined
          ? "Đang xem trình cài…"
          : hand
            ? "Chọn chỗ cài ở đây trước. Trình cài sẽ điền sẵn thư mục đó, bạn không phải tìm trong cửa sổ của nó."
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
            if (can) return setHand(!hand);
            props.closeModal?.();
            runInstaller(props.game, props.installer).catch((error) =>
              say(props.game.title, `Không mở được trình cài: ${error}`),
            );
          }}
        >
          <div>{hand ? "Quay lại cài tự động" : "Mở trình cài"}</div>
          <div style={small}>{hand ? "Không phải bấm gì" : "Tự bấm từng bước trong cửa sổ của nó"}</div>
        </DialogButton>
      </Rows>
    </ModalRoot>
  );
}

export function playShortcut(id: number): void {
  Navigation.CloseSideMenus();
  steam().Apps.RunGame(gameId(id), "", -1, 100);
}

/** One that Steam has itself. */
export function playSteams(app: number): void {
  Navigation.CloseSideMenus();
  steam().Apps.RunGame(String(app), "", -1, 100);
}

export const openInstaller = (game: StoreGame, installer: string) =>
  showModal(<Setup game={game} installer={installer} />);

/** Runs any program, in a prefix that all of them share. */
export async function runProgram(program: string): Promise<void> {
  const id = await shortcut(RUNNER_NAME, program);
  Navigation.CloseSideMenus();
  steam().Apps.RunGame(gameId(id), "", -1, 100);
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
      pick(game, [plan.program]);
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
    pick(job, [answer.program]);
  } else if (answer.programs?.length) {
    pick(job, answer.programs);
  } else {
    notify(
      "warn",
      job.title,
      job.to && !job.hand
        ? "Trình cài không tự cài được. Trong Tải xuống, chọn Cài đặt rồi Mở trình cài."
        : "Chưa thấy game được cài. Mở Tải xuống và chọn Cài đặt để thử lại.",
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
      void strong(false).catch(() => undefined);
      // Proton writes its last files a moment later
      setTimeout(() => finish(job).finally(() => busy.delete(id)), 2500);
    },
  );
  // each finished download is told of once, also after the plugin was loaded
  // again; nothing opens by itself: two may end together
  const TOLD = "gamehub-downloads-told";
  const told = (): string[] => {
    try {
      return JSON.parse(localStorage.getItem(TOLD) ?? "[]");
    } catch {
      return [];
    }
  };
  const ready = async (key: string) => {
    const list: (StoreGame & { step: string; task: string; error?: string | null })[] = await ask("downloads", {}).catch(() => []);
    const game = Array.isArray(list) && list.find((one) => `${one.shop}:${one.objectId}` === key);
    if (!game || game.step !== "done" || game.error || jobOf(game) || told().includes(game.task)) return;
    localStorage.setItem(TOLD, JSON.stringify([game.task, ...told()].slice(0, 60)));
    notify("done", game.title, "Đã tải xong. Mở Tải xuống, mục Xong để chọn file chạy.", game.title, { sort: "download", text: "Đã tải xong", more: "Mở Tải xuống để chọn EXE" });
  };
  const said = addEventListener<[Said]>("store", (one) => {
    if (one.event === "unpacked" && one.game) ready(one.game);
    // without an archive nothing is unpacked
    if (one.event === "downloaded" && one.game) setTimeout(() => ready(one.game!), 6000);
    if (one.event === "failed") notify("warn", "Tải xuống", explain(one.error ?? ""), undefined, { sort: "download" });
    if (one.event === "setup") {
      notify("done", "Nguồn tải", `Đã nhận từ ${one.device}: ${one.sources} nguồn tải, ${one.games} game.`);
    }
  });
  return () => {
    unloading?.unregister?.();
    removeEventListener("store", said);
  };
}
