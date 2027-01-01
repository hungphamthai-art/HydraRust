import { ConfirmModal, Focusable, Menu, MenuItem, ModalRoot, TextField, showContextMenu, showModal, staticClasses } from "@decky/ui";
import { addEventListener, removeEventListener } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { LuAppWindow, LuFile, LuFolder, LuFolderOpen, LuImage, LuKeyboard, LuLink, LuPower, LuUpload, LuVolume2, LuVolumeX } from "react-icons/lu";

import { pickFile, pickFolder } from "./browse";
import { Button, Empty } from "./kit";
import { BAD, Box, Choice, DIM, FINE, Icon, Item, Label, PadRow, Pill, Row, T, Tag, Thumb, WARN } from "./panel";
import { ask, hub, loadPc, move, pairPc, part, pcWhy, playPc, stopMove } from "./pc";
import type { PcGame, PcState } from "./pc";
import { remote, streams } from "./remote";
import type { Pc } from "./remote";
import { ago, say, size } from "./shared";
import { Styles } from "./theme";

/** What only the Game Hub on the PC can do, on the page of that PC. */

/** The digits, until the PC took them. */
function Pairing({ uuid, closeModal }: { uuid: string; closeModal?: () => void }) {
  const [end, setEnd] = useState<{ good: boolean; text: string }>();
  const [, again] = useState(0);
  const gone = useRef(false);
  useEffect(() => {
    void pairPc(uuid, () => gone.current).then((said) => !gone.current && setEnd(said));
    const timer = setInterval(() => again((n) => n + 1), 500);
    return () => {
      gone.current = true;
      clearInterval(timer);
    };
  }, []);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Ghép với Game Hub trên PC</div>
      <div style={{ minHeight: "96px", display: "flex", flexDirection: "column", justifyContent: "center", gap: "8px", margin: "6px 0 14px" }}>
        {end ? (
          <div style={{ fontSize: "15px", color: end.good ? FINE : WARN }}>{end.text}</div>
        ) : hub.code ? (
          <>
            <div style={{ fontSize: "44px", lineHeight: "50px", fontWeight: 800, letterSpacing: "0.16em" }}>{hub.code}</div>
            <div style={{ fontSize: "13px" }}>Nhập 6 số này trong Game Hub trên PC. Mã dùng một lần, trong 2 phút.</div>
          </>
        ) : (
          <div style={{ fontSize: "14px" }}>Đang tìm Game Hub trên PC</div>
        )}
      </div>
      <Button open={() => closeModal?.()}>{end ? "Đóng" : "Hủy"}</Button>
    </ModalRoot>
  );
}

const act = async (uuid: string, what: string, body: object | null, good: string) => {
  const done = await ask(uuid, what, body);
  say("PC", done.error ? pcWhy(done.error) : good);
  return done;
};
const HOLDS: Record<string, string> = { game: "Game đang chạy, phần chưa lưu có thể mất.", save: "Save đang chép lên Drive.", files: "Đang chép file." };
const POWER: [string, string, string][] = [["sleep", "Ngủ", "Đã gửi lệnh ngủ."], ["lock", "Khóa màn hình", "Đã khóa màn hình PC."], ["restart", "Khởi động lại", "PC khởi động lại sau 15 giây."], ["off", "Tắt máy", "PC tắt sau 15 giây."]];
async function power(pc: Pc, what: string, name: string, good: string): Promise<void> {
  const first = await ask(pc.uuid, "power", { what });
  if (!first.confirm) return say("PC", first.error ? pcWhy(first.error) : good);
  const holds: string[] = first.holds ?? [];
  showModal(
    <ConfirmModal
      strTitle={`${name} ${pc.name}?`}
      strDescription={holds.length ? holds.map((one) => HOLDS[one] ?? one).join(" ") : "Không có game hay việc nào đang chạy."}
      strOKButtonText={name}
      strCancelButtonText="Hủy"
      onOK={() => void act(pc.uuid, "power", { what, sure: holds }, good)}
    />,
  );
}
const powerMenu = (pc: Pc) =>
  showContextMenu(
    <Menu label="Nguồn PC">
      {POWER.map(([what, name, good]) => <MenuItem key={what} onSelected={() => void power(pc, what, name, good)}>{name}</MenuItem>)}
      <MenuItem onSelected={() => void act(pc.uuid, "power/cancel", null, "Đã hủy lệnh tắt máy.")}>Hủy lệnh tắt máy</MenuItem>
    </Menu>,
  );

