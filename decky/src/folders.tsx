import { ConfirmModal, DialogButton, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { callable } from "@decky/api";
import { useEffect, useState } from "react";
import { LuArchive, LuCornerLeftUp, LuFile, LuFolder, LuFolderPlus, LuGamepad2, LuHardDrive, LuPlay, LuTrash2 } from "react-icons/lu";

import { addGame, ask, openInstaller, runProgram } from "./install";
import type { StoreGame } from "./install";
import { Art, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, SUB, Text, line } from "./kit";
import { explain, say, size } from "./shared";

/** The user's files, as in a file manager: copy, move, rename, unpack, run,
 * delete. What is deleted waits in a bin until the user empties it. */

interface Entry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
}
interface Folder {
  path: string;
  up: string | null;
  more: boolean;
  entries: Entry[];
}
interface Start {
  roots: { name: string; path: string; free: number | null }[];
  games: { title: string; path: string }[];
  moving: { name: string; done: number; total: number } | null;
}
interface Thrown {
  id: string;
  name: string;
  from: string;
  size: number;
}
type Shortcuts = { id: number; program: string }[];
type Found = { id: number; name: string }[];

const searchSteam = callable<[text: string], Found | { error: string }>("search_steam");
const steam = () => (window as any).SteamClient;

/** Where the user was, and what they picked up to move. */
let here: string | undefined;
let held: { path: string; name: string; copy: boolean } | undefined;

const runs = (name: string) => /\.(exe|msi|bat|appimage|sh|x86_64)$/i.test(name);
const windows = (name: string) => /\.(exe|msi|bat)$/i.test(name);
const packed = (name: string) => /\.(zip|rar|7z|7z\.001|zip\.001|tar|gz|xz|iso)$/i.test(name);

async function get<T>(what: string, details: object = {}): Promise<T> {
  const answer = await ask(what, details);
  if (answer && typeof answer.error === "string") throw new Error(answer.error);
  return answer as T;
}
const why = (error: unknown) => explain(error instanceof Error ? error.message : String(error));
const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const parent = (path: string) => path.slice(0, path.lastIndexOf("/"));

/** Steam goes on starting the game where it is now. */
function repoint(list: Shortcuts): void {
  for (const { id, program } of list) {
    steam().Apps.SetShortcutExe(id, `"${program}"`);
    steam().Apps.SetShortcutStartDir(id, `"${parent(program)}"`);
  }
}

// ---- a program

/** Which game a file is of: its name, pictures and achievements come from
 * there. */
function RunFile({ entry, closeModal }: { entry: Entry; closeModal?: () => void }) {
  const [text, setText] = useState(nameOf(parent(entry.path)).replace(/[._]+/g, " "));
  const [list, setList] = useState<Found>([]);
  const [game, setGame] = useState<StoreGame>();
  const [note, setNote] = useState("");
  const look = async () => {
    setNote("Đang tìm");
    const answer = await searchSteam(text).catch((error) => ({ error: String(error) }));
    setNote(Array.isArray(answer) ? (answer.length ? "" : "Không thấy. Thử tên tiếng Anh ngắn hơn.") : explain(answer.error));
    if (Array.isArray(answer)) setList(answer.slice(0, 6));
  };
  useEffect(() => {
    look();
  }, []);
  const run = async (work: (game: StoreGame) => Promise<void>) => {
    closeModal?.();
    try {
      await work(game!);
    } catch (error) {
      say(entry.name, why(error));
    }
  };
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{entry.name}</div>
      {game ? (
        <Focusable style={{ display: "flex", flexDirection: "column", gap: "8px", marginTop: "10px" }}>
          <div>{game.title}</div>
          <DialogButton onClick={() => run(async (one) => void openInstaller(one, entry.path))}>Đây là file cài: mở trình cài</DialogButton>
          <DialogButton
            onClick={() =>
              run(async (one) => {
                await get("choose", { ...one, program: entry.path });
                await addGame(one, entry.path);
              })
            }
          >
            Đây là file chơi: thêm vào Steam
          </DialogButton>
          <DialogButton onClick={() => setGame(undefined)}>Chọn game khác</DialogButton>
        </Focusable>
      ) : (
        <>
          <div style={{ fontSize: "13px", margin: "4px 0 8px" }}>File này của game nào?</div>
          <TextField label="Tên game" value={text} onChange={(event) => setText(event.target.value)} />
          <DialogButton style={{ margin: "8px 0" }} onClick={look}>
            Tìm
          </DialogButton>
          {note && <div style={{ fontSize: "13px" }}>{note}</div>}
          <Focusable style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
            {list.map((one) => (
              <DialogButton
                key={one.id}
                style={{ display: "flex", alignItems: "center", gap: "12px", textAlign: "left" }}
                onClick={() => setGame({ shop: "steam", objectId: String(one.id), title: one.name })}
              >
                <Art title={one.name} steam={one.id} shape="small" style={{ width: "92px", height: "43px", borderRadius: "5px" }} />
                {one.name}
              </DialogButton>
            ))}
          </Focusable>
        </>
      )}
    </ModalRoot>
  );
}

