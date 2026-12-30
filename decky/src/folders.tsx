import { ConfirmModal, DialogButton, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import {
  LuArchive,
  LuArrowDownUp,
  LuCheckSquare,
  LuCornerLeftUp,
  LuFile,
  LuFolder,
  LuFolderPlus,
  LuGamepad2,
  LuHardDrive,
  LuHome,
  LuPause,
  LuPlay,
  LuSquare,
  LuTrash2,
  LuX,
} from "react-icons/lu";

import { get, nameOf, parentOf, pickFolder, rootName, why } from "./browse";
import type { Entry, Folder, Root } from "./browse";
import { games as known, notify, playedMs } from "./data";
import { runNow, toInstall, toSteam } from "./game";
import { OWN, Rows, playShortcut } from "./install";
import { ACCENT, Art, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, Press, SUB, Text, line, pad, shortcutOf } from "./kit";
import { ago, say, size } from "./shared";
import { plain } from "./steamtime";

/** The user's files, as in a file manager: copy, move, rename, pack, unpack,
 * run, delete, one or many at once. A opens, X says what can be done, Y picks
 * several, B goes up. What is deleted waits in a bin until it is emptied. */

interface Installed {
  title: string;
  path: string;
  steam?: number | null;
  shortcuts: { id: number; program: string }[];
}
interface Moving {
  what: "move" | "copy" | "unpack-file" | "pack";
  name: string;
  done: number;
  total: number;
  speed: number;
  held: boolean;
}
interface Start {
  roots: Root[];
  games: Installed[];
  moving: Moving | null;
}
interface Thrown {
  id: string;
  name: string;
  from: string;
  size: number;
}
type Shortcuts = { id: number; program: string }[];
interface Done {
  path?: string;
  shortcuts?: Shortcuts;
  failed?: [string, string][];
}

const steam = () => (window as any).SteamClient;

/** Where the user was, and what they picked up. */
let here: string | undefined;
let held: { paths: string[]; copy: boolean } | undefined;
let order: "name" | "size" | "new" = "name";
const ORDERS = { name: "Tên", size: "Lớn nhất", new: "Mới nhất" } as const;

/** The page opens in this folder. */
export function openAt(path?: string): void {
  here = path;
}

const programs = (name: string) => /\.(exe|msi|bat|appimage|sh|x86_64)$/i.test(name);
const windows = (name: string) => /\.(exe|msi|bat)$/i.test(name);
const packed = (name: string) => /\.(zip|rar|7z|7z\.001|zip\.001|tar|gz|xz|iso)$/i.test(name);
const setup = (name: string) => /setup|install/i.test(name) && !/unins/i.test(name);
const many = (paths: string[]) => (paths.length === 1 ? nameOf(paths[0]) : `${paths.length} mục`);

/** Steam goes on starting the game where it is now. */
function repoint(list: Shortcuts = []): void {
  for (const { id, program } of list) {
    steam().Apps.SetShortcutExe(id, `"${program}"`);
    steam().Apps.SetShortcutStartDir(id, `"${parentOf(program)}"`);
  }
}

// ---- what takes long

/** Copies or moves; the answer comes when it is there. */
async function bring(copy: boolean, paths: string[], to: string, changed: () => void, both = false): Promise<void> {
  // meanwhile the page shows how far it is
  setTimeout(changed, 600);
  try {
    const answer = await get<Done>(copy ? "copy" : "move", { paths, to, both });
    repoint(answer.shortcuts);
    const failed = answer.failed ?? [];
    const there = failed.filter(([, error]) => error === "file-there").map(([name]) => name);
    const other = failed.filter(([, error]) => error !== "file-there");
    if (other.length) notify("warn", "Quản lý file", `${other[0][0]}: ${why(new Error(other[0][1]))}`);
    if (there.length) keepBoth(copy, paths.filter((path) => there.includes(nameOf(path))), to, changed);
    if (!failed.length) notify("done", many(paths), copy ? `Đã chép vào ${to}` : `Đã chuyển vào ${to}`);
  } catch (error) {
    if (error instanceof Error && error.message === "file-there") keepBoth(copy, paths, to, changed);
    else say(many(paths), why(error));
  }
  changed();
}

function keepBoth(copy: boolean, paths: string[], to: string, changed: () => void): void {
  // a thing moved to where it is stays there
  const others = paths.filter((path) => parentOf(path) !== to);
  if (!others.length) {
    say(many(paths), "Đang nằm ở đây rồi.");
    return;
  }
  showModal(
    <ConfirmModal
      strTitle={`${nameOf(to)} đã có ${many(others)}`}
      strDescription="Giữ cả hai thì bản mới có thêm số ở cuối tên. Không có gì bị ghi đè."
      strOKButtonText="Giữ cả hai"
      strCancelButtonText="Thôi"
      onOK={() => bring(copy, others, to, changed, true)}
    />,
  );
}

async function unpack(path: string, to: string, changed: () => void, go: (path: string) => void): Promise<void> {
  setTimeout(changed, 600);
  try {
    const answer = await get<Done>("unpack-file", { path, to });
    notify("done", nameOf(path), "Đã giải nén.");
    // the user goes on with what was in it, unless they went elsewhere
    if (answer.path && here === parentOf(path)) go(answer.path);
  } catch (error) {
    say(nameOf(path), why(error));
  }
  changed();
}

async function pack(paths: string[], ending: "zip" | "7z", changed: () => void): Promise<void> {
  setTimeout(changed, 600);
  try {
    const answer = await get<Done>("pack", { paths, ending });
    notify("done", "Đã nén", nameOf(answer.path ?? ""));
  } catch (error) {
    say(many(paths), why(error));
  }
  changed();
}

function askPack(paths: string[], changed: () => void): void {
  showModal(
    <ConfirmModal
      strTitle={`Nén ${many(paths)}`}
      strDescription="File gốc vẫn còn. ZIP mở được ở mọi nơi, 7Z nhỏ hơn nhưng lâu hơn."
      strOKButtonText="ZIP"
      strMiddleButtonText="7Z"
      strCancelButtonText="Thôi"
      onOK={() => pack(paths, "zip", changed)}
      onMiddleButton={() => pack(paths, "7z", changed)}
    />,
  );
}

function trash(paths: string[], bytes: number | undefined, changed: () => void, game = false): void {
  showModal(
    <ConfirmModal
      strTitle={game ? `Gỡ ${nameOf(paths[0])}?` : `Xóa ${many(paths)}?`}
      strDescription={`${bytes === undefined ? "" : `${size(bytes)}. `}Chuyển vào thùng rác của Game Hub và bỏ game bên trong khỏi Steam. Save và chỗ save đã nhớ vẫn giữ. Dung lượng chỉ được trả lại khi bạn dọn thùng rác.`}
      strOKButtonText={game ? "Gỡ" : "Xóa"}
      strCancelButtonText="Hủy"
      bDestructiveWarning
      onOK={async () => {
        try {
          const answer = await get<Done>("trash", { paths });
          answer.shortcuts?.forEach((one) => steam().Apps.RemoveShortcut(one.id));
          const failed = answer.failed ?? [];
          say(
            many(paths),
            failed.length ? `${failed[0][0]}: ${why(new Error(failed[0][1]))}` : "Đã chuyển vào thùng rác.",
          );
        } catch (error) {
          say(many(paths), why(error));
        }
        changed();
      }}
    />,
  );
}

function left(moving: Moving): string {
  if (!moving.speed || moving.total === 100) return "";
  const seconds = Math.ceil((moving.total - moving.done) / moving.speed);
  return seconds < 60 ? `, còn ${seconds} giây` : `, còn ${Math.ceil(seconds / 60)} phút`;
}

/** What is going on, with a brake. */
export function Working({ moving, changed }: { moving: Moving; changed: () => void }) {
  const names = { move: "Đang chuyển", copy: "Đang chép", "unpack-file": "Đang giải nén", pack: "Đang nén" };
  const bytes = moving.what === "move" || moving.what === "copy";
  const part = moving.total ? moving.done / moving.total : 0;
  return (
    <Card>
      <div style={line}>
        <div style={{ flex: 1, minWidth: 0 }}>
          <Text bold>
            {names[moving.what]} {moving.name}
          </Text>
          <Text size={11} color={SUB} wrap>
            {!moving.total
              ? "Đang chuẩn bị"
              : bytes
                ? `${size(moving.done)} trên ${size(moving.total)}${moving.held ? ", đang tạm dừng" : `, ${size(moving.speed)}/giây${left(moving)}`}`
                : "Bạn có thể đóng trang này, xong app sẽ báo."}
          </Text>
        </div>
        <Text size={20} bold>
          {Math.floor(part * 100)}%
        </Text>
      </div>
      <div style={{ height: "8px" }} />
      <Meter part={part} />
      <Focusable style={{ display: "flex", gap: "8px", marginTop: "10px" }}>
        {bytes && (
          <Button
            icon={moving.held ? <LuPlay /> : <LuPause />}
            open={() => get(moving.held ? "go-on" : "hold").then(changed, changed)}
          >
            {moving.held ? "Chạy tiếp" : "Tạm dừng"}
          </Button>
        )}
        <Button icon={<LuX />} open={() => get("stop").then(changed, changed)}>
          Dừng hẳn
        </Button>
      </Focusable>
    </Card>
  );
}

// ---- what can be done with one thing

function Actions(props: {
  entry: Entry;
  go: (path: string) => void;
  mark?: () => void;
  changed: () => void;
  closeModal?: () => void;
}) {
  const { entry, changed, go } = props;
  const [bytes, setBytes] = useState<number | undefined>(entry.dir ? undefined : entry.size);
  useEffect(() => {
    if (entry.dir) get<{ size: number }>("size", { path: entry.path }).then((answer) => setBytes(answer.size), () => undefined);
  }, []);
  const button = (label: ReactNode, run: () => void) => (
    <DialogButton
      onClick={() => {
        props.closeModal?.();
        run();
      }}
    >
      {label}
    </DialogButton>
  );
  const folder = parentOf(entry.path);
  const to = (copy: boolean) => () =>
    pickFolder(`${copy ? "Chép" : "Chuyển"} ${entry.name} vào đâu?`, copy ? "Chép vào đây" : "Chuyển vào đây", folder, (path) =>
      bring(copy, [entry.path], path, changed),
    );
  const hold = (copy: boolean) => () => {
    held = { paths: [entry.path], copy };
    changed();
  };
  const program = !entry.dir && programs(entry.name);
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title} style={{ overflowWrap: "anywhere" }}>
        {entry.name}
      </div>
      <div style={{ fontSize: "12px", opacity: 0.75, margin: "4px 0 10px", overflowWrap: "anywhere" }}>
        {bytes === undefined ? "đang đo dung lượng" : size(bytes)}
        {entry.modifiedMs ? `, sửa ${ago(entry.modifiedMs)}` : ""}
      </div>
      <Rows>
        {entry.dir && button("Mở thư mục", () => go(entry.path))}
        {entry.dir && button("Đây là game: chọn file chạy, thêm vào Steam", () => toSteam({ folder: entry.path, done: changed }))}
        {program && !setup(entry.name) && button("Thêm vào Steam", () => toSteam({ program: entry.path, done: changed }))}
        {program && windows(entry.name) && button("Đây là file cài: chọn chỗ rồi cài", () => toInstall(entry.path))}
        {program && button("Chạy luôn", () => void runNow(entry.path))}
        {!entry.dir && packed(entry.name) && (
          <Focusable style={{ display: "flex", gap: "8px" }}>
            {button("Giải nén ra đây", () => void unpack(entry.path, folder, changed, go))}
            {button("Giải nén vào…", () =>
              pickFolder(`Giải nén ${entry.name} vào đâu?`, "Giải nén vào đây", folder, (path) => unpack(entry.path, path, changed, go)),
            )}
          </Focusable>
        )}
        <Focusable style={{ display: "flex", gap: "8px" }}>
          {button("Chép vào…", to(true))}
          {button("Chuyển vào…", to(false))}
        </Focusable>
        <Focusable style={{ display: "flex", gap: "8px" }}>
          {button("Sao chép", hold(true))}
          {button("Cắt", hold(false))}
        </Focusable>
        <Focusable style={{ display: "flex", gap: "8px" }}>
          {button("Đổi tên", () => showModal(<Rename entry={entry} done={changed} />))}
          {button("Nén", () => askPack([entry.path], changed))}
        </Focusable>
        {props.mark && button("Chọn thêm mục khác", props.mark)}
        {button("Xóa", () => trash([entry.path], bytes, changed))}
      </Rows>
    </ModalRoot>
  );
}