interface Shown { id: number; title: string; program: string; front: boolean }
function Windows({ pc, closeModal }: { pc: Pc; closeModal?: () => void }) {
  const [list, setList] = useState<Shown[]>();
  const [problem, setProblem] = useState("");
  const load = () => ask(pc.uuid, "windows").then((done) => (done.error ? setProblem(pcWhy(done.error)) : setList(done.windows)));
  useEffect(() => void load(), []);
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Cửa sổ trên PC</div>
      <Focusable className="gh-n" style={{ padding: 0, minHeight: 0, display: "flex", flexDirection: "column", gap: "8px", margin: "8px 0 12px", maxHeight: "56vh", overflowY: "auto" }}>
        {problem || !list ? <div>{problem || "Đang xem"}</div> : !list.length ? <div>Không có cửa sổ nào đang mở.</div> : list.map((one) => (
          <Focusable key={one.id} flow-children="horizontal" style={{ display: "flex", gap: "8px", alignItems: "center" }}>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{one.title}</div>
              <div style={{ fontSize: "11px", opacity: 0.7 }}>{one.program}{one.front ? ", đang ở trước" : ""}</div>
            </div>
            <div style={{ flex: "none" }}><Button open={() => void act(pc.uuid, "window/focus", { id: one.id }, `Đã chuyển sang ${one.title}`).then(load)}>Mở</Button></div>
            <div style={{ flex: "none" }}><Button open={() => showModal(<ConfirmModal strTitle={`Đóng ${one.title}?`} strDescription="Giống bấm dấu X trên PC. App có thể hỏi lưu." strOKButtonText="Đóng" strCancelButtonText="Hủy" onOK={() => void act(pc.uuid, "window/close", { id: one.id }, "Đã gửi lệnh đóng").then(() => setTimeout(load, 800))} />)}>Đóng</Button></div>
          </Focusable>
        ))}
      </Focusable>
      <Button open={() => closeModal?.()}>Xong</Button>
    </ModalRoot>
  );
}

const KEYS: [string, string][] = [["alt-tab", "Alt+Tab"], ["windows", "Windows"], ["desktop", "Ra Desktop"], ["tasks", "Task Manager"], ["copy", "Sao chép"], ["paste", "Dán"], ["enter", "Enter"], ["escape", "Esc"], ["fullscreen", "Alt+Enter"]];
function Typing({ pc, closeModal }: { pc: Pc; closeModal?: () => void }) {
  const [text, setText] = useState("");
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>Gõ vào PC</div>
      <div style={{ fontSize: "12px", opacity: 0.75, margin: "2px 0 8px" }}>Chữ đi vào ô đang chọn trên PC, có dấu tiếng Việt.</div>
      <TextField value={text} onChange={(event) => setText(event.target.value)} />
      <div style={{ margin: "10px 0" }}><Button main disabled={!text} open={() => void act(pc.uuid, "text", { text }, "Đã gõ vào PC.").then((done) => !done.error && setText(""))}>Gửi</Button></div>
      <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "8px", marginBottom: "12px" }}>
        {KEYS.map(([name, label]) => <Button key={name} open={() => void ask(pc.uuid, "keys", { name }).then((done) => done.error && say("PC", pcWhy(done.error)))}>{label}</Button>)}
      </Focusable>
      <Button open={() => closeModal?.()}>Xong</Button>
    </ModalRoot>
  );
}

