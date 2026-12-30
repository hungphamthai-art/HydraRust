import { DialogButton, Dropdown, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { callable } from "@decky/api";
import { useEffect, useState } from "react";

import { pickFile } from "./browse";
import { OWN, Rows, addGame, ask, openInstaller, protons, runProgram, setPicker } from "./install";
import type { StoreGame, Tool } from "./install";
import { Art, shortcutOf } from "./kit";
import { AMBER, GREEN, explain, minor, say, size } from "./shared";
import { shortcuts } from "./steamtime";

/**
 * From a folder to a game in Steam: which file is the game, what it is
 * called, how it starts. Every step is one window for the pad.
 */

type Role = "game" | "launcher" | "setup" | "server" | "other" | "crash" | "uninstall";
interface Program {
  path: string;
  below: string;
  role: Role;
  size: number;
  best: boolean;
}
const ROLES: Record<Role, string> = {
  game: "Game chính",
  launcher: "Launcher",
  setup: "Bộ cài",
  server: "Server",
  other: "File phụ",
  crash: "Báo lỗi",
  uninstall: "Gỡ cài đặt",
};

const searchSteam = callable<[text: string], { id: number; name: string }[] | { error: string }>("search_steam");
const why = (error: unknown) => explain(error instanceof Error ? error.message : String(error));
const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const folderOf = (path: string) => path.slice(0, path.lastIndexOf("/"));
const small = { fontSize: "11px", opacity: 0.7, overflowWrap: "anywhere" } as const;
/** `Hades.II-Repack` for a search. */
const readable = (name: string) =>
  name
    .replace(/\.(exe|msi|bat|sh|x86_64|appimage)$/i, "")
    .replace(/[\[(].*?[\])]/g, " ")
    .replace(/[._]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();

// ---- which file

function Programs(props: {
  folder: string;
  title: string;
  done: (path: string, role: Role) => void;
  closeModal?: () => void;
}) {
  const [list, setList] = useState<Program[]>();
  const [all, setAll] = useState(false);
  const [problem, setProblem] = useState("");
  useEffect(() => {
    ask("programs", { path: props.folder, title: props.title }).then(
      (answer) => {
        if (answer?.error) setProblem(explain(answer.error));
        setList(answer?.programs ?? []);
      },
      (error) => {
        setProblem(why(error));
        setList([]);
      },
    );
  }, []);
  const take = (path: string, role: Role) => {
    props.closeModal?.();
    props.done(path, role);
  };
  const usual = (list ?? []).filter((one) => all || ["game", "launcher", "setup"].includes(one.role));
  const hidden = (list?.length ?? 0) - usual.length;
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>File nào mở {props.title || nameOf(props.folder)}?</div>
      <div style={{ ...small, margin: "4px 0 10px" }}>
        {problem || (!list ? "Đang tìm file chạy" : list.length ? props.folder : "Không thấy file chạy nào trong thư mục này.")}
      </div>
      <Rows>
        {usual.map((one) => (
          <DialogButton key={one.path} style={{ textAlign: "left" }} onClick={() => take(one.path, one.role)}>
            <div style={{ display: "flex", justifyContent: "space-between", gap: "10px" }}>
              <span style={{ overflowWrap: "anywhere" }}>{nameOf(one.path)}</span>
              <span style={{ flex: "none", fontSize: "12px", color: one.best ? GREEN : one.role === "setup" ? AMBER : undefined }}>
                {one.best ? "Nên chọn" : ROLES[one.role]}
              </span>
            </div>
            <div style={small}>
              {one.below.includes("/") ? `${folderOf(one.below)}, ` : ""}
              {size(one.size)}
            </div>
          </DialogButton>
        ))}
        {hidden > 0 && <DialogButton onClick={() => setAll(true)}>Hiện {hidden} file phụ</DialogButton>}
        <DialogButton
          onClick={() => {
            props.closeModal?.();
            pickFile("Chọn file chạy game", props.folder, (path) => props.done(path, "game"));
          }}
        >
          Tự tìm trong thư mục
        </DialogButton>
      </Rows>
    </ModalRoot>
  );
}

// ---- which game

function Name(props: { start: string; done: (game: StoreGame) => void; closeModal?: () => void }) {
  const [text, setText] = useState(props.start);
  const [list, setList] = useState<{ id: number; name: string }[]>([]);
  const [note, setNote] = useState("");
  const look = async () => {
    setNote("Đang tìm");
    const answer = await searchSteam(text).catch((error) => ({ error: String(error) }));
    setNote(Array.isArray(answer) ? (answer.length ? "" : "Không thấy. Thử tên tiếng Anh ngắn hơn, hoặc dùng tên bạn gõ.") : explain(answer.error));
    if (Array.isArray(answer)) setList(answer.slice(0, 8));
  };
  useEffect(() => {
    look();
  }, []);
  const take = (game: StoreGame) => {
    props.closeModal?.();
    props.done(game);
  };
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>Đây là game nào?</div>
      <TextField label="Tên game" value={text} onChange={(event) => setText(event.target.value)} />
      <Focusable style={{ display: "flex", gap: "8px", margin: "8px 0" }}>
        <DialogButton onClick={look}>Tìm</DialogButton>
        <DialogButton disabled={!text.trim()} onClick={() => take({ shop: OWN, objectId: "", title: text.trim() })}>
          Dùng tên này
        </DialogButton>
      </Focusable>
      {note && <div style={minor}>{note}</div>}
      <Rows>
        {list.map((one) => (
          <DialogButton
            key={one.id}
            style={{ display: "flex", alignItems: "center", gap: "12px", textAlign: "left" }}
            onClick={() => take({ shop: "steam", objectId: String(one.id), title: one.name })}
          >
            <Art title={one.name} steam={one.id} shape="small" style={{ width: "92px", height: "43px", borderRadius: "5px" }} />
            {one.name}
          </DialogButton>
        ))}
      </Rows>
    </ModalRoot>
  );
}

