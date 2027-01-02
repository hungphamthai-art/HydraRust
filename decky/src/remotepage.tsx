import { ConfirmModal, Menu, MenuItem, ModalRoot, showContextMenu, showModal, staticClasses } from "@decky/ui";
import { useEffect, useState } from "react";
import { LuChevronRight, LuGamepad2, LuInfo, LuMonitor, LuPlay, LuPower, LuRefreshCw, LuSlidersHorizontal, LuUnplug, LuX } from "react-icons/lu";

import { ACCENT, Button, Empty, usePageActs } from "./kit";
import { BAD, Behind, Box, Choice, DIM, FINE, Icon, Item, Label, Pill, PadRow, Row, T, Tag, Thumb, WARN } from "./panel";
import { WAY, check, cut, loadRemote, openMoonlight, play, quitGame, refreshApps, remote, setQuestion, setWish, streams, wakeOnly, watchRemote } from "./remote";
import type { Look, Pc, PcApp, Step, Wish } from "./remote";
import { giveBack, hub } from "./pc";
import { PcHub, unpair } from "./pcparts";
import { ago } from "./shared";

/** The page of the PC that is streamed from. Nothing of it is on the page of
 * a game of this device. */

const STEP: Record<Step, string> = {
  look: "Đang kiểm tra PC",
  wake: "Đang gửi lệnh bật máy",
  wait: "Đã gửi lệnh bật, chờ PC trả lời",
  sunshine: "PC đã vào mạng, chờ Sunshine",
  ready: "Đang chuẩn bị màn hình và game trên PC",
  start: "Đã gửi lệnh mở Moonlight",
  picture: "Moonlight đã mở, chờ có hình",
  quit: "Đang yêu cầu PC đóng game",
  again: "Mất kết nối, đang nối lại",
};
const PROFILE: [NonNullable<Wish["profile"]>, string][] = [["picture", "Đẹp"], ["even", "Cân bằng"], ["fast", "Ít trễ"], ["saving", "Ít data"]];
const BASE: Record<string, { fps: number; bitrate: number; size: string }> = { picture: { fps: 60, bitrate: 50000, size: "1920x1080" }, even: { fps: 60, bitrate: 30000, size: "1920x1080" }, fast: { fps: 120, bitrate: 40000, size: "1920x1080" }, saving: { fps: 60, bitrate: 8000, size: "1920x1080" } };
const NAMES: Record<string, string> = { "1280x720": "720p", "1600x900": "900p", "1920x1080": "1080p", "2560x1440": "1440p", "3840x2160": "4K" };

let shownPc = "";
const desktopOf = (pc: Pc) => pc.apps.find((one) => one.name.toLowerCase() === "desktop");

function stateOf(pc: Pc, look?: Look): [string, string] {
  if (remote.streaming?.uuid === pc.uuid && streams()) return ["Đang stream", FINE];
  if (!look) return ["Chưa kiểm tra", DIM];
  if (look.online) return ["Online", FINE];
  if (look.tried?.some((one) => one.why === "false")) return ["Sai chứng chỉ", BAD];
  return [look.tail ? "PC bật, Sunshine chưa trả lời" : "Chưa liên lạc được", WARN];
}
function roadOf(pc: Pc, look?: Look): string {
  if (!look?.online) return pc.seen.atMs ? `Liên lạc được lần cuối ${ago(pc.seen.atMs)}${pc.seen.way ? `, qua ${WAY[pc.seen.way]}` : ""}` : "Chưa liên lạc lần nào";
  const road = look.way === "tailscale" ? (look.direct ? "Tailscale trực tiếp" : look.relay ? `Tailscale qua relay ${look.relay}` : "Tailscale") : "LAN";
  return `${road} · phản hồi ${look.ms} ms · ${look.proven ? "đã xác minh" : "chờ Moonlight xác minh"}`;
}