function Rename({ entry, done, closeModal }: { entry: Entry; done: () => void; closeModal?: () => void }) {
  const [name, setName] = useState(entry.name);
  const save = async () => {
    closeModal?.();
    try {
      repoint((await get<Done>("rename", { path: entry.path, name })).shortcuts);
    } catch (error) {
      say(entry.name, why(error));
    }
    done();
  };
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>Đổi tên</div>
      <TextField label="Tên mới" value={name} focusOnMount onChange={(event) => setName(event.target.value)} />
      <DialogButton style={{ marginTop: "10px" }} onClick={save}>
        Đổi
      </DialogButton>
    </ModalRoot>
  );
}

function NewFolder({ path, done, closeModal }: { path: string; done: () => void; closeModal?: () => void }) {
  const [name, setName] = useState("");
  const make = async () => {
    closeModal?.();
    await get("make-folder", { path, name }).catch((error) => say("Thư mục", why(error)));
    done();
  };
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>Thư mục mới</div>
      <TextField label="Tên" value={name} focusOnMount onChange={(event) => setName(event.target.value)} />
      <DialogButton style={{ marginTop: "10px" }} onClick={make}>
        Tạo
      </DialogButton>
    </ModalRoot>
  );
}

// ---- an installed game

const hours = (ms: number) => (ms >= 3600000 ? `${Math.floor(ms / 3600000)} giờ` : `${Math.floor(ms / 60000)} phút`);

