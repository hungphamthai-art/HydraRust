import { ConfirmModal, DropdownItem, Focusable, SliderField, ToggleField, showModal } from "@decky/ui";
import { goBack } from "./session";
import { FileSelectionType, openFilePicker } from "@decky/api";
import { useEffect, useRef, useState } from "react";
import { LuArrowDown, LuArrowUp, LuEye, LuEyeOff } from "react-icons/lu";

import { callable } from "./calls";
import { change, loadSaves, loadTrophies, state } from "./data";
import { HoursCheck } from "./hours";
import { ACCENT, Bar2, Button, Head, IconButton, List, Press, SUB, Tabs, Text, grow, line } from "./kit";
import { PARTS, partsOf } from "./home";
import { SignIn } from "./pages";
import { opens } from "./parts";
import { toast } from "./popup";
import { explain, say, setAuto } from "./shared";
import { SOUNDS, play as playSound } from "./sounds";
import type { Sound } from "./sounds";
import { steamTrophies } from "./steamtrophies";
import { COLORS as LOOKS, LAYOUTS, Swatch, lookOf } from "./theme";
import type { Settings } from "./play";
import type { Updating } from "./update";

type Look = ReturnType<typeof lookOf>;

/** Seen at once, saved when the slider rests. */
function LookSettings() {
  const [look, setLook] = useState(lookOf(state.settings.look));
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const tune = (part: Partial<Look>) => {
    const next = { ...look, ...part };
    setLook(next);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => change({ ...state.settings, look: next }), 350);
  };
  const dressed = look.hue !== undefined || look.round !== undefined || look.dense || look.text !== 100;
  return (
    <>
      <Head>Chủ đề</Head>
      {look.color === "hub" && state.settings.lookBefore && (
        <Button
          open={() => {
            const before = lookOf(state.settings.lookBefore);
            setLook(before);
            void change({ ...state.settings, look: before });
          }}
        >
          Dùng lại chủ đề trước đây
        </Button>
      )}
      <Focusable flow-children="grid" style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "7px" }}>
        {LOOKS.map(([color, name]) => (
          <Press key={color} open={() => tune({ color, hue: undefined })} style={{ textAlign: "center", padding: "6px 5px", ...(color === look.color ? { borderColor: ACCENT, background: "var(--gh-soft)" } : {}) }}>
            <Swatch color={color} />
            <Text size={11} bold>
              {name}
            </Text>
          </Press>
        ))}
      </Focusable>
      <ToggleField
        label="Tự chọn màu nhấn"
        checked={look.hue !== undefined}
        onChange={(on) => tune({ hue: on ? 210 : undefined })}
      />
      {look.hue !== undefined && (
        <>
          <div style={{ height: "10px", borderRadius: "5px", background: "linear-gradient(90deg,hsl(0 85% 60%),hsl(60 85% 60%),hsl(120 85% 50%),hsl(180 85% 55%),hsl(240 85% 68%),hsl(300 85% 62%),hsl(360 85% 60%))" }} />
          <SliderField label="Màu" value={look.hue} min={0} max={355} step={5} onChange={(hue) => tune({ hue })} />
        </>
      )}
      <Head>Kích thước</Head>
      <SliderField label="Cỡ chữ" value={look.text} min={90} max={120} step={5} showValue valueSuffix="%" onChange={(text) => tune({ text })} />
      <SliderField label="Bo góc" value={look.round ?? 12} min={0} max={20} step={2} showValue onChange={(round) => tune({ round })} />
      <ToggleField label="Sát nhau hơn" description="Thấy được nhiều hơn trong một màn hình" checked={look.dense} onChange={(dense) => tune({ dense })} />
      <ToggleField label="Dùng phông chữ của Steam" description="Theo phông trong CSS Loader, nếu có" checked={look.font === "steam"} onChange={(on) => tune({ font: on ? "steam" : undefined })} />
      <Head>Nền</Head>
      <ToggleField label="Ảnh nền theo game" checked={look.picture} disabled={look.plain} onChange={(picture) => tune({ picture })} />
      {look.picture && (
        <>
          <SliderField label="Độ tối" value={look.dark} min={0} max={90} step={5} showValue valueSuffix="%" onChange={(dark) => tune({ dark })} />
          <SliderField label="Độ mờ" value={look.blur} min={0} max={30} step={2} showValue onChange={(blur) => tune({ blur })} />
          <SliderField label="Độ trong của thẻ" value={look.clear} min={0} max={80} step={5} showValue valueSuffix="%" onChange={(clear) => tune({ clear })} />
        </>
      )}
      <ToggleField label="Hiệu ứng chuyển động" checked={look.motion} disabled={look.plain} onChange={(motion) => tune({ motion })} />
      <ToggleField label="Tiết kiệm pin" description="Bỏ ảnh nền, làm mờ và chuyển động" checked={look.plain} onChange={(plain) => tune({ plain })} />
      <Bar2>
        <Button
          open={async () => {
            const file = await openFilePicker(FileSelectionType.FILE, "/home", true, true, undefined, ["png", "jpg", "jpeg", "webp"]).catch(() => null);
            if (file) tune({ wall: file.realpath || file.path });
          }}
        >
          Ảnh của bạn
        </Button>
        {look.wall ? (
          <Button open={() => tune({ wall: undefined })}>Bỏ ảnh</Button>
        ) : (
          <Button disabled={!dressed} open={() => tune({ hue: undefined, round: undefined, dense: false, text: 100 })}>
            Về mặc định
          </Button>
        )}
      </Bar2>
    </>
  );
}