/** Another thing runs on the PC: nothing is closed without a word. */
function Busy({ pc, app, running, closeModal }: { pc: Pc; app: PcApp; running: string; closeModal?: () => void }) {
  const now = pc.apps.find((one) => one.name === running);
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>PC đang mở {running || "một mục khác"}</div>
      <div style={{ fontSize: "13px", margin: "6px 0 12px" }}>
        Sunshine chỉ mở một mục mỗi lần.{app.name.toLowerCase() === "desktop" ? " Vào phiên đang chạy rồi bấm Alt+Tab là ra Desktop, game vẫn giữ nguyên." : ""}
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
        {now && <Button main open={() => { closeModal?.(); void play(pc.uuid, now); }}>Tiếp tục {running}</Button>}
        <Button open={() => { closeModal?.(); askQuit(running, () => void play(pc.uuid, app, { quit: true })); }}>Đóng {running || "mục đó"} và mở {app.name}</Button>
        <Button open={() => closeModal?.()}>Hủy</Button>
      </div>
    </ModalRoot>
  );
}
const askQuit = (name: string, run: () => void) =>
  showModal(<ConfirmModal strTitle={`Thoát ${name || "game"} trên PC?`} strDescription="Hãy lưu game trước. Sunshine sẽ đóng game trên PC, phần chưa lưu có thể mất." strOKButtonText="Đã lưu, thoát game" strCancelButtonText="Hủy" onOK={run} />);

setQuestion((what, pc, app, running) => {
  if (what === "busy") return void showModal(<Busy pc={pc} app={app} running={running} />);
  showModal(<ConfirmModal strTitle="Thêm địa chỉ Tailscale vào Moonlight?" strDescription={`Moonlight chưa biết địa chỉ Tailscale của ${pc.name}. Thêm vào thì từ nay kết nối được khi ở ngoài. Ghép nối và cài đặt khác giữ nguyên.`} strOKButtonText="Thêm và kết nối" strCancelButtonText="Hủy" onOK={() => void play(pc.uuid, app, { add: true })} />);
});

/** How it looks; for all of the PC, or for one of its games. */
function Setup({ pc, app, closeModal }: { pc: Pc; app?: PcApp; closeModal?: () => void }) {
  const first = app ? { ...pc.wish, ...pc.games[String(app.id)] } : pc.wish;
  const [wish, setOwn] = useState<Wish>(first);
  const base = BASE[wish.profile ?? "even"] ?? BASE.even;
  const put = (now: Partial<Wish>) => setOwn({ ...wish, ...now });
  const bitrate = wish.bitrate ?? base.bitrate;
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{app ? app.name : "Hình ảnh và âm thanh"}</div>
      <div className="gh-n" style={{ display: "flex", flexDirection: "column", gap: "8px", margin: "8px 0 12px", minHeight: 0 }}>
        <Label>Kiểu</Label>
        <Choice value={wish.profile ?? "even"} options={PROFILE} change={(profile) => setOwn({ ...wish, profile, size: undefined, fps: undefined, bitrate: undefined })} />
        <Label>Độ phân giải</Label>
        <Choice value={wish.size ?? base.size} options={Object.entries(NAMES)} change={(size) => put({ size })} />
        <Label>FPS của stream</Label>
        <Choice value={wish.fps ?? base.fps} options={[[60, "60"], [90, "90"], [120, "120"]]} change={(fps) => put({ fps })} />
        <Label right={`${Math.round(bitrate / 1000)} Mbps`}>Băng thông tối đa</Label>
        <Choice value={bitrate} options={[8000, 15000, 30000, 40000, 50000, 80000, 120000].map((one): [number, string] => [one, String(one / 1000)])} change={(one) => put({ bitrate: one })} />
        <Label>Bitrate khi kết nối</Label>
        <Choice value={wish.adaptive?"adaptive":"fixed"} options={[["fixed","Giữ mức chọn"],["adaptive","Theo mạng"]]} change={v=>put({adaptive:v==="adaptive"})}/>
        {wish.adaptive&&<T size={11} color={DIM} lines={3}>Giảm giới hạn khi kết nối xa hoặc phản hồi chậm. Đánh giá lại mỗi lần mở stream.</T>}
        <Label>Codec</Label>
        <Choice value={wish.codec ?? "auto"} options={[["auto", "Tự động"], ["AV1", "AV1"], ["HEVC", "HEVC"], ["H.264", "H.264"]]} change={(codec) => put({ codec })} />
        <Label>Màn hình</Label>
        <Choice value={wish.wide ? "wide" : "full"} options={[["full", "Toàn màn 1080p"], ["wide", "Giữ ultrawide"]]} change={(one) => put({ wide: one === "wide" })} />
        <T size={11} color={DIM} lines={3}>Không bao giờ kéo giãn. Khi màn PC vẫn là ultrawide, hình có viền đen trên dưới. Game Hub trên PC đổi màn sang 1080p khi stream rồi trả lại.</T>
        <Label>Âm thanh</Label>
        <Choice value={wish.audio ?? "here"} options={[["here", "GPD"], ["pc", "GPD và PC"]]} change={(audio) => put({ audio })} />
        <Label>Thông số trên hình</Label>
        <Choice value={wish.overlay ? "on" : "off"} options={[["off", "Ẩn"], ["on", "Hiện"]]} change={(one) => put({ overlay: one === "on" })} />
      </div>
      <div style={{ display: "flex", gap: "8px" }}>
        <Button main open={() => { closeModal?.(); void setWish(pc.uuid, wish, app?.id); }}>Lưu</Button>
        {app && pc.games[String(app.id)] && <Button open={() => { closeModal?.(); void setWish(pc.uuid, {}, app.id); }}>Theo cài đặt chung</Button>}
        <Button open={() => closeModal?.()}>Hủy</Button>
      </div>
    </ModalRoot>
  );
}

