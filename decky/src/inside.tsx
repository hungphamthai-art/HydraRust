import { ConfirmModal, DialogButton, Focusable, Menu, MenuItem, ModalRoot, TextField, showContextMenu, showModal, staticClasses } from "@decky/ui";
import { FileSelectionType, openFilePicker } from "@decky/api";
import { useEffect, useState } from "react";

import { callable } from "./calls";
import { games } from "./data";
import { AMBER, Empty, GREEN, Head, Press, SUB, Text } from "./kit";
import { ago, explain, size, time } from "./shared";
import type { Game, Version } from "./shared";
import { Styles } from "./theme";

/** One version of a save, looked into: its files, where each would be written,
 * and both can be put right before anything is. */

interface Aim {
  ids: Record<string, string>;
  folders: Record<string, string>;
  /** Files left out, and files that get another name: `place/file`. */
  skip: string[];
  names: Record<string, string>;
  /** What only lies there is put away, too. */
  clear: boolean;
  /** Not remembered for the next time. */
  once: boolean;
}
interface Numbered {
  id: string;
  files: number;
  size: number;
  modifiedMs: number;
}
interface InsideFile {
  relative: string;
  size: number;
  modifiedMs: number;
  target?: string | null;
  state: "" | "new" | "same" | "changed";
  skipped?: boolean;
}
interface Spot {
  at: number;
  place: string;
  savedId?: string | null;
  folder?: string | null;
  picked: boolean;
  error?: string | null;
  files: InsideFile[];
}
export interface Inside {
  spots: Spot[];
  ids: { id: string; to?: string | null; beside: Numbered[] }[];
  remove: string[];
  /** Only there, and stays. */
  beside?: string[];
  running: boolean;
  error?: string;
}
const lookInto = callable<[game: string, system: string, version: string, aim: Aim], Inside>("look_into");
export const chooseInto = callable<[game: string, system: string, version: string, aim: Aim], { error?: string }>("choose_into");

