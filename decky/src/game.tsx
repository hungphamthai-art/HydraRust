import { callable } from "./calls";
import { blockedFile, fileTitle, guesses, installerFile, keyOf, matchesGame } from "./detect";
import { loadSaves, loadTrophies, state } from "./data";
import { Dropdown, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { GoButton as DialogButton } from "./busy";
import { useEffect, useState, useRef } from "react";

import { pickFile } from "./browse";
import { OWN, Rows, addGame, ask, openInstaller, protons, runProgram, setPicker } from "./install";
import type { StoreGame, Tool } from "./install";
import { Art, Banner, shortcutOf } from "./kit";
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
  suggest?: boolean;
  title: string;
  done: (path: string, role: Role) => void;
  closeModal?: () => void;
}) {
  const [list, setList] = useState<Program[]>();
  const [folder, setFolder] = useState(props.folder);
  const [all, setAll] = useState(false);
  const [problem, setProblem] = useState("");
  useEffect(() => {
    let active = true;
    setList(undefined);
    setProblem("");
    ask("programs", { path: folder, title: props.title }).then(
      (answer) => {
        if (!active) return;
        const exact = (answer?.programs ?? []).filter((p: Program) => p.role === "game" && matchesGame(p.path, props.title));
        if (props.suggest && folder === props.folder && exact.length === 1) return take(exact[0].path, "game");
        if (answer?.error) setProblem(explain(answer.error));
        setList(answer?.programs ?? []);
      },
      (error) => {
        setProblem(why(error));
        setList([]);
      },
    );
    return () => { active = false; };
  }, [folder]);
  const above = folderOf(folder);
  const other = () => {
    props.closeModal?.();
    pickFile("Chọn file chạy game", folder, (path) => props.done(path, "game"));
  };
  const take = (path: string, role: Role) => {
    props.closeModal?.();
    props.done(path, role);
  };
  const usual = (list ?? []).filter(one => !blockedFile(one.path,props.title)).filter((one) => all || ["game", "launcher", "setup"].includes(one.role));
  const hidden = (list?.length ?? 0) - usual.length;
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>File nào mở {props.title || nameOf(folder)}?</div>
      <div style={{ ...small, margin: "4px 0 10px" }}>
        {problem || (!list ? "Đang tìm file chạy" : list.length ? folder : `Không có file chạy nào trong ${folder}`)}
      </div>
      <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px", marginBottom: "8px" }}>
        <DialogButton style={{ minWidth: 0 }} onClick={other}>Duyệt thư mục khác</DialogButton>
        {above.split("/").length > 3 && <DialogButton style={{ minWidth: 0 }} onClick={() => setFolder(above)}>Lên trên</DialogButton>}
      </Focusable>
      <Rows key={folder}>
        {usual.map((one) => (
          <DialogButton key={one.path} style={{ textAlign: "left" }} onClick={() => take(one.path, one.role)}>
            <div style={{ display: "flex", justifyContent: "space-between", gap: "10px" }}>
              <span style={{ overflowWrap: "anywhere" }}>{nameOf(one.path)}</span>
              <span style={{ flex: "none", fontSize: "12px", color: one.best ? GREEN : one.role === "setup" ? AMBER : undefined }}>
                {one.best && matchesGame(one.path,props.title) ? "Nên chọn" : ROLES[one.role]}
              </span>
            </div>
            <div style={small}>
              {one.below.includes("/") ? `${folderOf(one.below)}, ` : ""}
              {size(one.size)}
            </div>
          </DialogButton>
        ))}
        {!all && hidden > 0 && <DialogButton onClick={() => setAll(true)}>Hiện {hidden} file phụ</DialogButton>}
      </Rows>
    </ModalRoot>
  );
}

// ---- which game