// ---- what can be done with one thing

function Actions(props: { entry: Entry; open?: () => void; changed: () => void; closeModal?: () => void }) {
  const { entry, changed } = props;
  const [bytes, setBytes] = useState<number | undefined>(entry.dir ? undefined : entry.size);
  useEffect(() => {
    if (entry.dir) get<{ size: number }>("size", { path: entry.path }).then((answer) => setBytes(answer.size), () => undefined);
  }, []);
  const close = (then: () => void) => () => {
    props.closeModal?.();
    then();
  };
  const pick = (copy: boolean) => {
    held = { path: entry.path, name: entry.name, copy };
    changed();
  };
  const trash = () =>
    showModal(
      <ConfirmModal
        strTitle={`Xóa ${entry.name}?`}
        strDescription={`${entry.path}${bytes === undefined ? "" : `, ${size(bytes)}`}. Chuyển vào thùng rác của Game Hub và bỏ game khỏi Steam. Dung lượng chỉ được trả lại khi bạn dọn thùng rác.`}
        strOKButtonText="Xóa"
        strCancelButtonText="Hủy"
        bDestructiveWarning
        onOK={async () => {
          try {
            const answer = await get<{ shortcuts: Shortcuts }>("trash", { path: entry.path });
            answer.shortcuts.forEach((one) => steam().Apps.RemoveShortcut(one.id));
            say(entry.name, "Đã chuyển vào thùng rác.");
          } catch (error) {
            say(entry.name, why(error));
          }
          changed();
        }}
      />,
    );
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>{entry.name}</div>
      <div style={{ fontSize: "12px", opacity: 0.75, margin: "4px 0 10px", overflowWrap: "anywhere" }}>
        {entry.path}, {bytes === undefined ? "đang đo dung lượng" : size(bytes)}
      </div>
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
        {props.open && <DialogButton onClick={close(props.open)}>Mở thư mục</DialogButton>}
        {!entry.dir && runs(entry.name) && (
          <DialogButton onClick={close(() => work(entry.name, () => runProgram(entry.path)))}>Chạy luôn</DialogButton>
        )}
        {!entry.dir && /\.exe$/i.test(entry.name) && (
          <DialogButton onClick={close(() => showModal(<RunFile entry={entry} />))}>
            Cài hoặc chơi, có tên và ảnh game
          </DialogButton>
        )}
        {!entry.dir && packed(entry.name) && (
          <DialogButton
            onClick={close(() =>
              work(
                entry.name,
                async () => {
                  setTimeout(changed, 800);
                  await get("unpack-file", { path: entry.path });
                  say(entry.name, "Đã giải nén ra thư mục cùng tên.");
                },
                changed,
              ),
            )}
          >
            Giải nén ra đây
          </DialogButton>
        )}
        <Focusable style={{ display: "flex", gap: "8px" }}>
          <DialogButton onClick={close(() => pick(true))}>Sao chép</DialogButton>
          <DialogButton onClick={close(() => pick(false))}>Di chuyển</DialogButton>
        </Focusable>
        <DialogButton onClick={close(() => showModal(<Rename entry={entry} done={changed} />))}>Đổi tên</DialogButton>
        <DialogButton onClick={close(trash)}>Xóa</DialogButton>
      </Focusable>
    </ModalRoot>
  );
}

async function work(name: string, run: () => Promise<unknown>, then?: () => void): Promise<void> {
  try {
    await run();
  } catch (error) {
    say(name, why(error));
  }
  then?.();
}