const first = (text: string) => text[0].toUpperCase() + text.slice(1);
const NONE: Aim = { ids: {}, folders: {}, skip: [], names: {}, clear: false, once: false };
export const isAimed = (aim: Aim) => Object.keys(aim.folders).length > 0 || aim.skip.length > 0 || Object.keys(aim.names).length > 0 || Object.entries(aim.ids).some(([from, to]) => from !== to);
/** A path the way the game sees it. */
export const shown = (path: string) => path.replace(/^.*\/drive_c\//, "C:/").replace(/^(\/var)?\/home\/[^/]+\//, "~/");
const below = (path: string, folder?: string | null) => (folder && path.startsWith(`${folder}/`) ? path.slice(folder.length + 1) : shown(path));

/** A name for a file, typed. */
function Rename({ name, done, closeModal }: { name: string; done: (name: string) => void; closeModal?: () => void }) {
  const [text, setText] = useState(name);
  return (
    <ConfirmModal strTitle="Tên file ở chỗ ghi" strDescription="Gồm cả thư mục con, ví dụ: slot1/save.dat. File trên Drive giữ nguyên tên." strOKButtonText="Dùng tên này" strCancelButtonText="Không" bOKDisabled={!text.trim()} onOK={() => done(text.trim().replace(/^\/+/, ""))} closeModal={closeModal} onCancel={closeModal}>
      <TextField value={text} focusOnMount onChange={(event) => setText(event.target.value)} />
    </ConfirmModal>
  );
}

/** Steam's own picture of the game, the last one before the save was made. */
interface Shot { strUrl: string; nCreated: number }
async function shotBefore(app: number | undefined, ms: number): Promise<Shot | undefined> {
  try {
    const all: Shot[] = (await (window as any).SteamClient?.Screenshots?.GetAllLocalScreenshots?.(app)) ?? [];
    return all.filter((one) => one.nCreated * 1000 <= ms + 60_000 && ms - one.nCreated * 1000 < 6 * 3600_000).sort((a, b) => b.nCreated - a.nCreated)[0];
  } catch {
    return undefined;
  }
}

const STATES: Record<InsideFile["state"], [string, string]> = {
  "": ["Chưa rõ chỗ ghi", SUB],
  new: ["Ghi mới", GREEN],
  same: ["Giống trên máy", SUB],
  changed: ["Thay file đang có", AMBER],
};
const wrapped = { fontSize: "12px", lineHeight: "16px", wordBreak: "break-all" as const };
const button = { minWidth: 0, flex: 1, padding: "9px 10px", fontSize: "13px" };
const row = { display: "flex", gap: "7px" };

export function InsideModal({ game, version, use, more, closeModal }: {
  game: Game;
  version: Version;
  /** Writes it; the page before says how it went. */
  use: (aim: Aim | undefined) => void;
  /** What else can be done with it. */
  more: [name: string, run: () => void][];
  closeModal?: () => void;
}) {
  const [aim, setAim] = useState<Aim>(NONE);
  const [found, setFound] = useState<Inside>();
  const [looking, setLooking] = useState(true);
  const [editing, setEditing] = useState("");
  const [typed, setTyped] = useState("");
  const [all, setAll] = useState(false);
  const [wrong, setWrong] = useState("");
  const [origin, setOrigin] = useState(false);
  const [shot, setShot] = useState<Shot>();
  useEffect(() => {
    const own = games().find((one) => one.title === game.title);
    if (own) void shotBefore(own.shortcut ?? own.steams?.appid, version.createdMs).then(setShot);
  }, []);
  const look = async (next: Aim) => {
    setLooking(true);
    setWrong("");
    const answer = await lookInto(game.game, game.system, version.id, next).catch((error): Inside => ({ error: String(error), spots: [], ids: [], remove: [], running: false }));
    setLooking(false);
    if (answer.error) {
      // what was shown before still holds
      setWrong(explain(answer.error));
      if (!found) setFound({ ...answer, spots: [], ids: [], remove: [] });
      return;
    }
    setAim(next);
    setFound(answer);
  };
  useEffect(() => void look(NONE), []);
  const change = (id: string, to: string) => {
    setEditing("");
    setTyped("");
    void look({ ...aim, ids: { ...aim.ids, [id]: to } });
  };
  const pick = async (spot: Spot) => {
    const from = spot.folder?.replace(/\/[^/]*$/, "") || "/home";
    const chosen = await openFilePicker(FileSelectionType.FOLDER, from, false, true, undefined, undefined, true, true).catch(
      // the folder isn't there yet
      () => openFilePicker(FileSelectionType.FOLDER, "/home", false, true, undefined, undefined, true, true).catch(() => undefined),
    );
    const path = chosen?.realpath || chosen?.path;
    if (path) await look({ ...aim, folders: { ...aim.folders, [spot.at]: path } });
  };
  const every = found?.spots.flatMap((spot) => spot.files) ?? [];
  const files = every.filter((one) => !one.skipped);
  const file = (spot: Spot, one: InsideFile) => {
    const key = `${spot.at}/${one.relative}`;
    const { [key]: renamed, ...names } = aim.names;
    showContextMenu(
      <Menu label={renamed ?? one.relative}>
        <MenuItem onSelected={() => void look({ ...aim, skip: one.skipped ? aim.skip.filter((other) => other !== key) : [...aim.skip, key] })}>{one.skipped ? "Ghi file này" : "Không ghi file này"}</MenuItem>
        {every.length > 1 && <MenuItem onSelected={() => void look({ ...aim, skip: found!.spots.flatMap((s) => s.files.map((f) => `${s.at}/${f.relative}`)).filter((other) => other !== key) })}>Chỉ ghi mình file này</MenuItem>}
        <MenuItem onSelected={() => showModal(<Rename name={renamed ?? one.relative} done={(name) => void look({ ...aim, names: name === one.relative ? names : { ...aim.names, [key]: name } })} />)}>Đổi tên khi ghi</MenuItem>
        {renamed && <MenuItem onSelected={() => void look({ ...aim, names })}>Về tên cũ</MenuItem>}
      </Menu>,
    );
  };
  const missing = found?.spots.find((spot) => spot.error)?.error;
  const aimed = isAimed(aim);
  const count = (state: InsideFile["state"]) => files.filter((one) => one.state === state).length;
  const write = () =>
    showModal(
      <ConfirmModal
        strTitle={aimed ? "Ghi vào chỗ bạn chọn?" : "Dùng bản này?"}
        strDescription={
          <div>
            {found?.spots.map((spot) => <div key={spot.at} style={{ ...wrapped, marginBottom: "4px" }}>{shown(spot.folder ?? "")}</div>)}
            <div style={{ marginTop: "8px" }}>
              {first([count("changed") && `Thay ${count("changed")} file`, count("new") && `thêm ${count("new")} file`, found?.remove.length && `cất đi ${found.remove.length} file không có trong bản này`].filter(Boolean).join(", ") || "Trên máy đã giống bản này")}.
              {" "}Save đang có được cất lại trước, lấy lại được ở mục Theo dõi save.
              {aim.skip.length > 0 && ` Bỏ qua ${aim.skip.length} file: game có thể cần đủ cả nhóm file mới đọc được save.`}
              {aim.once ? " Chỉ lần này, lần sau app vẫn theo chỗ cũ." : Object.keys(aim.folders).length > 0 ? " Từ giờ app coi thư mục này là chỗ save của game." : ""}
            </div>
          </div>
        }
        strOKButtonText="Ghi"
        strCancelButtonText="Không"
        onOK={() => {
          closeModal?.();
          use(aimed ? aim : undefined);
        }}
      />,
    );
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>{version.note || time(version.createdMs)}</div>
      <div className="gh" style={{ padding: 0, marginTop: "6px" }}>
        <Text color={SUB}>{[game.title, version.device, `${version.files} file`, size(version.size), version.newest ? "mới nhất" : ""].filter(Boolean).join(" · ")}</Text>
        <Focusable flow-children="horizontal" style={row}>
          <DialogButton style={button} disabled={looking || !found || !!found.error || !!missing || found.running} onClick={write}>
            {aimed ? "Ghi vào chỗ này" : "Dùng bản này"}
          </DialogButton>
          {more.map(([name, run]) => (
            <DialogButton key={name} style={button} onClick={() => { closeModal?.(); run(); }}>{name}</DialogButton>
          ))}
        </Focusable>
        {shot && <img src={shot.strUrl} onError={() => setShot(undefined)} style={{ width: "100%", maxHeight: "170px", objectFit: "cover", borderRadius: "10px", flex: "none" }} />}
        {found?.running && <Text color={AMBER} wrap>Game đang chạy. Đóng game rồi mới ghi được.</Text>}
        {wrong && <Text color={AMBER} wrap>{wrong}</Text>}
        {!found && <Empty>Đang đọc bản save</Empty>}
        {found && !found.error && (
          <>
            <Head right={looking ? "Đang xem lại" : aimed ? "Đã chỉnh" : undefined}>Sẽ ghi vào</Head>
            {found.spots.map((spot) => (
              <div key={spot.at} className="gh-card" style={{ padding: "10px 12px", display: "flex", flexDirection: "column", gap: "8px", flex: "none" }}>
                <div style={wrapped}>{spot.folder ? shown(spot.folder) : "Chưa biết ghi vào đâu"}</div>
                {spot.error && <Text color={AMBER} wrap>{explain(spot.error)}</Text>}
                <Focusable flow-children="horizontal" style={row}>
                  <DialogButton style={button} disabled={looking} onClick={() => void pick(spot)}>Chọn thư mục khác</DialogButton>
                  {spot.picked && (
                    <DialogButton style={button} disabled={looking} onClick={() => { const folders = { ...aim.folders }; delete folders[spot.at]; void look({ ...aim, folders }); }}>Về chỗ cũ</DialogButton>
                  )}
                </Focusable>
              </div>
            ))}
            {found.ids.map((one) => (
              <div key={one.id} className="gh-card" style={{ padding: "10px 12px", display: "flex", flexDirection: "column", gap: "8px", flex: "none" }}>
                <Text wrap bold>{one.to && one.to !== one.id ? `ID ${one.id} đổi thành ${one.to}` : `ID trong đường dẫn: ${one.id}`}</Text>
                {editing !== one.id ? (
                  <Focusable flow-children="horizontal" style={row}>
                    <DialogButton style={button} disabled={looking} onClick={() => { setEditing(one.id); setTyped(""); }}>Đổi ID</DialogButton>
                    {one.to && one.to !== one.id && <DialogButton style={button} disabled={looking} onClick={() => change(one.id, one.id)}>Về ID cũ</DialogButton>}
                  </Focusable>
                ) : (
                  <Focusable style={{ display: "flex", flexDirection: "column", gap: "7px" }}>
                    {[...one.beside, ...(one.beside.some((other) => other.id === one.id) ? [] : [{ id: one.id, files: 0, size: 0, modifiedMs: 0 }])].map((other) => (
                      <DialogButton key={other.id} style={{ ...button, textAlign: "left" }} onClick={() => change(one.id, other.id)}>
                        {other.id}
                        <div style={{ fontSize: "11px", opacity: 0.7 }}>{[other.files ? `${other.files} file, ${size(other.size)}, lưu ${ago(other.modifiedMs)}` : "Trống", other.id === one.id ? "đang chọn sẵn" : ""].filter(Boolean).join(", ")}</div>
                      </DialogButton>
                    ))}
                    <TextField label="Hoặc nhập ID khác" value={typed} onChange={(event) => setTyped(event.target.value.trim())} />
                    <Focusable flow-children="horizontal" style={row}>
                      <DialogButton style={button} disabled={!/^[\w-]{1,40}$/.test(typed)} onClick={() => change(one.id, typed)}>Dùng ID này</DialogButton>
                      <DialogButton style={button} onClick={() => setEditing("")}>Thôi</DialogButton>
                    </Focusable>
                  </Focusable>
                )}
              </div>
            ))}
            {aimed && (
              <Focusable flow-children="horizontal" style={row}>
                <DialogButton style={button} disabled={looking} onClick={() => void look({ ...aim, once: !aim.once })}>{aim.once ? "Chỉ lần này" : "Nhớ cho bản cài này"}</DialogButton>
                <DialogButton style={button} disabled={looking} onClick={() => void look(NONE)}>Về gợi ý đầu</DialogButton>
              </Focusable>
            )}
            <Head right={`${files.length}/${every.length} file`}>Bên trong</Head>
            <DialogButton style={{ padding: "8px", fontSize: "12px" }} onClick={() => setOrigin(!origin)}>{origin ? "Đang xem: tên trên Drive" : "Đang xem: chỗ sẽ ghi trên máy"}</DialogButton>
            {found.spots.map((spot) => (
              <Focusable key={spot.at} className="gh-card" style={{ padding: "4px", display: "flex", flexDirection: "column", gap: "2px", flex: "none" }}>
                {origin && <div style={{ ...wrapped, color: SUB, padding: "6px 8px 0" }}>{`${spot.place}${spot.savedId ? `, ID ${spot.savedId}` : ""}`}</div>}
                {spot.files.slice(0, all ? 300 : 12).map((one) => (
                  <Press key={one.relative} className="gh-press" open={() => file(spot, one)} style={{ padding: "6px 8px", opacity: one.skipped ? 0.5 : 1, background: "transparent", border: 0, display: "block", minHeight: 0 }}>
                    <div style={wrapped}>{!origin && one.target ? below(one.target, spot.folder) : one.relative}</div>
                    <div style={{ fontSize: "11px", lineHeight: "15px", color: SUB }}>
                      {size(one.size)} · {time(one.modifiedMs)} · <span style={{ color: one.skipped ? SUB : STATES[one.state][1] }}>{one.skipped ? "Không ghi" : STATES[one.state][0]}</span>
                    </div>
                  </Press>
                ))}
                {spot.files.length > 12 && <DialogButton style={{ padding: "8px", fontSize: "12px" }} onClick={() => setAll(!all)}>{all ? "Thu gọn" : `Còn ${spot.files.length - 12} file`}</DialogButton>}
              </Focusable>
            ))}
            {(found.beside?.length ?? 0) > 0 && (
              <>
                <Head right={`${found.beside!.length} file`}>Chỉ có trên máy, giữ nguyên</Head>
                <div className="gh-card" style={{ padding: "10px 12px", display: "flex", flexDirection: "column", gap: "8px", flex: "none" }}>
                  {found.beside!.slice(0, 20).map((path) => <div key={path} style={wrapped}>{shown(path)}</div>)}
                  <DialogButton style={button} disabled={looking} onClick={() => void look({ ...aim, clear: true })}>Cất các file này đi khi ghi</DialogButton>
                </div>
              </>
            )}
            {found.remove.length > 0 && (
              <>
                <Head right={`${found.remove.length} file`}>Đang có, sẽ cất đi</Head>
                <Focusable className="gh-card" onActivate={() => undefined} style={{ padding: "10px 12px", flex: "none" }}>
                  {found.remove.slice(0, 20).map((path) => <div key={path} style={wrapped}>{shown(path)}</div>)}
                  {aim.clear && <DialogButton style={{ ...button, marginTop: "8px" }} disabled={looking} onClick={() => void look({ ...aim, clear: false })}>Giữ nguyên các file này</DialogButton>}
                </Focusable>
              </>
            )}
          </>
        )}
      </div>
    </ModalRoot>
  );
}