function Name(props: { start: string; done: (game: StoreGame) => void; closeModal?: () => void }) {
  const [text, setText] = useState(props.start);
  const [list, setList] = useState<{ id: number; name: string }[]>([]);
  const [note, setNote] = useState("");
  const request=useRef(0);
  const look = async () => {
    const ticket=++request.current;
    setNote("Đang tìm");
    const answer = await searchSteam(text).catch((error) => ({ error: String(error) }));
    if(ticket!==request.current)return;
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
      <TextField label="Tên game" value={text} onChange={(event) => {request.current++;setList([]);setNote("");setText(event.target.value);}} />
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
  const [program, setProgram] = useState(props.program);
  const [selected, setSelected] = useState(props.game);
  const known = props.id ?? shortcutOf(selected.title);
  const before = known ? details(known) : undefined;
  const linux = !/\.(exe|msi|bat)$/i.test(program);
  const [options, setOptions] = useState<string>(before?.strLaunchOptions ?? "");
  const [typed, setTyped] = useState(false);
  const [tools, setTools] = useState<Tool[]>([]);
  const [proton, setProton] = useState<string>(before?.strCompatToolName || AUTO);
  const [working, setWorking] = useState(false);
  const [advanced, setAdvanced] = useState(false);
  const [problem, setProblem] = useState(blockedFile(program,selected.title));
  const saving = useRef(false);
  useEffect(() => {
    const app = known ?? shortcuts()[0]?.appid;
    if (app) protons(app).then(setTools);
  }, [known]);
  const save = async () => {
    if (saving.current) return;
    const warning = blockedFile(program, selected.title);
    if (warning || installerFile(program)) return setProblem(warning || "Hãy chọn file chạy sau khi cài.");
    saving.current = true;
    setWorking(true);
    setProblem("");
    try {
      if (selected.shop !== OWN) {
        const answer = await ask("choose", { ...selected, program });
        if (answer?.error) throw new Error(answer.error);
      }
      await addGame(selected, program, {
        id: known, options: typed ? options : undefined,
        proton: linux ? "" : proton === AUTO ? undefined : proton,
      });
      // Keep the existing watcher's cloud policy and the user's auto-sync setting.
      void Promise.allSettled([loadSaves(), loadTrophies()]);
      props.closeModal?.();
      props.done?.();
    } catch (error) {
      saving.current = false;
      setWorking(false);
      setProblem(why(error));
    }
  };
  const change = (path: string, role: Role) => {
    if (role !== "game" && role !== "launcher" || installerFile(path)) {
      setProblem("Hãy chọn file chạy game, không chọn bộ cài hoặc công cụ phụ.");
      return;
    }
    if (blockedFile(path,selected.title)) return setProblem(blockedFile(path,selected.title));
    setProgram(path);
    setProblem("");
  };
  return (
    <ModalRoot closeModal={() => { if (!saving.current) props.closeModal?.(); }}>
      <div style={{width:"min(86vw, 350px)", background:"#0c192a", padding:12, borderRadius:14, color:"white"}}>
        <div style={{fontWeight:700, marginBottom:8}}>{known ? "Sửa game trong Steam" : "Thêm game"}</div>
        <div style={{position:"relative", background:"#16263d", borderRadius:10, overflow:"hidden"}}>
          <Banner key={selected.title} title={selected.title} steam={selected.shop === "steam" ? Number(selected.objectId) : undefined} height={102}/>
          <div style={{position:"relative", marginTop:-46, padding:"20px 12px 10px", background:"linear-gradient(transparent,#08101eed 40%)", fontSize:21, fontWeight:800, overflowWrap:"anywhere"}}>{selected.title}</div>
        </div>
        <Rows style={{marginTop:8, maxHeight:"43vh"}}>
          <DialogButton disabled={working} style={{textAlign:"left",whiteSpace:"normal", overflowWrap:"anywhere"}} onClick={() =>
            showModal(<Programs folder={folderOf(program)} title={selected.title} done={change}/>)}>
            File chạy › <div style={{fontSize:13}}>{nameOf(program)}</div>
          </DialogButton>
          {!linux && <Focusable>
            <div style={{fontSize:13}}>Proton</div>
            <Dropdown rgOptions={[
              { data:AUTO, label:known ? "Giữ như đang dùng" : "Tự động" },
              ...tools.map(t => ({data:t.strToolName,label:t.strDisplayName || t.strToolName})),
            ]} selectedOption={proton} onChange={o => setProton(o.data)}/>
          </Focusable>}
          <div style={{fontSize:13,lineHeight:1.65}}>✓ Thêm vào Thư viện<br/>
            {state.about?.connected && state.about.auto !== false ? "✓ Tự đồng bộ save và thành tựu khi chơi" : "" + (state.about?.connected ? "Tự động đang tắt" : "Chưa kết nối Drive")}
          </div>
          <DialogButton disabled={working} onClick={() => setAdvanced(!advanced)}>Tên game và tùy chọn {advanced ? "−" : "+"}</DialogButton>
          {advanced && <>
            <DialogButton disabled={working} onClick={() => showModal(<Name start={selected.title} done={game => {
              setSelected(game); setProton(AUTO); setOptions(""); setTyped(false);
            }}/>) }>Đổi game hoặc tên</DialogButton>
            <TextField label="Tùy chọn khởi chạy" value={options} onChange={event => { setTyped(true); setOptions(event.target.value); }}/>
            <div style={small}>{program}</div>
          </>}
        </Rows>
        {problem && <div style={{color:AMBER,overflowWrap:"anywhere"}}>{problem}</div>}
        <DialogButton {...{autoFocus:true,preferredFocus:true}} style={{width:"100%",marginTop:8,background:"#0874c5",color:"white"}} disabled={working} onClick={save}>
          {working ? "Đang lưu…" : known ? "Lưu thay đổi" : "Thêm vào Steam"}
        </DialogButton>
        <DialogButton style={{width:"100%",marginTop:5}} disabled={working} onClick={props.closeModal}>Quay lại</DialogButton>
      </div>
    </ModalRoot>
  );
}

function Identify(props: {program:string; done:(game:StoreGame)=>void; closeModal?:()=>void}) {
  useEffect(() => {
    let active = true;
    const names = guesses(props.program);
    const run = async () => {
      const answers = await Promise.all(names.map(async query => {
        const result = await searchSteam(query).catch(() => []);
        return Array.isArray(result) ? result.filter(g => keyOf(g.name) === keyOf(query)) : [];
      }));
      if (!active) return;
      const exact = [...new Map(answers.flat().map(g => [g.id,g])).values()];
      props.closeModal?.();
      if (exact.length === 1 && (names.length === 1 || matchesGame(props.program, exact[0].name) ||
          keyOf(names[0]) === keyOf(exact[0].name) && keyOf(names[1]) === keyOf(names[0]))) {
        props.done({shop:"steam",objectId:String(exact[0].id),title:exact[0].name});
      } else showModal(<Name start={names[0] ?? fileTitle(props.program)} done={props.done}/>);
    };
    void run();
    return () => { active = false; };
  }, []);
  return <ModalRoot closeModal={props.closeModal}><div>Đang tìm tên và ảnh game…</div></ModalRoot>;
}

// ---- the way through

/** A file or a folder is a game: up to its place in Steam. */
export function toSteam(from: { folder?: string; program?: string; game?: StoreGame; id?: number; done?: () => void }): void {
  const named = (program: string, role: Role) => {
    const next = (game: StoreGame) => {
      if (role === "setup" || installerFile(program)) openInstaller(game, program);
      else showModal(<Sheet game={game} program={program} id={from.id} done={from.done} />);
    };
    const warning = blockedFile(program, from.game?.title ?? "");
    if (warning) {
      say(from.game?.title ?? "Chọn file",warning);
      pickFile("Chọn lại file chạy", folderOf(program), path => named(path, "game"));
      return;
    }
    if (from.game) next(from.game);
    else showModal(<Identify program={program} done={next} />);
  };
  if (from.program) named(from.program, "game");
  else if (from.folder) {
    showModal(<Programs suggest folder={from.folder} title={from.game?.title ?? readable(nameOf(from.folder))} done={named} />);
  }
}

/** From the game's page: its files are looked for where they can be, and else
 * the user shows them. */
export async function chooseProgram(game: StoreGame, folder?: string, done?: () => void): Promise<void> {
  let at = folder;
  if (!at) {
    const own = await ask("library", {}).catch(() => []);
    const same = Array.isArray(own) && own.find((one) => (game.objectId ? one.shop === game.shop && one.objectId === game.objectId : one.title === game.title));
    if (same?.program && !blockedFile(same.program, game.title)) at = folderOf(same.program);
  }
  if (at) toSteam({ folder: at, game, done });
  else pickFile(`File chạy của ${game.title}`, undefined, (program) => toSteam({ program, game, done }));
}

/** Any program on the device, which may be a game nobody knows yet. */
export const addProgram = (done?: () => void) =>
  pickFile("Chọn file .exe của game", undefined, (program) => toSteam({ program, done }));

/** The file is an installer: which game it installs, then where to. */
export const toInstall = (program: string) =>
  showModal(<Name start={readable(nameOf(folderOf(program)))} done={(game) => openInstaller(game, program)} />);

export const runNow = (program: string) =>
  runProgram(program).catch((error) => say(nameOf(program), why(error)));

/** After an installer, when more than one file may be the game. */
setPicker((game, list) => {
  const allowed = list.filter(path => !blockedFile(path,game.title));
  if (!allowed.length) {
    say(game.title, blockedFile(list[0] ?? "",game.title) || "Cần chọn file chạy.");
    pickFile("Chọn file chạy của "+game.title, undefined, program => toSteam({program,game}));
    return;
  }
  const exact = allowed.filter(path => matchesGame(path, game.title));
  if (exact.length === 1) return toSteam({program:exact[0], game});
  const folders = allowed.map(folderOf);
  // the folder that holds them all
  let top = folders[0] ?? "";
  while (top && !folders.every((one) => one === top || one.startsWith(`${top}/`))) top = folderOf(top);
  if (top) toSteam({ folder: top, game });
  else pickFile("Chọn file chạy", undefined, program => toSteam({program, game}));
});
