import { DialogButton, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import { LuCornerLeftUp, LuFile, LuFolder, LuFolderPlus, LuHardDrive } from "react-icons/lu";

import { Rows, ask } from "./install";
import { GREEN, GREY, explain, size } from "./shared";

/** Choosing a folder or a file with the pad: A opens, B closes, and the
 * button on top takes the folder that is open. */

export interface Entry {
  name: string;
  path: string;
  dir: boolean;
  size: number;
  modifiedMs?: number;
}
export interface Folder {
  path: string;
  up: string | null;
  more: boolean;
  entries: Entry[];
}
export interface Root {
  name: string;
  path: string;
  free: number | null;
}

export async function get<T>(what: string, details: object = {}): Promise<T> {
  const answer = await ask(what, details);
  if (answer && typeof answer.error === "string") throw new Error(answer.error);
  return answer as T;
}
export const why = (error: unknown) => explain(error instanceof Error ? error.message : String(error));
export const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
export const parentOf = (path: string) => path.slice(0, path.lastIndexOf("/"));
export const rootName = (root: Root) => (root.name === "Ổ" ? nameOf(root.path) : root.name);

const row = { display: "flex", alignItems: "center", gap: "10px", textAlign: "left" } as const;

function Browser(props: {
  title: string;
  start?: string;
  files: boolean;
  button: string;
  done: (path: string) => void;
  closeModal?: () => void;
}) {
  const [path, setPath] = useState(props.start);
  const [roots, setRoots] = useState<Root[]>([]);
  const [folder, setFolder] = useState<Folder>();
  const [problem, setProblem] = useState("");
  const [naming, setNaming] = useState<string>();
  const asked = useRef(0);
  const look = (next?: string) => {
    const now = ++asked.current;
    setPath(next);
    setFolder(undefined);
    setProblem("");
    if (!next) return;
    get<Folder>("list", { path: next }).then(
      (answer) => now === asked.current && setFolder(answer),
      (error) => now === asked.current && setProblem(why(error)),
    );
  };
  useEffect(() => {
    get<{ roots: Root[] }>("places").then((answer) => setRoots(answer.roots), (error) => setProblem(why(error)));
    look(props.start);
  }, []);
  const take = (one: string) => {
    props.closeModal?.();
    props.done(one);
  };
  const make = async () => {
    const name = naming?.trim();
    setNaming(undefined);
    if (!name || !path) return;
    try {
      await get("make-folder", { path, name });
      look(`${path}/${name}`);
    } catch (error) {
      setProblem(why(error));
    }
  };
  const entries = (folder?.entries ?? []).filter((one) => one.dir || props.files);
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>{props.title}</div>
      <div style={{ fontSize: "12px", opacity: 0.75, margin: "4px 0 8px", overflowWrap: "anywhere" }}>
        {problem || path || "Chọn ổ đĩa"}
      </div>
      {naming !== undefined ? (
        <>
          <TextField label="Tên thư mục mới" value={naming} focusOnMount onChange={(event) => setNaming(event.target.value)} />
          <Focusable style={{ display: "flex", gap: "8px", marginTop: "10px" }}>
            <DialogButton onClick={make}>Tạo</DialogButton>
            <DialogButton onClick={() => setNaming(undefined)}>Thôi</DialogButton>
          </Focusable>
        </>
      ) : (
        <>
          {path && (
            <Focusable style={{ display: "flex", gap: "8px", marginBottom: "8px" }}>
              {!props.files && <DialogButton onClick={() => take(path)}>{props.button}</DialogButton>}
              <DialogButton style={{ minWidth: 0 }} onClick={() => look(folder?.up ?? undefined)}>
                <LuCornerLeftUp /> Lên trên
              </DialogButton>
              {!props.files && (
                <DialogButton style={{ minWidth: 0 }} onClick={() => setNaming("")}>
                  <LuFolderPlus /> Tạo mới
                </DialogButton>
              )}
            </Focusable>
          )}
          <Rows key={path ?? ""} style={{ maxHeight: "46vh" }}>
            {!path &&
              roots.map((root) => (
                <DialogButton key={root.path} style={row} onClick={() => look(root.path)}>
                  <LuHardDrive style={{ flex: "none" }} />
                  <span style={{ overflowWrap: "anywhere" }}>
                    {rootName(root)}, trống {size(root.free ?? 0)}
                  </span>
                </DialogButton>
              ))}
            {path && !folder && !problem && <div>Đang mở</div>}
            {folder && !entries.length && <div>{props.files ? "Thư mục trống." : "Không có thư mục con."}</div>}
            {entries.map((one) => (
              <DialogButton key={one.path} style={row} onClick={() => (one.dir ? look(one.path) : take(one.path))}>
                {one.dir ? <LuFolder color={GREEN} style={{ flex: "none" }} /> : <LuFile color={GREY} style={{ flex: "none" }} />}
                <span style={{ overflowWrap: "anywhere" }}>{one.name}</span>
              </DialogButton>
            ))}
          </Rows>
        </>
      )}
    </ModalRoot>
  );
}

export const pickFolder = (title: string, button: string, start: string | undefined, done: (path: string) => void) =>
  showModal(<Browser title={title} button={button} start={start} files={false} done={done} />);
export const pickFile = (title: string, start: string | undefined, done: (path: string) => void) =>
  showModal(<Browser title={title} button="" start={start} files done={done} />);