function GameSheet(props: { game: Installed; go: (path: string) => void; changed: () => void; closeModal?: () => void }) {
  const { game, go, changed } = props;
  const [bytes, setBytes] = useState<number>();
  useEffect(() => {
    get<{ size: number }>("size", { path: game.path }).then((answer) => setBytes(answer.size), () => undefined);
  }, []);
  const place = game.shortcuts[0];
  const id = place?.id ?? shortcutOf(game.title);
  const played = known().find((one) => one.key === plain(game.title));
  const button = (label: string, run: () => void) => (
    <DialogButton
      onClick={() => {
        props.closeModal?.();
        run();
      }}
    >
      {label}
    </DialogButton>
  );
  const of = game.steam
    ? { shop: "steam", objectId: String(game.steam), title: game.title }
    : id
      ? { shop: OWN, objectId: "", title: game.title }
      : undefined;
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
        <Art title={game.title} steam={game.steam} shape="small" style={{ width: "110px", height: "52px", borderRadius: "6px", flex: "none" }} />
        <div className={staticClasses.Title}>{game.title}</div>
      </div>
      <div style={{ fontSize: "12px", opacity: 0.8, margin: "8px 0 10px", overflowWrap: "anywhere" }}>
        <div>
          {bytes === undefined ? "Đang đo dung lượng" : size(bytes)}
          {played && playedMs(played) ? `, đã chơi ${hours(playedMs(played))}` : ""}, {id ? "đã có trong Steam" : "chưa có trong Steam"}
        </div>
        <div>{game.path}</div>
        {place && <div>File chạy: {nameOf(place.program)}</div>}
      </div>
      <Rows>
        {id && button("Chơi", () => playShortcut(id))}
        {id && place && of
          ? button("Đổi tên, Proton, tùy chọn chạy", () => toSteam({ program: place.program, game: of, id, done: changed }))
          : null}
        {button(id ? "Đổi file chạy" : "Chọn file chạy, thêm vào Steam", () =>
          toSteam({ folder: game.path, game: of, id, done: changed }),
        )}
        {button("Mở thư mục game", () => go(game.path))}
        {button("Chuyển sang chỗ khác", () =>
          pickFolder(`Chuyển ${game.title} vào đâu?`, "Chuyển vào đây", undefined, (path) => bring(false, [game.path], path, changed)),
        )}
        {button("Gỡ game", () => trash([game.path], bytes, changed, true))}
      </Rows>
    </ModalRoot>
  );
}