// ---- how it starts

/** Left to the app: the newest GE-Proton, as for every game it adds. */
const AUTO = " auto";
const details = (id: number) => (window as any).appDetailsStore?.GetAppDetails?.(id);

function Sheet(props: { game: StoreGame; program: string; id?: number; done?: () => void; closeModal?: () => void }) {
  const known = props.id ?? shortcutOf(props.game.title);
  const before = known ? details(known) : undefined;
  const linux = !/\.(exe|msi|bat)$/i.test(props.program);
  const [name, setName] = useState(props.game.title);
  const [options, setOptions] = useState<string>(before?.strLaunchOptions ?? "");
  // Steam may not have said yet what is there: nothing is written over then
  const [typed, setTyped] = useState(false);
  const [tools, setTools] = useState<Tool[]>([]);
  const [proton, setProton] = useState<string>(linux ? "" : before?.strCompatToolName || AUTO);
  const [working, setWorking] = useState(false);
  useEffect(() => {
    const any = known ?? shortcuts()[0]?.appid;
    if (any) protons(any).then(setTools);
  }, []);
  const save = async () => {
    setWorking(true);
    try {
      const game = { ...props.game, title: name.trim() || props.game.title };
      if (game.shop !== OWN) {
        const answer = await ask("choose", { ...game, program: props.program });
        if (answer?.error) throw new Error(answer.error);
      }
      await addGame(game, props.program, {
        id: known,
        options: typed ? options : undefined,
        proton: proton === AUTO ? undefined : proton,
      });
      props.closeModal?.();
      props.done?.();
    } catch (error) {
      setWorking(false);
      say(name, why(error));
    }
  };
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>{known ? "Sửa game trong Steam" : "Thêm vào Steam"}</div>
      <Rows style={{ marginTop: "8px" }}>
        <TextField label="Tên trong Steam" value={name} onChange={(event) => setName(event.target.value)} />
        <DialogButton
          style={{ textAlign: "left" }}
          onClick={() => {
            props.closeModal?.();
            showModal(
              <Programs
                folder={folderOf(props.program)}
                title={name}
                done={(program) => showModal(<Sheet {...props} closeModal={undefined} program={program} />)}
              />,
            );
          }}
        >
          <div>File chạy: {nameOf(props.program)}. Bấm để đổi</div>
          <div style={small}>Chạy trong {folderOf(props.program)}</div>
        </DialogButton>
        {!linux && (
          <Focusable>
            <div style={{ ...minor, marginBottom: "4px" }}>Proton</div>
            <Dropdown
              rgOptions={[
                { data: AUTO, label: known ? "Giữ như đang dùng" : "Tự chọn (GE-Proton mới nhất)" },
                ...tools.map((tool) => ({ data: tool.strToolName, label: tool.strDisplayName || tool.strToolName })),
              ]}
              selectedOption={proton}
              onChange={(option) => setProton(option.data)}
            />
          </Focusable>
        )}
        <TextField label="Tùy chọn khởi chạy, để trống cũng được" value={options} onChange={(event) => {
            setTyped(true);
            setOptions(event.target.value);
          }} />
        <DialogButton disabled={working} onClick={save}>
          {working ? "Đang lưu" : known ? "Lưu" : "Thêm vào Steam"}
        </DialogButton>
      </Rows>
    </ModalRoot>
  );
}

// ---- the way through

/** A file or a folder is a game: up to its place in Steam. */
export function toSteam(from: { folder?: string; program?: string; game?: StoreGame; id?: number; done?: () => void }): void {
  const named = (program: string, role: Role) => {
    const next = (game: StoreGame) => {
      if (role === "setup") openInstaller(game, program);
      else showModal(<Sheet game={game} program={program} id={from.id} done={from.done} />);
    };
    if (from.game) next(from.game);
    else showModal(<Name start={readable(nameOf(from.folder ?? folderOf(program)))} done={next} />);
  };
  if (from.program) named(from.program, "game");
  else if (from.folder) {
    showModal(<Programs folder={from.folder} title={from.game?.title ?? readable(nameOf(from.folder))} done={named} />);
  }
}

/** The file is an installer: which game it installs, then where to. */
export const toInstall = (program: string) =>
  showModal(<Name start={readable(nameOf(folderOf(program)))} done={(game) => openInstaller(game, program)} />);

export const runNow = (program: string) =>
  runProgram(program).catch((error) => say(nameOf(program), why(error)));

/** After an installer, when more than one file may be the game. */
setPicker((game, list) => {
  const folders = list.map(folderOf);
  // the folder that holds them all
  let top = folders[0] ?? "";
  while (top && !folders.every((one) => one === top || one.startsWith(`${top}/`))) top = folderOf(top);
  toSteam({ folder: top, game });
});