interface Given { id: string; name: string; write: boolean; there: boolean }
interface Row2 { name: string; dir: boolean; size: number; atMs: number }
function Files({ pc, closeModal }: { pc: Pc; closeModal?: () => void }) {
  const [given, setGiven] = useState<Given[]>();
  const [at, setAt] = useState<{ folder: Given; path: string[] }>();
  const [rows, setRows] = useState<Row2[]>();
  const [note, setNote] = useState("");
  const [moving, setMoving] = useState<{ name: string; part: number }>();
  useEffect(() => {
    void ask(pc.uuid, "folders").then((done) => (done.error ? setNote(pcWhy(done.error)) : setGiven(done.folders)));
    const heard = addEventListener<[{ name: string; part: number }]>("pc_move", setMoving);
    return () => void removeEventListener("pc_move", heard);
  }, []);
  const open = async (folder: Given, path: string[]) => {
    setNote("");
    const done = await ask(pc.uuid, "files/list", { folder: folder.id, path: path.join("/") });
    if (done.error) return setNote(pcWhy(done.error));
    setAt({ folder, path });
    setRows(done.files);
  };
  const run = async (name: string, path: string, here: string, up: boolean) => {
    if (!at) return;
    setMoving({ name, part: 0 });
    setNote("");
    const done = await move(pc.uuid, at.folder.id, path, here, up).catch((error) => ({ error: String(error), path: "" }));
    setMoving(undefined);
    setNote(done.error ? pcWhy(done.error) : up ? `Đã gửi ${name} sang PC.` : `Đã chép về ${done.path}`);
    if (up) await open(at.folder, at.path);
  };
  const take = (name: string) => pickFolder("Chép về đâu?", "Chép vào đây", undefined, (here) => void run(name, [...at!.path, name].join("/"), here, false));
  const send = () => pickFile("Chọn file gửi sang PC", undefined, (here) => void run(here.split("/").pop()!, [...at!.path, here.split("/").pop()!].join("/"), here, true));
  const back = () => (at?.path.length ? void open(at.folder, at.path.slice(0, -1)) : (setAt(undefined), setRows(undefined)));
  return (
    <ModalRoot closeModal={closeModal} onCancel={at ? back : closeModal}>
      <Styles />
      <div className={staticClasses.Title}>{at ? [at.folder.name, ...at.path].join(" / ") : "File trên PC"}</div>
      <div style={{ height: "34px", fontSize: "13px", display: "flex", alignItems: "center", gap: "10px" }}>
        {moving ? <><span style={{ flex: 1 }}>{moving.name}: {Math.floor(moving.part * 100)}%</span><div style={{ flex: "none" }}><Button open={() => void stopMove()}>Dừng</Button></div></> : note}
      </div>
      <Focusable className="gh-n" style={{ padding: 0, minHeight: 0, display: "flex", flexDirection: "column", gap: "6px", maxHeight: "50vh", overflowY: "auto", marginBottom: "12px" }}>
        {!at && given?.map((one) => <Item key={one.id} left={<Icon><LuFolderOpen /></Icon>} title={one.name} text={!one.there ? "Không còn thư mục này" : one.write ? "Xem và gửi file" : "Chỉ xem"} open={() => void open(one, [])} />)}
        {!at && given && !given.length && <div>Chưa có thư mục nào. Trên PC, mở Game Hub, Điều khiển từ xa, Thêm thư mục.</div>}
        {at && rows?.map((one) => <Item key={one.name} left={<Icon>{one.dir ? <LuFolder /> : <LuFile />}</Icon>} title={one.name} text={one.dir ? undefined : `${size(one.size)}, ${ago(one.atMs)}`} open={() => (one.dir ? void open(at.folder, [...at.path, one.name]) : !moving && take(one.name))} />)}
        {at && rows && !rows.length && <div>Thư mục trống.</div>}
      </Focusable>
      <Focusable flow-children="horizontal" style={{ display: "flex", gap: "8px" }}>
        {at && <Button open={back}>Lên một cấp</Button>}
        {at?.folder.write && <Button disabled={!!moving} open={send}>Gửi file sang đây</Button>}
        <Button open={() => closeModal?.()}>Đóng</Button>
      </Focusable>
    </ModalRoot>
  );
}

/** Numbers of the PC, never of this device. */
function Numbers({ state }: { state?: PcState }) {
  const s = state?.stats;
  const old = !state?.atMs || Date.now() - state.atMs > 60_000;
  const one = (name: string, value: string | null | undefined) => (
    <div style={{ flex: 1, minWidth: 0 }}>
      <T size={10.5} color={DIM}>{name}</T>
      <T size={13} bold={700}>{old || value === null || value === undefined ? "—" : value}</T>
    </div>
  );
  const gb = (n?: number | null) => (n ? `${(n / 1e9).toFixed(1)} GB` : null);
  return (
    <Row gap={8}>
      {one("CPU PC", s && s.cpu !== null ? `${s.cpu}%` : null)}
      {one("GPU PC", s && s.gpu !== null ? `${s.gpu}%` : null)}
      {one("Nhiệt", s && s.gpuC !== null ? `${s.gpuC}°C` : null)}
      {one("RAM", gb(s?.ramUsed))}
    </Row>
  );
}