function Guide({ rows }: { rows: string[] }) {
  return (
    <Box style={{ gap: "6px" }}>
      {rows.map((one, n) => (
        <Row key={one} gap={8} style={{ alignItems: "flex-start" }}>
          <T size={12} bold color={ACCENT}>{n + 1}</T>
          <T size={12} lines={3} style={{ flex: 1 }}>{one}</T>
        </Row>
      ))}
    </Box>
  );
}

export function RemotePage() {
  const [, again] = useState(0);
  useEffect(() => watchRemote(() => again((n) => n + 1)), []);
  const { state } = remote;
  const pc = state?.hosts.find((one) => one.uuid === shownPc) ?? state?.hosts.find((one) => one.paired) ?? state?.hosts[0];
  useEffect(() => {
    void loadRemote();
  }, []);
  useEffect(() => {
    if (!pc) return undefined;
    const look = () => void (!remote.job && !streams() && !document.hidden && check(pc.uuid));
    look();
    const timer = setInterval(look, 20_000);
    return () => clearInterval(timer);
  }, [pc?.uuid]);
  usePageActs(
    pc
      ? {
          x: [() => void check(pc.uuid), "Kiểm tra"],
          y: [() => showModal(<Setup pc={pc} />), "Hình"],
        }
      : {},
  );
  if (!state) return <Empty>Đang đọc Moonlight</Empty>;
  if (state.error && !state.client) {
    return <>
      <Empty>Chưa đọc được kết nối PC. Thử lại trước khi cài thêm Moonlight.</Empty>
      <Pill main icon={<LuRefreshCw />} open={() => void loadRemote()}>Kiểm tra lại</Pill>
    </>;
  }
  if (!state.client) {
    return (
      <>
        <Guide rows={["Chuyển sang Desktop Mode, mở Discover và cài Moonlight.", "Mở Moonlight một lần, ghép với PC đang chạy Sunshine.", "Quay lại đây, app tự thấy PC."]} />
        <Pill main icon={<LuRefreshCw />} open={() => void loadRemote()}>Kiểm tra lại</Pill>
      </>
    );
  }
  if (!pc) {
    return (
      <>
        <Guide rows={[state.client === "bundled" ? "Moonlight 6.2.0 có sẵn. Mở Sunshine trên PC." : "Đã thấy Moonlight trên máy. Mở Sunshine trên PC.", "Bấm nút dưới. Chọn PC trong Moonlight, nó hiện 4 số.", "Trên PC, mở trang Sunshine, mục PIN, nhập 4 số đó."]} />
        <Pill main icon={<LuMonitor />} open={() => void openMoonlight()}>Mở Moonlight để ghép PC</Pill>
        <Pill icon={<LuRefreshCw />} open={() => void loadRemote()}>Đã ghép, kiểm tra lại</Pill>
      </>
    );
  }
  const look = remote.looks[pc.uuid];
  const { job, end } = remote;
  const live = !!remote.streaming && streams();
  const busy = !!job;
  const [word, color] = stateOf(pc, look);
  const now = look?.online && look.busy ? pc.apps.find((one) => one.id === look.app) : undefined;
  const latest = pc.recent.map((id) => pc.apps.find((one) => one.id === id)).find(Boolean);
  const desktop = desktopOf(pc);
  const first = now ?? latest ?? desktop ?? pc.apps[0];
  const sleeping = look && !look.online && !look.tail;
  const main: [string, () => void] = now
    ? [`Tiếp tục ${now.name}`, () => void play(pc.uuid, now)]
    : !look || (sleeping && !pc.canWake) || !first
      ? ["Kiểm tra kết nối", () => void check(pc.uuid)]
      : [`${sleeping ? "Bật và chơi" : "Chơi"} ${first.name}`, () => void play(pc.uuid, first)];
  const ordered = [...pc.recent.map((id) => pc.apps.find((one) => one.id === id)!).filter(Boolean), ...pc.apps.filter((one) => !pc.recent.includes(one.id))];
  const { last } = state;
  const facts = [last.size, last.codec, last.shown !== undefined && `${Math.round(last.shown)} FPS`].filter(Boolean).join(" · ");
  const quality = [last.network !== undefined && `mạng ${Math.round(last.network)} ms`, last.decode !== undefined && `giải mã ${last.decode.toFixed(1)} ms`, last.lost !== undefined && `mất gói ${last.lost.toFixed(1)}%`].filter(Boolean).join(" · ");
  const options = (app: PcApp) =>
    showContextMenu(
      <Menu label={app.name}>
        <MenuItem onSelected={() => showModal(<Setup pc={pc} app={app} />)}>Cài đặt riêng</MenuItem>
        {now?.id === app.id && <MenuItem onSelected={() => askQuit(app.name, () => void quitGame(pc.uuid))}>Thoát game trên PC</MenuItem>}
      </Menu>,
    );
  return (
    <>
      {first && <Behind title={(now ?? first).name} high={92} dim />}
      <Box style={{ gap: "5px" }}>
        <Row>
          <Icon color={color}><LuMonitor /></Icon>
          <T size={14} bold={700} style={{ flex: 1 }}>{pc.name}</T>
          <Tag color={color}>{word}</Tag>
        </Row>
        <T size={11} color={DIM}>{roadOf(pc, look)}</T>
        {/* always as high: nothing below moves while it works */}
        <Row gap={6} style={{ height: "30px" }}>
          <T size={11.5} bold lines={2} color={job ? undefined : end ? (end.good ? FINE : WARN) : DIM} style={{ flex: 1, lineHeight: "15px" }}>
            {job ? STEP[job.step] : end ? end.text : now ? `Đang chạy trên PC: ${now.name}` : look?.online ? "Sẵn sàng, không có game nào đang chạy" : look ? (pc.canWake ? "Có thể bật từ xa khi cùng mạng nhà" : "Chưa bật từ xa được") : ""}
          </T>
        </Row>
      </Box>
      {job ? (
        <Pill main icon={<LuX />} open={() => { job.stop = true; again((n) => n + 1); }}>{job.stop ? "Đang hủy" : "Hủy"}</Pill>
      ) : live ? (
        <Pill main icon={<LuUnplug />} open={() => { cut(); if (hub.known[pc.uuid]) void giveBack(pc.uuid); }}>Trả về PC, giữ game</Pill>
      ) : (
        <Pill main first icon={<LuPlay />} open={main[1]}>{main[0]}</Pill>
      )}
      <PadRow gap={6}>
        {desktop && <Pill wide off={busy || live} icon={<LuMonitor />} open={() => void play(pc.uuid, desktop)}>Desktop</Pill>}
        {end?.again && !job ? (
          <Pill wide icon={<LuRefreshCw />} open={end.again}>Thử lại</Pill>
        ) : look?.online ? (
          <Pill wide off={busy || live} icon={<LuRefreshCw />} open={() => void refreshApps(pc.uuid)}>Làm mới</Pill>
        ) : (
          <Pill wide off={busy || !pc.canWake} icon={<LuPower />} open={() => void wakeOnly(pc.uuid)}>Bật PC</Pill>
        )}
      </PadRow>
      {now && !live && !job && <Item left={<Icon color={BAD}><LuX /></Icon>} title={`Thoát ${now.name} trên PC`} text="Có hỏi lại trước khi đóng" open={() => askQuit(now.name, () => void quitGame(pc.uuid))} />}
      <PcHub pc={pc} online={!!look?.online} />
      <Label right={pc.appsMs ? `Cập nhật ${ago(pc.appsMs)}` : undefined}>Mục trong Sunshine</Label>
      {!ordered.length && <Empty>Chưa có danh sách. Bấm Làm mới khi PC đang bật.</Empty>}
      {ordered.map((app) => (
        <Item
          key={app.id}
          keyed={`pc${app.id}`}
          left={<Thumb title={app.name} />}
          title={app.name}
          text={now?.id === app.id ? "Đang chạy, bấm để tiếp tục" : pc.games[String(app.id)] ? "Có cài đặt riêng" : undefined}
          color={now?.id === app.id ? FINE : undefined}
          right={<Icon size={14} color={DIM}><LuChevronRight /></Icon>}
          open={() => void play(pc.uuid, app)}
          more={[() => options(app), "Tùy chọn"]}
        />
      ))}
      <Label>Đường kết nối</Label>
      <Choice value={pc.wish.way ?? "auto"} options={[["auto", "Tự động"], ["lan", "Chỉ LAN"], ["tailscale", "Chỉ Tailscale"]]} change={(way) => void setWish(pc.uuid, { ...pc.wish, way }).then(() => check(pc.uuid))} />
      {state.tailscale !== true && <T size={11} color={WARN} lines={2}>{state.tailscale === null ? "Chưa cài Tailscale trên GPD. Ở nhà vẫn chơi được, ra ngoài thì cần." : "Tailscale đang tắt hoặc chưa đăng nhập."}</T>}
      <Label>Kiểu hình</Label>
      <Choice value={pc.wish.profile ?? "even"} options={PROFILE} change={(profile) => void setWish(pc.uuid, { ...pc.wish, profile, size: undefined, fps: undefined, bitrate: undefined })} />
      <Label>Khi qua Tailscale</Label>
      <Choice value={pc.wish.away || "same"} options={[["same", "Như trên"], ...PROFILE.slice(1) as ["even" | "fast" | "saving", string][]]} change={(one) => void setWish(pc.uuid, { ...pc.wish, away: one === "same" ? "" : one as Wish["away"] })} />
      <Item left={<Icon><LuSlidersHorizontal /></Icon>} title="Hình ảnh và âm thanh" text="FPS, băng thông, codec, ultrawide, loa" open={() => showModal(<Setup pc={pc} />)} />
      {!!(facts || quality || last.fault) && (
        <Box style={{ gap: "3px" }}>
          <Row>
            <T size={12} bold style={{ flex: 1 }}>Lần stream gần nhất</T>
            <T size={11} color={DIM}>{last.atMs ? ago(last.atMs) : ""}</T>
          </Row>
          {facts && <T size={11.5}>{facts}</T>}
          {quality && <T size={11} color={DIM}>{quality}</T>}
          {quality&&((last.lost??0)>1||(last.network??0)>50||(last.decode??0)>12)&&<T size={12} color={WARN} lines={3}>
            {(last.lost??0)>1?"Phiên trước mất gói. Thử cấu hình Ít data hoặc giảm bitrate.":(last.network??0)>50?"Độ trễ mạng cao. Thử mạng LAN hoặc chế độ Theo mạng.":"Giải mã chậm. Thử 1080p ở 60 FPS."}
          </T>}
          {last.fault && <T size={11} color={WARN} lines={2}>{last.fault}</T>}
        </Box>
      )}
      {(state.hosts.length > 1 || !pc.paired) && state.hosts.filter((one) => one.uuid !== pc.uuid).map((one) => <Item key={one.uuid} left={<Icon><LuMonitor /></Icon>} title={one.name} text="Chuyển sang PC này" open={() => { shownPc = one.uuid; again((n) => n + 1); }} />)}
      <Box style={{ gap: "3px" }}>
        <Row><Icon size={15}><LuGamepad2 /></Icon><T size={12} bold>Nút trong lúc stream</T></Row>
        <T size={11} color={DIM}>Giữ Start: tay cầm thành chuột, giữ lại để đổi về</T>
        <T size={11} color={DIM}>Select + LB + RB + X: hiện thông số</T>
        <T size={11} color={DIM}>Start + Select + LB + RB: ngắt stream, giữ game</T>
      </Box>
      {pc.woke.lan && <T size={11} color={DIM} lines={2}>{`Lần bật thành công gần nhất: ${ago(pc.woke.lan.atMs)}, mất ${pc.woke.lan.seconds} giây, qua LAN`}</T>}
      <Item left={<Icon><LuMonitor /></Icon>} title="Mở Moonlight" text={state.client === "bundled" ? "Bản tích hợp 6.2.0 · ghép PC khác" : "Dùng bản trên máy · ghép PC khác"} open={() => void openMoonlight()} />
      {hub.known[pc.uuid] && <Item left={<Icon><LuInfo /></Icon>} title="Hủy ghép với Game Hub trên PC" open={() => unpair(pc)} />}
    </>
  );
}