// ---- the page

const icon = (entry: Entry, marked: boolean | undefined) =>
  marked !== undefined ? (
    marked ? <LuCheckSquare color={ACCENT} style={{ flex: "none" }} /> : <LuSquare color={SUB} style={{ flex: "none" }} />
  ) : entry.dir ? (
    <LuFolder color={GREEN} size={19} style={{ flex: "none" }} />
  ) : windows(entry.name) ? (
    <LuPlay color="#67c1f5" size={19} style={{ flex: "none" }} />
  ) : packed(entry.name) ? (
    <LuArchive color="#ffb84d" size={19} style={{ flex: "none" }} />
  ) : (
    <LuFile color={SUB} size={19} style={{ flex: "none" }} />
  );

/** The way here: each part opens its folder. */
function Way({ path, roots, go }: { path: string; roots: Root[]; go: (path?: string) => void }) {
  const root = [...roots]
    .filter((one) => path === one.path || path.startsWith(`${one.path}/`))
    .sort((a, b) => a.path.length - b.path.length)[0];
  const below = root ? path.slice(root.path.length).split("/").filter(Boolean) : path.split("/").filter(Boolean);
  const steps = below.map((name, at) => ({ name, path: `${root?.path ?? ""}/${below.slice(0, at + 1).join("/")}` }));
  const all = [...(root ? [{ name: rootName(root), path: root.path }] : []), ...steps].slice(-3);
  const chip = { padding: "5px 9px", fontSize: "12px", minWidth: 0, maxWidth: "150px", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;
  return (
    <Focusable style={{ display: "flex", flexWrap: "wrap", gap: "5px", alignItems: "center" }}>
      <Press open={() => go(undefined)} style={{ ...chip, display: "flex" }}>
        <LuHome />
      </Press>
      {all.map((one) => (
        <Press key={one.path} open={() => go(one.path)} style={{ ...chip, ...(one.path === path ? { fontWeight: 700 } : { color: SUB }) }}>
          {one.name}
        </Press>
      ))}
    </Focusable>
  );
}

export function Folders() {
  const [path, setPath] = useState(here);
  const [start, setStart] = useState<Start>();
  const [folder, setFolder] = useState<Folder>();
  const [bin, setBin] = useState<Thrown[]>();
  const [problem, setProblem] = useState("");
  const [count, setCount] = useState(0);
  const [marked, setMarked] = useState<Set<string>>();
  /** The folder the user came out of: the pad stands on it again. */
  const [from, setFrom] = useState<string>();
  const changed = () => setCount((now) => now + 1);
  const moving = start?.moving;
  const go = (next?: string) => {
    here = next;
    setFrom(path);
    setMarked(undefined);
    setFolder(undefined);
    setProblem("");
    setPath(next);
  };
  useEffect(() => {
    let gone = false;
    const show = <T,>(set: (value: T) => void) => (value: T) => void (gone || set(value));
    const failed = (error: unknown) => void (gone || setProblem(why(error)));
    get<Start>("places").then(show(setStart), failed);
    if (path) get<Folder>("list", { path }).then(show(setFolder), failed);
    else get<Thrown[]>("bin").then(show(setBin), failed);
    return () => {
      gone = true;
    };
  }, [path, count]);
  useEffect(() => {
    if (!moving) return undefined;
    const timer = setInterval(changed, 1200);
    return () => clearInterval(timer);
  }, [!!moving]);
  useEffect(() => {
    const back = () => {
      if (marked) setMarked(undefined);
      else if (path) go(folder?.up ?? undefined);
      else return false;
      return true;
    };
    pad.back = back;
    return () => {
      if (pad.back === back) pad.back = undefined;
    };
  }, [path, folder, !!marked]);

  const put = async () => {
    const what = held;
    if (!what || !path) return;
    held = undefined;
    await bring(what.copy, what.paths, path, changed);
  };
  const mark = (one: string) => {
    const next = new Set(marked ?? []);
    if (!next.delete(one)) next.add(one);
    setMarked(next.size ? next : undefined);
  };
  const act = (entry: Entry) =>
    showModal(<Actions entry={entry} go={go} mark={() => mark(entry.path)} changed={changed} />);
  const forGood = (one?: Thrown) =>
    showModal(
      <ConfirmModal
        strTitle={one ? `Xóa hẳn ${one.name}?` : "Dọn hết thùng rác?"}
        strDescription={`Lấy lại ${size(one ? one.size : (bin ?? []).reduce((sum, item) => sum + item.size, 0))}. Không khôi phục được nữa, kể cả save nằm trong thư mục game.`}
        strOKButtonText="Xóa hẳn"
        strCancelButtonText="Hủy"
        bDestructiveWarning
        onOK={async () => {
          await get("empty", one ? { id: one.id } : {}).catch((error) => say("Thùng rác", why(error)));
          changed();
        }}
      />,
    );
  const thrown = (one: Thrown) =>
    showModal(
      <ConfirmModal
        strTitle={one.name}
        strDescription={`Từ ${one.from}, ${size(one.size)}.`}
        strOKButtonText="Khôi phục"
        strMiddleButtonText="Xóa hẳn"
        strCancelButtonText="Đóng"
        onMiddleButton={() => forGood(one)}
        onOK={async () => {
          await get("restore", { id: one.id }).catch((error) => say(one.name, why(error)));
          changed();
        }}
      />,
    );

  const entries = [...(folder?.entries ?? [])];
  if (order === "size") entries.sort((a, b) => b.size - a.size);
  if (order === "new") entries.sort((a, b) => (b.modifiedMs ?? 0) - (a.modifiedMs ?? 0));
  const chosen = entries.filter((one) => marked?.has(one.path)).map((one) => one.path);
  const bytes = entries.filter((one) => marked?.has(one.path));
  const drop = (copy: boolean) =>
    pickFolder(`${copy ? "Chép" : "Chuyển"} ${many(chosen)} vào đâu?`, copy ? "Chép vào đây" : "Chuyển vào đây", path, (to) => {
      setMarked(undefined);
      bring(copy, chosen, to, changed);
    });
  const grid = { display: "grid", gridTemplateColumns: "1fr 1fr", gap: "8px", marginTop: "9px" } as const;

  return (
    <>
      {moving && <Working moving={moving} changed={changed} />}
      {held && (
        <Card style={{ borderColor: ACCENT }}>
          <Text size={13} bold wrap>
            {held.copy ? "Sao chép" : "Cắt"}: {many(held.paths)}
          </Text>
          <Text size={12} color={SUB} wrap>
            {path ? "Mở tới thư mục muốn để vào rồi bấm Dán." : "Mở một ổ hoặc thư mục trước, rồi bấm Dán."}
          </Text>
          <Focusable style={{ display: "flex", gap: "8px", marginTop: "9px" }}>
            {path && (
              <Button main disabled={!!moving} open={put}>
                Dán vào đây
              </Button>
            )}
            <Button
              open={() => {
                held = undefined;
                changed();
              }}
            >
              Thôi
            </Button>
          </Focusable>
        </Card>
      )}
      {marked && (
        <Card style={{ borderColor: ACCENT }}>
          <Text size={13} bold>
            Đã chọn {chosen.length} mục{bytes.some((one) => one.dir) ? "" : `, ${size(bytes.reduce((sum, one) => sum + one.size, 0))}`}
          </Text>
          <Focusable style={grid}>
            <Button open={() => drop(true)}>Chép vào…</Button>
            <Button open={() => drop(false)}>Chuyển vào…</Button>
            <Button open={() => askPack(chosen, changed)}>Nén</Button>
            <Button
              open={() =>
                trash(chosen, undefined, () => {
                  setMarked(undefined);
                  changed();
                })
              }
            >
              Xóa
            </Button>
            <Button open={() => setMarked(new Set(entries.map((one) => one.path)))}>Chọn hết</Button>
            <Button open={() => setMarked(undefined)}>Bỏ chọn</Button>
          </Focusable>
        </Card>
      )}
      {problem && <Empty>{problem}</Empty>}
      {!path && !start && !problem && <Empty>Đang xem các ổ</Empty>}
      {!path && start && (
        <>
          <Head>Ổ đĩa</Head>
          <List>
            {start.roots.map((root) => (
              <ListRow
                key={root.path}
                left={<LuHardDrive color={SUB} size={19} style={{ flex: "none" }} />}
                title={rootName(root)}
                text={`${root.path}, trống ${size(root.free ?? 0)}`}
                open={() => go(root.path)}
              />
            ))}
          </List>
          {start.games.length > 0 && (
            <>
              <Head right={start.games.length}>Game đã cài ngoài Steam</Head>
              <List>
                {start.games.map((game) => (
                  <ListRow
                    key={game.path}
                    left={
                      game.steam || game.shortcuts.length ? (
                        <Art title={game.title} steam={game.steam} shape="small" style={{ width: "74px", height: "35px", borderRadius: "6px", flex: "none" }} />
                      ) : (
                        <LuGamepad2 color={GREEN} size={19} style={{ flex: "none" }} />
                      )
                    }
                    title={game.title}
                    text={game.shortcuts.length || shortcutOf(game.title) ? "Có trong Steam" : "Chưa có trong Steam, bấm để thêm"}
                    color={game.shortcuts.length || shortcutOf(game.title) ? GREEN : SUB}
                    open={() => showModal(<GameSheet game={game} go={go} changed={changed} />)}
                    more={[() => go(game.path), "Mở thư mục"]}
                  />
                ))}
              </List>
            </>
          )}
          <Head right={bin?.length ?? ""}>Thùng rác</Head>
          {bin && !bin.length && <Empty>Trống.</Empty>}
          {!!bin?.length && (
            <>
              <List>
                {bin.map((one) => (
                  <ListRow
                    key={one.id}
                    left={<LuTrash2 color={SUB} style={{ flex: "none" }} />}
                    title={one.name}
                    text={size(one.size)}
                    open={() => thrown(one)}
                  />
                ))}
              </List>
              <Button icon={<LuTrash2 />} open={() => forGood()}>
                Dọn thùng rác
              </Button>
            </>
          )}
        </>
      )}
      {path && (
        <>
          <Way path={path} roots={start?.roots ?? []} go={go} />
          <Focusable style={{ display: "flex", gap: "8px" }}>
            <Button icon={<LuCornerLeftUp />} open={() => go(folder?.up ?? undefined)}>
              Lên
            </Button>
            <Button icon={<LuFolderPlus />} open={() => showModal(<NewFolder path={path} done={changed} />)}>
              Tạo
            </Button>
            <Button
              icon={<LuArrowDownUp />}
              open={() => {
                const all = Object.keys(ORDERS) as (keyof typeof ORDERS)[];
                order = all[(all.indexOf(order) + 1) % all.length];
                changed();
              }}
            >
              {ORDERS[order]}
            </Button>
          </Focusable>
          <Text size={11} color={SUB} wrap>
            A mở, X thao tác, Y chọn nhiều, B lên thư mục trên, LT và RT cuộn nhanh.
          </Text>
          {!folder && !problem && <Empty>Đang mở</Empty>}
          {folder && !entries.length && <Empty>Thư mục trống.</Empty>}
          {!!entries.length && (
            <List>
              {entries.map((entry, at) => (
                <ListRow
                  key={entry.path}
                  first={from?.startsWith(`${path}/`) ? from === entry.path : at === 0}
                  chosen={marked?.has(entry.path)}
                  left={icon(entry, marked?.has(entry.path))}
                  title={entry.name}
                  text={`${entry.dir ? "Thư mục" : size(entry.size)}${entry.modifiedMs ? `, ${ago(entry.modifiedMs)}` : ""}`}
                  open={() => (marked ? mark(entry.path) : entry.dir ? go(entry.path) : act(entry))}
                  more={[() => act(entry), "Thao tác"]}
                  mark={[() => mark(entry.path), "Chọn nhiều"]}
                />
              ))}
            </List>
          )}
          {folder?.more && <Text size={11} color={SUB}>Chỉ hiện 400 mục đầu.</Text>}
        </>
      )}
    </>
  );
}