export function PcHub({ pc, online }: { pc: Pc; online: boolean }) {
  const uuid = pc.uuid;
  const [all, setAll] = useState(false);
  useEffect(() => {
    void loadPc(uuid);
  }, [uuid]);
  const known = hub.known[uuid];
  useEffect(() => {
    if (!known || !online) return undefined;
    void loadPc(uuid);
    const timer = setInterval(() => !document.hidden && !remote.job && void loadPc(uuid), 6000);
    return () => clearInterval(timer);
  }, [uuid, known, online]);
  if (known === undefined) return null;
  if (!known) {
    return <Item left={<Icon color="var(--gh-accent)"><LuLink /></Icon>} title="Ghép với Game Hub trên PC" text="Mở mọi game, 1080p, file, nguồn máy" open={() => showModal(<Pairing uuid={uuid} />)} />;
  }
  const state = hub.states[uuid];
  const games = hub.games[uuid] ?? [];
  const running = games.find((one) => state?.games?.some((now) => now.id === one.id));
  const busy = !!remote.job || streams();
  const may = (right: string) => state?.rights?.[right] !== false;
  const sound = state?.sound;
  const loud = (body: object) => void ask(uuid, "sound", body).then((done) => (done.error ? say("PC", pcWhy(done.error)) : loadPc(uuid)));
  const quit = (game: PcGame) => showModal(<ConfirmModal strTitle={`Thoát ${game.title} trên PC?`} strDescription="Hãy lưu game trước. Game được yêu cầu đóng như bấm dấu X, không bị ép tắt." strOKButtonText="Thoát game" strCancelButtonText="Hủy" onOK={() => void act(uuid, "quit", { id: game.id }, "Đã yêu cầu game đóng.").then(() => setTimeout(() => void loadPc(uuid), 3000))} />);
  const shown = all ? games : games.slice(0, 6);
  return (
    <>
      <Box style={{ gap: "7px" }}>
        <Row>
          <T size={12} bold style={{ flex: 1 }}>Game Hub trên PC</T>
          <Tag color={state?.error || !online ? WARN : FINE}>{!online ? "Chờ PC" : !state ? "Đang hỏi" : state.error ? "Chưa vào được" : state.locked ? "Đang khóa màn hình" : "Đã nối"}</Tag>
        </Row>
        {state?.error && online ? <T size={11} color={WARN} lines={2}>{pcWhy(state.error)}</T> : <Numbers state={state} />}
      </Box>
      {running && <PadRow gap={6}>
        <Pill wide main off={busy} open={() => void playPc(uuid, running)}>Tiếp tục {running.title}</Pill>
        <Pill off={busy || !may("play")} open={() => quit(running)}>Thoát</Pill>
      </PadRow>}
      <PadRow gap={6}>
        <Pill wide off={!may("power")} icon={<LuPower />} open={() => powerMenu(pc)}>Nguồn</Pill>
        <Pill wide off={!may("apps")} icon={<LuAppWindow />} open={() => showModal(<Windows pc={pc} />)}>Cửa sổ</Pill>
        <Pill wide off={!may("keys")} icon={<LuKeyboard />} open={() => showModal(<Typing pc={pc} />)}>Gõ</Pill>
      </PadRow>
      <PadRow gap={6}>
        <Pill wide off={!may("files")} icon={<LuUpload />} open={() => showModal(<Files pc={pc} />)}>File</Pill>
        <Pill wide off={!may("shot")} icon={<LuImage />} open={() => void act(uuid, "shot", null, "Đã chụp, lưu trong Pictures, Game Hub trên PC.")}>Chụp</Pill>
        <Pill wide off={!sound || !may("sound")} icon={sound?.mute ? <LuVolumeX /> : <LuVolume2 />} open={() => loud({ mute: !sound?.mute })}>{sound?.mute ? "Bật tiếng" : "Tắt tiếng"}</Pill>
      </PadRow>
      {sound && may("sound") && <Choice value={[0, 20, 40, 60, 80, 100].reduce((a, b) => (Math.abs(b - sound.level) < Math.abs(a - sound.level) ? b : a))} options={[0, 20, 40, 60, 80, 100].map((one): [number, string] => [one, `${one}`])} change={(level) => loud({ level })} />}
      {state?.held && <T size={11} color={DIM}>{`Màn PC đang ${state.held.during.width}×${state.held.during.height}, tự về ${state.held.before.width}×${state.held.before.height}`}</T>}
      <Label right={games.length ? `${games.length} game` : undefined}>Game trên PC</Label>
      {!games.length && <Empty>{online ? "Chưa thấy game nào." : "Danh sách hiện khi PC bật."}</Empty>}
      {shown.map((game) => (
        <Item key={game.id} keyed={game.id} left={<Thumb title={game.title} steam={game.steam} />} title={game.title} text={game.lost ? "Mất file chạy" : game.running || running?.id === game.id ? "Đang chạy" : game.lastMs ? `Chơi ${ago(game.lastMs)}` : undefined} color={game.lost ? BAD : running?.id === game.id ? FINE : undefined} open={() => void playPc(uuid, game)} />
      ))}
      {games.length > 6 && <Pill open={() => setAll(!all)}>{all ? "Thu gọn" : `Xem đủ ${games.length} game`}</Pill>}
    </>
  );
}
export const unpair = (pc: Pc) =>
  showModal(<ConfirmModal strTitle="Hủy ghép với Game Hub trên PC?" strDescription="Moonlight, Sunshine và Tailscale vẫn giữ nguyên." strOKButtonText="Hủy ghép" strCancelButtonText="Đóng" onOK={() => void part(pc.uuid).then(() => loadPc(pc.uuid))} />);