function Rename({ entry, done, closeModal }: { entry: Entry; done: () => void; closeModal?: () => void }) {
  const [name, setName] = useState(entry.name);
  const save = () => {
    closeModal?.();
    work(entry.name, async () => repoint((await get<{ shortcuts: Shortcuts }>("rename", { path: entry.path, name })).shortcuts), done);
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

// ---- the page

export function Folders() {
  const [path, setPath] = useState(here);
  const [start, setStart] = useState<Start>();
  const [folder, setFolder] = useState<Folder>();
  const [bin, setBin] = useState<Thrown[]>();
  const [problem, setProblem] = useState("");
  const [count, setCount] = useState(0);
  const changed = () => setCount((now) => now + 1);
  const moving = start?.moving;
  const go = (next?: string) => {
    here = next;
    setFolder(undefined);
    setPath(next);
  };
  useEffect(() => {
    let gone = false;
    const show = <T,>(set: (value: T) => void) => (value: T) => void (gone || (set(value), setProblem("")));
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
    const timer = setInterval(changed, 1500);
    return () => clearInterval(timer);
  }, [!!moving]);

  const put = async () => {
    const what = held;
    if (!what || !path) return;
    held = undefined;
    // the answer comes when it is there: meanwhile the page shows how far it is
    setTimeout(changed, 800);
    try {
      const answer = await get<{ shortcuts?: Shortcuts }>(what.copy ? "copy" : "move", { path: what.path, to: path });
      repoint(answer.shortcuts ?? []);
      say(what.name, what.copy ? "Đã chép xong." : "Đã chuyển xong.");
    } catch (error) {
      say(what.name, why(error));
    }
    changed();
  };
  const act = (entry: Entry, open?: () => void) => showModal(<Actions entry={entry} open={open} changed={changed} />);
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

  return (
    <>
      {moving && (
        <Card>
          <Text bold>Đang xử lý {moving.name}</Text>
          <Text size={11} color={SUB}>
            {moving.total === 100
              ? `Giải nén, ${moving.done}%`
              : moving.total
                ? `${size(moving.done)} trên ${size(moving.total)}`
                : "Đang chuẩn bị"}
          </Text>
          <div style={{ height: "7px" }} />
          <Meter part={moving.total ? moving.done / moving.total : 0} />
        </Card>
      )}
      {held && (
        <Card>
          <Text size={13} bold wrap>
            {held.copy ? "Sao chép" : "Di chuyển"}: {held.name}
          </Text>
          <Text size={12} color={SUB} wrap>
            Mở tới thư mục muốn để vào rồi bấm Dán vào đây.
          </Text>
          <div style={{ display: "flex", gap: "8px", marginTop: "9px" }}>
            {path && (
              <Button main open={put}>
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
          </div>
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
                left={<LuHardDrive color={SUB} style={{ flex: "none" }} />}
                title={root.name === "Ổ" ? nameOf(root.path) : root.name}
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
                    left={<LuGamepad2 color={GREEN} style={{ flex: "none" }} />}
                    title={game.title}
                    text={game.path}
                    open={() =>
                      act({ name: nameOf(game.path), path: game.path, dir: true, size: 0 }, () => go(game.path))
                    }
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
          <Card style={line}>
            <LuFolder color={GREEN} style={{ flex: "none" }} />
            <Text size={12} wrap>
              <span style={{ overflowWrap: "anywhere" }}>{path}</span>
            </Text>
          </Card>
          <div style={{ display: "flex", gap: "8px" }}>
            <Button icon={<LuCornerLeftUp />} open={() => go(folder?.up ?? undefined)}>
              Lên trên
            </Button>
            <Button icon={<LuFolderPlus />} open={() => showModal(<NewFolder path={path} done={changed} />)}>
              Tạo mới
            </Button>
          </div>
          {!folder && !problem && <Empty>Đang mở</Empty>}
          {folder && !folder.entries.length && <Empty>Thư mục trống.</Empty>}
          {!!folder?.entries.length && (
            <List>
              {folder.entries.map((entry) => (
                <ListRow
                  key={entry.path}
                  left={
                    entry.dir ? (
                      <LuFolder color={GREEN} style={{ flex: "none" }} />
                    ) : windows(entry.name) ? (
                      <LuPlay color="#67c1f5" style={{ flex: "none" }} />
                    ) : packed(entry.name) ? (
                      <LuArchive color="#ffb84d" style={{ flex: "none" }} />
                    ) : (
                      <LuFile color={SUB} style={{ flex: "none" }} />
                    )
                  }
                  title={entry.name}
                  text={entry.dir ? "Thư mục" : size(entry.size)}
                  open={() => act(entry, entry.dir ? () => go(entry.path) : undefined)}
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