/** What the first page shows, in which order. */
function HomeSettings() {
  const { settings } = state;
  const order = partsOf(settings);
  const off = settings.homeOff ?? [];
  const look = lookOf(settings.look);
  const move = (at: number, by: 1 | -1) => {
    const next = [...order];
    [next[at], next[at + by]] = [next[at + by], next[at]];
    change({ ...state.settings, home: next });
  };
  return (
    <>
      <Head>Kiểu trang</Head>
      <Tabs secondary value={look.layout} options={LAYOUTS} change={(layout) => change({ ...state.settings, look: { ...settings.look, layout } })} />
      <DropdownItem
        label="Hàng game ở trang chính"
        rgOptions={(
          [
            ["recent", "Chơi gần đây"],
            ["installed", "Trên máy này"],
            ["pinned", "Yêu thích"],
            ["new", "Chưa chơi"],
            ["almost", "Gần đủ thành tựu"],
          ] as const
        ).map(([data, label]) => ({ data, label }))}
        selectedOption={settings.shelf ?? "recent"}
        onChange={({ data }: { data: Settings["shelf"] }) => change({ ...state.settings, shelf: data })}
      />
      <DropdownItem
        label="Kiểu xem thư viện"
        rgOptions={(
          [
            ["", "Như trang chính"],
            ["tiles", "Ô vuông"],
            ["poster", "Áp phích"],
            ["list", "Danh sách"],
          ] as const
        ).map(([data, label]) => ({ data, label }))}
        selectedOption={settings.libraryLayout ?? ""}
        onChange={({ data }: { data: string }) => change({ ...state.settings, libraryLayout: (data || undefined) as Settings["libraryLayout"] })}
      />
      <Head>Các phần dưới hàng game</Head>
      <List>
        {order.map((name, at) => {
          const hidden = off.includes(name);
          return (
            <Focusable key={name} flow-children="horizontal" style={{ ...line, gap: "6px", padding: "6px 8px 6px 12px", borderBottom: at < order.length - 1 ? "1px solid var(--gh-line)" : 0 }}>
              <div style={{ ...grow, opacity: hidden ? 0.5 : 1 }}>
                <Text>{PARTS.find(([own]) => own === name)?.[1]}</Text>
              </div>
              {at > 0 && (
                <IconButton name="Đưa lên" open={() => move(at, -1)}>
                  <LuArrowUp />
                </IconButton>
              )}
              {at < order.length - 1 && (
                <IconButton name="Đưa xuống" open={() => move(at, 1)}>
                  <LuArrowDown />
                </IconButton>
              )}
              <IconButton
                name={hidden ? "Hiện" : "Ẩn"}
                open={() => change({ ...state.settings, homeOff: hidden ? off.filter((one) => one !== name) : [...off, name] })}
              >
                {hidden ? <LuEyeOff color={SUB} /> : <LuEye />}
              </IconButton>
            </Focusable>
          );
        })}
      </List>
    </>
  );
}

interface Account {
  id: number;
  name: string;
  current: boolean;
  mine: boolean;
}
const steamAccounts = callable<[mine?: number[]], { accounts?: Account[]; error?: string }>("steam_accounts");

/** Steam keeps the achievements of everyone who was signed in on the device. */
function SteamAccounts() {
  const [list, setList] = useState<Account[]>([]);
  const [working, setWorking] = useState(false);
  useEffect(() => {
    steamAccounts()
      .then((answer) => setList(answer.accounts ?? []))
      .catch(() => undefined);
  }, []);
  if (!list.length) return null;
  const pick = async (id: number, on: boolean) => {
    const before = list;
    const next = list.map((one) => (one.id === id ? { ...one, mine: on } : one));
    setList(next);
    setWorking(true);
    const answer = await steamAccounts(next.filter((one) => one.mine).map((one) => one.id)).catch((error) => ({
      error: String(error),
      accounts: undefined,
    }));
    if (answer.error) {
      setList(before);
      say("Game Hub", explain(answer.error));
    } else {
      if (answer.accounts) setList(answer.accounts);
      await steamTrophies(undefined, true);
      await loadTrophies();
    }
    setWorking(false);
  };
  return (
    <>
      <Head>Tài khoản Steam của bạn</Head>
      <Text size={11} color={SUB} wrap>
        Thành tựu của tài khoản đang bật được tính hết. Tài khoản tắt (mượn, dùng chung) chỉ tính cái đạt đúng lúc bạn chơi.
      </Text>
      {list.map((one) => (
        <ToggleField
          key={one.id}
          label={one.name || String(one.id)}
          description={one.current ? "Đang đăng nhập" : undefined}
          disabled={working}
          checked={one.mine}
          onChange={(on) => pick(one.id, on)}
        />
      ))}
    </>
  );
}

const keepSettings = callable<[], { file?: string; error?: string }>("export_settings");
const readSettings = callable<[path: string], { settings?: Settings; error?: string }>("import_settings");

/** The look, favourites, notes and the like, as a file of the user's own. */
function Copies() {
  const [working, setWorking] = useState(false);
  const keep = async () => {
    setWorking(true);
    const answer = await keepSettings().catch((error) => ({ error: String(error), file: undefined }));
    setWorking(false);
    say("Cài đặt", answer.error ? explain(answer.error) : `Đã lưu vào Downloads: ${answer.file?.split("/").pop()}`);
  };
  const bring = async () => {
    const file = await openFilePicker(FileSelectionType.FILE, "/home", true, true, undefined, ["json"]).catch(() => null);
    if (!file) return;
    const answer = await readSettings(file.realpath || file.path).catch((error) => ({ error: String(error), settings: undefined }));
    const { settings } = answer;
    if (!settings) return say("Cài đặt", "File này không phải bản cài đặt của Game Hub");
    showModal(
      <ConfirmModal
        strTitle="Dùng cài đặt trong file này?"
        strDescription="Giao diện, yêu thích, ghi chú và lựa chọn hiện tại sẽ được thay. Save và thành tựu không đổi."
        strOKButtonText="Dùng"
        strCancelButtonText="Hủy"
        onOK={() => change({ ...state.settings, ...settings })}
      />,
    );
  };
  return (
    <Bar2>
      <Button disabled={working} open={keep}>
        Lưu cài đặt
      </Button>
      <Button disabled={working} open={bring}>
        Lấy từ file
      </Button>
    </Bar2>
  );
}

interface Fixed {
  unlinked: { game: string; paths: string[] }[];
  review: { game: string; paths: string[]; why: string }[];
  undone: boolean;
  atMs: number;
}
const repaired = callable<[], { repair?: Fixed | null; error?: string }>("repaired");
const undoRepair = callable<[], { back?: number; error?: string }>("undo_repair");
/** What 1.4.1 unlinked by itself, and the way back. */
function Repaired() {
  const [found, setFound] = useState<Fixed | null>();
  const load = () => repaired().then((answer) => setFound(answer.repair), () => undefined);
  useEffect(() => void load(), []);
  if (!found || (!found.unlinked.length && !found.review.length)) return null;
  return (
    <>
      <Head>Dọn vị trí save nhận sai</Head>
      <Text size={12} color={SUB} wrap>
        {found.unlinked.length ? `Đã bỏ liên kết ${found.unlinked.reduce((sum, one) => sum + one.paths.length, 0)} thư mục chỉ có file của Proton hoặc Steam. Không xóa file nào.` : ""}
        {found.review.length ? ` ${found.review.length} vị trí khác cần bạn xem trong Cloud Save.` : ""}
      </Text>
      {!!found.unlinked.length && (
        <Bar2>
          <Button
            disabled={found.undone}
            open={async () => {
              const answer = await undoRepair().catch((error) => ({ error: String(error), back: 0 }));
              say("Cloud Save", answer.error ? explain(answer.error) : `Đã khôi phục ${answer.back} liên kết.`);
              await loadSaves();
              await load();
            }}
          >
            {found.undone ? "Đã hoàn tác" : "Hoàn tác"}
          </Button>
        </Bar2>
      )}
    </>
  );
}

const keepCount = callable<[count: number], { keep?: number; error?: string }>("keep_versions");

/** How many versions of each save stay on Drive. */
function Kept() {
  const [count, setCount] = useState<number>();
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => {
    keepCount(0)
      .then((answer) => setCount(answer.keep))
      .catch(() => undefined);
  }, []);
  if (count === undefined) return null;
  return (
    <SliderField
      label="Số bản save giữ lại"
      description="Mỗi game, trên Drive. Bản bạn ghim không tính vào đây."
      value={count}
      min={2}
      max={20}
      step={1}
      showValue
      onChange={(next) => {
        setCount(next);
        clearTimeout(timer.current);
        timer.current = setTimeout(() => keepCount(next).catch(() => undefined), 500);
      }}
    />
  );
}

type Tab = "look" | "home" | "sync" | "tell" | "more";
const TABS: [Tab, string][] = [
  ["sync", "Save"],
  ["home", "Trang chính"],
  ["look", "Giao diện"],
  ["tell", "Thông báo"],
  ["more", "Khác"],
];
let shown: Tab = "sync";

export function SettingsPage({ updates }: { updates: Updating }) {
  const { about, settings } = state;
  const { update } = updates;
  const [tab, setTab] = useState<Tab>(() => {
    if (opens.settings) shown = opens.settings as Tab;
    opens.settings = undefined;
    return shown;
  });
  const [auto, setAutoShown] = useState(about?.auto ?? true);
  const toggle = (
    name: "play" | "saves" | "steam" | "show" | "compact" | "today" | "last" | "save" | "left" | "tellSave" | "tellTrophy" | "tellOpen" | "onlyRare" | "quiet" | "steams" | "live" | "classic" | "graphics" | "spoilers",
    label: string,
    description?: string,
    first = true,
  ) => (
    <ToggleField
      label={label}
      description={description}
      checked={settings[name] ?? first}
      onChange={(on) => change({ ...state.settings, [name]: on })}
    />
  );
  const words = !update
    ? "Đang kiểm tra"
    : update.error
      ? "Không kiểm tra được, xem lại mạng"
      : update.newer
        ? `Có bản ${update.version}`
        : "Đang dùng bản mới nhất";
  return (
    <>
      <Tabs value={tab} options={state.settings.classic ? TABS : TABS.filter(([name]) => name !== "home").map(([name, label]): [Tab, string] => [name, name === "tell" ? "Thông báo" : label])} change={(next) => setTab((shown = next))} />
      {tab === "look" && (
        <>
          <Head>Bố cục</Head>
          {toggle("classic", "Dùng bố cục cũ", "Ẩn thanh điều hướng dưới và dùng bố cục cổ điển", false)}
          <LookSettings />
        </>
      )}
      {tab === "home" && <HomeSettings />}
      {tab === "sync" && (
        <>
          {about?.connected ? (
            <>
              <ToggleField
                label="Tự động đồng bộ save"
                description="Khi đóng game và mỗi 10 phút"
                checked={auto}
                onChange={async (on) => {
                  setAutoShown(on);
                  try {
                    const result=await setAuto(on);
                    if(result?.error){setAutoShown(!on);say("Đồng bộ",result.error);}
                  }catch{setAutoShown(!on);say("Đồng bộ","Không đổi được cài đặt.");}
                  await loadSaves();
                }}
              />
              <Kept />
            </>
          ) : (
            <SignIn />
          )}
          {toggle("saves", "Ghi hoạt động save", "Lần tải lên, lần lấy về, trong Lịch sử")}
        </>
      )}
      {tab === "tell" && (
        <>
          {toggle("tellOpen", "Khi mở game", "Hiện thêm thông báo về save khi mở game",false)}
          {toggle("tellSave", "Khi save lên Drive")}
          {toggle("tellTrophy", "Khi mở khóa thành tựu")}
          {(settings.tellTrophy ?? true) && toggle("onlyRare", "Chỉ thành tựu hiếm", undefined, false)}
          {toggle("quiet", "Im lặng khi đang chơi", "Chỉ báo khi có việc cần bạn xem", false)}
          <SliderField
            label="Popup hiện trong"
            value={settings.popupSeconds ?? 4}
            min={2}
            max={10}
            step={1}
            showValue
            valueSuffix=" giây"
            onChange={(popupSeconds: number) => change({ ...state.settings, popupSeconds })}
          />
          <DropdownItem
            label="Âm thanh thành tựu"
            rgOptions={SOUNDS.map(([data, label]) => ({ data, label }))}
            selectedOption={settings.sound ?? "chime"}
            onChange={({ data }: { data: Sound }) => {
              change({ ...state.settings, sound: data });
              playSound(data);
            }}
          />
          {settings.sound !== "off" && (
            <SliderField
              label="Âm lượng"
              value={settings.volume ?? 60}
              min={10}
              max={100}
              step={10}
              showValue
              onChange={(volume: number) => change({ ...state.settings, volume })}
            />
          )}
          <Bar2>
            <Button open={() => toast({ kind: "trophy", title: "Thử popup", text: "Cúp bạc, 22% người chơi", more: "Game Hub", cup: "silver" })}>Thử popup</Button>
            <Button open={() => toast({ kind: "trophy", title: "Thử popup hiếm", text: "Cúp vàng, 3,9% người chơi", more: "Game Hub", rare: true, cup: "gold" })}>
              Popup hiếm
            </Button>
          </Bar2>
        </>
      )}
      {tab === "more" && (
        <>
          <Head right={update?.current}>Phiên bản</Head>
          <Text size={12} color={SUB}>
            {updates.part !== undefined ? `Đang tải, ${Math.round(updates.part * 100)}%` : words}
          </Text>
          <Bar2>
            <Button main={update?.newer} disabled={!update || updates.part !== undefined} open={updates.press}>
              {update?.newer ? `Cập nhật lên ${update.version}` : "Kiểm tra cập nhật"}
            </Button>
            <Button open={() => void goBack()}>Quay lại bản trước</Button>
          </Bar2>
          <Head>Sao lưu cài đặt</Head>
          <Copies />
          <Head>Giờ chơi</Head>
          {toggle("play", "Ghi giờ chơi", "Game ngoài Steam, trên máy này")}
          {toggle("steam", "Tổng giờ ở chỗ giờ chơi của Steam", "Cộng mọi máy, chỉ cho game thêm bằng tay")}
          {toggle("steams", "Hiện cả game của Steam", "Trong Thư viện, với giờ chơi Steam đã ghi")}
          <Bar2>
            <Button open={() => showModal(<HoursCheck />)}>Kiểm tra giờ chơi</Button>
          </Bar2>
          <Head>Thẻ trên trang game của Steam</Head>
          {toggle("show", "Hiện thẻ giờ chơi")}
          {(settings.show ?? true) && (
            <>
              {toggle("compact", "Kiểu gọn", "Chỉ một dòng tổng giờ", false)}
              {!settings.compact && toggle("today", "Thành tựu")}
              {!settings.compact && toggle("last", "OptiScaler và runtime")}
              {!settings.compact && toggle("save", "Trạng thái save")}
              {toggle("left", "Đặt bên trái", "Bình thường nằm ở góc phải", false)}
            </>
          )}
          <Head>Thử nghiệm</Head>
          {toggle("graphics", "Đồ họa & Frame Gen", "Cài XeMFG hoặc MAKO cho từng game, có hoàn tác. Còn thử nghiệm")}
          <Repaired />
          <Head>Thành tựu</Head>
          {toggle("spoilers", "Hiện thành tựu ẩn", "Có thể lộ nội dung game", false)}
          {toggle("live", "Nhận thành tựu lúc đang chơi", "Thêm bộ theo dõi vào tùy chọn khởi chạy của lối tắt RDR2, GTA và Max Payne 3", false)}
          <SteamAccounts />
        </>
      )}
    </>
  );
}
