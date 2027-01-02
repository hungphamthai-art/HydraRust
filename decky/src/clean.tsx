import { ConfirmModal, Focusable, ModalRoot, showModal, staticClasses } from "@decky/ui";
import { GoButton as DialogButton } from "./busy";
import { useEffect, useRef, useState } from "react";
import { LuBrush, LuCheckSquare, LuLock, LuSearch, LuSquare, LuTrash2, LuX } from "react-icons/lu";

import { callable } from "./calls";
import { get, nameOf, parentOf, why } from "./browse";
import type { Root } from "./browse";
import { ACCENT, AMBER, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, SUB, Tabs, Text } from "./kit";
import { state } from "./data";
import { ago, deleteJunk, explain, listJunk, say, size } from "./shared";
import type { Junk } from "./shared";

/** What the device doesn't need any more, everywhere on it. The user ticks;
 * nothing goes by itself, and nothing with a save in it can be ticked. */

type Kind = "leftover" | "download" | "prefix" | "cache" | "temp" | "trash";
interface Item {
  path: string;
  kind: Kind;
  safe: boolean;
  kept: boolean;
  bin: boolean;
  title: string;
  why: string;
  about: string;
  size: number;
  modifiedMs: number;
  junk?: Junk;
}
interface Sweep {
  step: "idle" | "looking" | "cleaning" | "done";
  at: string;
  folders: number;
  items: Item[];
  part: number;
  freed: number;
  binned: number;
  gone: number;
  failed: [string, string][];
  error: string | null;
  stopped: boolean;
}

const KINDS: Record<Kind, string> = {
  leftover: "Game và app sót lại",
  download: "File tải và bộ cài",
  prefix: "Compatdata, shader cache",
  cache: "Cache",
  temp: "Log, file tạm, thư mục rỗng",
  trash: "Thùng rác",
};
const ALL = Object.keys(KINDS) as Kind[];

const titleOf = (item: Item) =>
  item.kind !== "trash" ? item.title : item.title === ".gamehub-trash" ? "Đã xóa trong Game Hub" : `Thùng rác của máy${item.path.startsWith("/run/media") ? `, ${item.path.split("/").slice(-2)[0]}` : ""}`;

function reason(item: Item): string {
  switch (item.why) {
    case "unused":
      return "Không shortcut, thư viện hay launcher nào mở game từ đây";
    case "twin":
      return `Trùng với bản ở ${item.about}`;
    case "no-manifest":
      return "Còn trong thư mục Steam nhưng Steam không còn cài game này";
    case "unpacked":
      return `Đã giải nén ra ${nameOf(item.about)}`;
    case "installed":
      return `Có vẻ là bộ cài của ${item.about}, game đã cài rồi`;
    case "old":
      return "Tải về hơn 30 ngày trước";
    case "part":
      return "Tải dở, bỏ hơn 3 ngày";
    case "cache":
      return "App tự tạo lại khi cần";
    case "flatpak-gone":
      return "Dữ liệu của app đã gỡ";
    case "flatpak-unused":
      return `Không app nào còn dùng: ${item.about}`;
    case "logs":
      return "Log cũ hơn 14 ngày";
    case "dumps":
      return "Báo lỗi cũ hơn 14 ngày";
    case "temp":
      return "File tạm của game, cũ hơn 14 ngày";
    case "empty":
      return "Thư mục rỗng";
    case "trash":
      return "Xóa hẳn, không khôi phục được";
    default:
      return item.about;
  }
}

/** The numbers of the shortcuts Steam has right now: its file may be older.
 * Not every Steam has this list; the program reads the file too. */
function shortcutsInUse(): string[] {
  try {
    const apps: any[] = (window as any).appStore?.allApps ?? [];
    return apps.filter((app) => app.app_type === 1073741824).map((app) => String(app.appid));
  } catch {
    return [];
  }
}

const JUNK = { prefix: "Compatdata", shaders: "Shader cache", kept: "File giữ lại từ lần dọn trước" };
const ofJunk = (junk: Junk): Item => ({
  path: junk.path,
  kind: "prefix",
  // made again by itself, or empty of anything else
  safe: junk.kind === "shaders" || (junk.kind === "prefix" && !junk.programs.length && !junk.recent),
  kept: false,
  bin: false,
  title: junk.title || "Không rõ game",
  why: "junk",
  about:
    (junk.programs.length ? `CÓ GAME CÀI BÊN TRONG: ${junk.programs.join(", ")}. ` : "") +
    `${JUNK[junk.kind]} số ${junk.id}` +
    (junk.kind === "prefix" ? ", save bên trong được đưa lên Drive trước" : "") +
    (junk.recent ? ". Vừa dùng hôm nay" : ""),
  size: junk.size,
  modifiedMs: junk.modifiedMs,
  junk,
});

/** Kept when the menu closes: a deep look takes minutes. */
let junks: Item[] = [];
let ticked: Set<string> | undefined;
let result: { freed: number; binned: number; gone: number; failed: [string, string][] } | undefined;

function Details({ item, tick, closeModal }: { item: Item; tick: () => void; closeModal?: () => void }) {
  const [inside, setInside] = useState<{ name: string; dir: boolean; size: number }[]>();
  useEffect(() => {
    get<{ entries: { name: string; dir: boolean; size: number }[] }>("list", { path: item.path }).then(
      (answer) => setInside(answer.entries.slice(0, 12)),
      () => undefined,
    );
  }, []);
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{titleOf(item)}</div>
      <div style={{ fontSize: "13px", margin: "6px 0", overflowWrap: "anywhere" }}>{reason(item)}.</div>
      <div style={{ fontSize: "12px", opacity: 0.75, overflowWrap: "anywhere" }}>
        {item.path}, {size(item.size)}
        {item.modifiedMs ? `, sửa lần cuối ${ago(item.modifiedMs)}` : ""}
      </div>
      <div style={{ fontSize: "12px", margin: "8px 0", color: item.kept ? AMBER : undefined }}>
        {item.kept
          ? "Có save bên trong nên app không cho xóa ở đây."
          : item.bin
            ? "Sẽ vào thùng rác của Game Hub, lấy lại được."
            : "Xóa thẳng, không qua thùng rác."}
      </div>
      {!!inside?.length && (
        <div style={{ fontSize: "12px", opacity: 0.75, overflowWrap: "anywhere" }}>
          Bên trong: {inside.map((one) => one.name).join(", ")}
        </div>
      )}
      <Focusable style={{ display: "flex", gap: "8px", marginTop: "12px" }}>
        {!item.kept && (
          <DialogButton
            onClick={() => {
              closeModal?.();
              tick();
            }}
          >
            Chọn hoặc bỏ chọn
          </DialogButton>
        )}
        <DialogButton onClick={closeModal}>Đóng</DialogButton>
      </Focusable>
    </ModalRoot>
  );
}

/** Empty, a part, or all of a group is ticked. */
function Ring({ part }: { part: number }) {
  return (
    <span style={{ width: "22px", height: "22px", flex: "none", borderRadius: "50%", boxSizing: "border-box", border: `2px solid ${part ? ACCENT : "#ffffff52"}`, display: "flex", alignItems: "center", justifyContent: "center" }}>
      {part > 0 && <span style={{ width: part === 1 ? "12px" : "10px", height: part === 1 ? "12px" : "3px", borderRadius: "6px", background: ACCENT }} />}
    </span>
  );
}

/** One drive: what is on it, what could go, what is free. */
function Space({ root, freeable }: { root: Root; freeable: number }) {
  const free = root.free ?? 0;
  const whole = root.total ?? 0;
  if (!whole) {
    return (
      <Card>
        <Text bold>{root.path.startsWith("/run/media") ? nameOf(root.path) : "Bộ nhớ trong"}</Text>
        <Text size={12} color={SUB}>
          Còn trống {size(free)}
        </Text>
      </Card>
    );
  }
  const used = whole - free;
  const can = Math.min(freeable, used);
  const parts: [string, number, string][] = [
    ["Đang dùng", used - can, ACCENT],
    ["Có thể dọn", can, AMBER],
    ["Trống", free, "#ffffff2e"],
  ];
  return (
    <Card>
      <Text size={12} color={SUB}>
        {root.path.startsWith("/run/media") ? nameOf(root.path) : "Bộ nhớ trong"}
      </Text>
      <div style={{ fontSize: "24px", lineHeight: "32px", fontWeight: 700, whiteSpace: "nowrap" }}>
        {size(used)} <span style={{ fontSize: "15px", color: SUB }}>/ {size(whole)}</span>
      </div>
      <div style={{ display: "flex", gap: "3px", height: "10px", margin: "6px 0 8px", borderRadius: "5px", overflow: "hidden" }}>
        {parts.filter(([, bytes]) => bytes > 0).map(([name, bytes, color]) => (
          <span key={name} style={{ width: `${(bytes / whole) * 100}%`, minWidth: "4px", background: color }} />
        ))}
      </div>
      <div style={{ display: "flex", flexWrap: "wrap", gap: "3px 12px", fontSize: "12px", color: SUB }}>
        {parts.filter(([, bytes]) => bytes > 0).map(([name, bytes, color]) => (
          <span key={name} style={{ display: "flex", alignItems: "center", gap: "5px" }}>
            <span style={{ width: "8px", height: "8px", borderRadius: "2px", background: color }} />
            {name} {size(bytes)}
          </span>
        ))}
      </div>
    </Card>
  );
}

interface Drive {
  path: string;
  home: boolean;
  total: number;
  used: number;
  free: number;
  game: number;
  prefix: number;
  cache: number;
  other: number;
}
const measure = callable<[games: string[]], { drives?: Drive[] }>("disk_parts");
let measured: Drive[] | undefined;
const PARTS: [keyof Drive, string, string][] = [
  ["game", "Game", "var(--gh-accent)"],
  ["prefix", "Prefix", "#5aa9e6"],
  ["cache", "Cache", "#e3c078"],
  ["other", "Khác", "#5f7390"],
  ["free", "Trống", "#0e151f"],
];
/** What fills the drives, as it was measured. */
function Drives() {
  const [list, setList] = useState(measured);
  useEffect(() => {
    let gone = false;
    get<{ games: { path: string }[] }>("places")
      .then((answer) => measure(answer.games.map((one) => one.path)))
      .then((answer) => {
        measured = answer.drives;
        if (!gone) setList(measured);
      })
      .catch(() => undefined);
    return () => void (gone = true);
  }, []);
  if (!list) return <Card><Text size={13} color={SUB}>Đang đo dung lượng từng nhóm</Text></Card>;
  return (
    <>
      {list.map((drive) => (
        <Card key={drive.path}>
          <Text size={12} color={SUB}>
            {drive.home ? "Bộ nhớ trong" : nameOf(drive.path)}
          </Text>
          <div style={{ fontSize: "20px", lineHeight: "28px", fontWeight: 700 }}>
            {size(drive.used)} <span style={{ fontSize: "14px", color: SUB, fontWeight: 400 }}>/ {size(drive.total)}</span>
          </div>
          <div style={{ display: "flex", gap: "2px", height: "10px", margin: "6px 0 8px", borderRadius: "5px", overflow: "hidden" }}>
            {PARTS.filter(([key]) => Number(drive[key]) > 0).map(([key, name, color]) => (
              <span key={name} style={{ width: `${(Number(drive[key]) / drive.total) * 100}%`, minWidth: "3px", background: color }} />
            ))}
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "3px 10px", fontSize: "12px", color: SUB }}>
            {PARTS.filter(([key]) => Number(drive[key]) > 0).map(([key, name, color]) => (
              <span key={name} style={{ display: "flex", alignItems: "center", gap: "6px", whiteSpace: "nowrap" }}>
                <span style={{ width: "8px", height: "8px", flex: "none", borderRadius: "2px", background: color, boxShadow: key === "free" ? "inset 0 0 0 1px #ffffff40" : undefined }} />
                {name} {size(Number(drive[key]))}
              </span>
            ))}
          </div>
        </Card>
      ))}
    </>
  );
}

export function Clean() {
  const [now, setNow] = useState<Sweep>();
  const [roots, setRoots] = useState<Root[]>([]);
  const [problem, setProblem] = useState("");
  const [, again] = useState(0);
  const [show, setShow] = useState<"all" | "safe" | "old" | "picked">("all");
  const [prefixes, setPrefixes] = useState(false);
  const gone = useRef(false);
  const redraw = () => gone.current || again((count) => count + 1);
  const busy = prefixes || now?.step === "looking" || now?.step === "cleaning";

  const look = () =>
    get<Sweep>("sweep-state").then(
      (next) => gone.current || setNow(next),
      (error) => gone.current || setProblem(why(error)),
    );
  useEffect(() => {
    gone.current = false;
    look();
    get<{ roots: Root[] }>("places").then((answer) => gone.current || setRoots(answer.roots), () => undefined);
    return () => {
      gone.current = true;
    };
  }, []);
  useEffect(() => {
    if (!busy) return undefined;
    const timer = setInterval(look, 700);
    return () => clearInterval(timer);
  }, [busy]);

  // Never select a path twice or discard a protection from another scanner.
  const byPath=new Map<string,Item>();
  for(const item of [...(now?.items??[]),...junks]){
    const old=byPath.get(item.path);
    byPath.set(item.path,old?{...item,safe:item.safe&&old.safe,kept:item.kept||old.kept}:item);
  }
  const items=Array.from(byPath.values());
  // Review first, even when the scanner considers an item safe.
  if (now?.step === "done" && !busy && !ticked && items.length) {
    ticked = new Set();
  }
  const picked = items.filter((one) => ticked?.has(one.path) && !one.kept);
  const total = (list: Item[]) => list.reduce((sum, one) => sum + one.size, 0);

  const start = async (deep: boolean) => {
    setProblem("");
    [junks, ticked, result] = [[], undefined, undefined];
    try {
      await get("sweep", { deep });
    } catch (error) {
      setProblem(why(error));
      return;
    }
    await look();
    setPrefixes(true);
    const answer = await listJunk(shortcutsInUse()).catch((error) => ({ error: String(error), junk: undefined }));
    if (answer.error && !gone.current) setProblem(explain(answer.error));
    junks = (answer.junk ?? []).map(ofJunk);
    ticked = undefined;
    if (!gone.current) setPrefixes(false);
  };

  const clean = async () => {
    if(state.playing){setProblem("Đóng game trước khi dọn dữ liệu.");return;}
    if(picked.some(one=>picked.some(other=>one!==other&&one.path.startsWith(other.path+"/")))){
      setProblem("Bạn đã chọn cả thư mục cha và con. Chỉ chọn một cấp trước khi dọn.");
      return;
    }
    const mine = picked.filter((one) => !one.junk).map((one) => one.path);
    const old = picked.filter((one) => one.junk).map((one) => one.path);
    const sum = { freed: 0, binned: 0, gone: 0, failed: [] as [string, string][] };
    ticked = new Set();
    result = undefined;
    if (old.length) {
      // their saves go to the cloud first
      setPrefixes(true);
      const answer = await deleteJunk(old, shortcutsInUse()).catch((error) => ({
        error: String(error),
        freed: 0,
        deleted: [] as string[],
        failed: [] as [string, string][],
      }));
      sum.freed += answer.freed ?? 0;
      sum.gone += answer.deleted?.length ?? 0;
      sum.failed.push(...(answer.failed ?? []), ...(answer.error ? [["Compatdata", answer.error] as [string, string]] : []));
      const names = new Set(answer.deleted ?? []);
      junks = junks.filter((one) => !old.includes(one.path) || !names.has(one.junk!.id));
    }
    if (mine.length) {
      try {
        const before = await get<Sweep>("sweep-state");
        await get("sweep-clean", { paths: mine });
        let next = await get<Sweep>("sweep-state");
        while (next.step === "cleaning") {
          if (!gone.current) setNow(next);
          await new Promise((done) => setTimeout(done, 700));
          next = await get<Sweep>("sweep-state");
        }
        sum.freed += next.freed - before.freed;
        sum.binned += next.binned - before.binned;
        sum.gone += next.gone - before.gone;
        sum.failed.push(...next.failed.slice(before.failed.length));
        if (next.error) sum.failed.push(["Dọn dẹp", next.error]);
        if (!gone.current) setNow(next);
      } catch (error) {
        sum.failed.push(["Dọn dẹp", error instanceof Error ? error.message : String(error)]);
      }
    }
    result = sum;
    say("Dọn dẹp", `Đã dọn ${sum.gone} mục${sum.freed ? `, trống thêm ${size(sum.freed)}` : ""}.`);
    if (!gone.current) setPrefixes(false);
    get<{ roots: Root[] }>("places").then((answer) => gone.current || setRoots(answer.roots), () => undefined);
  };
  const sure = () => {
    const bin = picked.filter((one) => one.bin);
    const programs = picked.flatMap((one) => one.junk?.programs ?? []);
    showModal(
      <ConfirmModal
        strTitle={`Dọn ${picked.length} mục, ${size(total(picked))}?`}
        strDescription={
          <>
            {bin.length > 0 && <div>{bin.length} mục vào thùng rác của Game Hub, lấy lại được.</div>}
            {picked.length > bin.length && <div>{picked.length - bin.length} mục xóa thẳng, không lấy lại được.</div>}
            {programs.length > 0 && <div>Game cài bên trong cũng mất: {programs.join(", ")}.</div>}
            <div>Save trong compatdata được đưa lên Drive trước. Trước khi xóa, app kiểm tra lại từng mục.</div>
          </>
        }
        strOKButtonText="Dọn"
        strCancelButtonText="Hủy"
        bDestructiveWarning
        onOK={clean}
      />,
    );
  };
  const empty = () =>
    showModal(
      <ConfirmModal
        strTitle="Xóa hẳn những gì trong thùng rác?"
        strDescription="Gồm cả những thứ bạn xóa trước đây ở Quản lý file. Không khôi phục được nữa."
        strOKButtonText="Xóa hẳn"
        strCancelButtonText="Hủy"
        bDestructiveWarning
        onOK={async () => {
          try {
            await get("empty");
            if (result) result = { ...result, freed: result.freed + result.binned, binned: 0 };
            say("Thùng rác", "Đã dọn sạch.");
          } catch (error) {
            say("Thùng rác", why(error));
          }
          redraw();
        }}
      />,
    );
  const tick = (item: Item) => {
    if (item.kept) return;
    ticked ??= new Set();
    if (!ticked.delete(item.path)) ticked.add(item.path);
    redraw();
  };
  const all = (wanted: (item: Item) => boolean) => {
    ticked = new Set(items.filter((one) => !one.kept && wanted(one)).map((one) => one.path));
    redraw();
  };

  const shown = items
    .filter((one) => show==="picked"?picked.includes(one):show !== "safe" || (one.safe && !one.kept))
    .sort((a, b) => (show === "old" ? a.modifiedMs - b.modifiedMs : b.size - a.size));
  const ready = now?.step === "done" && !busy;
  return (
    <>
      {!state.settings.classic && <Drives />}
      {state.settings.classic && roots.map((root) => (
        <Space key={root.path} root={root} freeable={items.filter((one) => !one.kept && (root.path.startsWith("/run/media") ? one.path.startsWith(root.path) : !one.path.startsWith("/run/media"))).reduce((sum, one) => sum + one.size, 0)} />
      ))}
      <Text size={12} color={SUB} wrap>
        Bạn chọn từng mục trước khi dọn. Game đang cài, save, ảnh và tài liệu không bị thay đổi.
      </Text>
      {problem && <Empty>{problem}</Empty>}
      {busy ? (
        <Card>
          <Text size={14} bold>
            {now?.step === "cleaning" ? "Đang dọn" : now?.step === "looking" ? "Đang quét" : "Đang xem compatdata, có thể mất một phút"}
          </Text>
          <Text size={11} color={SUB}>
            {now?.at || "…"}
          </Text>
          <div style={{ height: "8px" }} />
          <Meter part={now?.part ?? 0} />
          <Text size={11} color={SUB}>
            {now?.step === "looking" ? `Đã xem ${now.folders} thư mục, thấy ${now.items.length} mục` : ""}
          </Text>
          <div style={{ height: "8px" }} />
          <Button icon={<LuX />} open={() => get("sweep-stop").then(look, look)}>
            Dừng
          </Button>
        </Card>
      ) : (
        <Focusable style={{ display: "flex", gap: "8px" }}>
          <Button main={!ready} icon={<LuBrush />} open={() => start(false)}>
            Quét nhanh
          </Button>
          <Button icon={<LuSearch />} open={() => start(true)}>
            Quét sâu
          </Button>
        </Focusable>
      )}
      {!busy && !ready && (
        <Text size={12} color={SUB} wrap>
          Quét nhanh xem những chỗ hay có rác. Quét sâu xem mọi thư mục trên SSD, HDD và thẻ nhớ, mất vài phút.
        </Text>
      )}
      {ready && now?.error && <Empty>{explain(now.error)}</Empty>}
      {result && !busy && (
        <Card style={{ borderColor: GREEN }}>
          <Text size={14} bold wrap>
            Đã dọn {result.gone} mục{result.freed ? `, trống thêm ${size(result.freed)}` : ""}
          </Text>
          {result.failed.slice(0, 6).map(([name, error], at) => (
            <Text key={at} size={12} color={AMBER} wrap>
              {name}: {explain(error)}
            </Text>
          ))}
          {result.binned > 0 && (
            <>
              <Text size={12} color={SUB} wrap>
                {size(result.binned)} đang ở thùng rác. Chơi thử vài game, thấy ổn thì xóa hẳn để lấy lại chỗ.
              </Text>
              <div style={{ height: "8px" }} />
              <Button icon={<LuTrash2 />} open={empty}>
                Xóa hẳn {size(result.binned)}
              </Button>
            </>
          )}
        </Card>
      )}
      {ready && !items.length && !now?.error && <Empty>Máy sạch rồi, không có gì thừa.</Empty>}
      {ready && items.length > 0 && (
        <>
          <div>
            <div style={{ fontSize: "24px", lineHeight: "30px", fontWeight: 700, color: ACCENT }}>{size(total(items.filter((one) => !one.kept)))}</div>
            <Text size={12} color={SUB}>
              {now?.stopped ? "Có thể giải phóng, quét chưa hết" : "Dung lượng có thể giải phóng"}
            </Text>
          </div>
          <List>
            {ALL.map((kind) => [kind, items.filter((one) => one.kind === kind && !one.kept)] as const)
              .filter(([, list]) => list.length > 0)
              .map(([kind, list]) => {
                const on = list.filter((one) => ticked?.has(one.path)).length;
                return (
                  <ListRow
                    key={kind}
                    left={<Ring part={on / list.length} />}
                    title={KINDS[kind]}
                    text={`${size(total(list))} · ${on ? `đã chọn ${on}/${list.length}` : `${list.length} mục`}`}
                    right={<span />}
                    open={() => {
                      ticked ??= new Set();
                      for (const one of list) on === list.length ? ticked.delete(one.path) : ticked.add(one.path);
                      redraw();
                    }}
                  />
                );
              })}
          </List>
          <Button main disabled={!picked.length} icon={<LuTrash2 />} open={sure}>
            Dọn {picked.length} mục · {size(total(picked))}
          </Button>
          <Focusable style={{ display: "flex", gap: "8px" }}>
            <Button open={() => all((one) => one.safe)}>Chọn mục an toàn</Button>
            <Button open={() => all(() => false)}>Bỏ chọn hết</Button>
          </Focusable>
          <Head>Chi tiết từng mục</Head>
          <Tabs
            value={show}
            change={setShow}
            options={[
              ["all", "Lớn nhất"],
              ["old", "Cũ nhất"],
              ["safe", "An toàn"],["picked","Đã chọn "+picked.length],
            ]}
          />
          {!shown.length && <Empty>Không có mục nào trong nhóm này.</Empty>}
          {ALL.map((kind) => [kind, shown.filter((one) => one.kind === kind)] as const)
            .filter(([, list]) => list.length > 0)
            .map(([kind, list]) => (
              <div key={kind} style={{ display: "flex", flexDirection: "column", gap: "9px" }}>
                <Head right={list.length}>{KINDS[kind]}</Head>
                <List>
                  {list.map((item) => (
                    <ListRow
                      key={item.path}
                      left={
                        item.kept ? (
                          <LuLock color={AMBER} style={{ flex: "none" }} />
                        ) : ticked?.has(item.path) ? (
                          <LuCheckSquare color={ACCENT} style={{ flex: "none" }} />
                        ) : (
                          <LuSquare color={SUB} style={{ flex: "none" }} />
                        )
                      }
                      title={titleOf(item)}
                      text={item.kept ? `Có save bên trong, giữ lại. ${parentOf(item.path)}` : reason(item)}
                      right={
                        <span style={{ flex: "none", fontSize: "12px", color: item.size > 1024 ** 3 ? AMBER : SUB }}>
                          {item.why === "empty" ? "" : size(item.size)}
                        </span>
                      }
                      open={() => (item.kept ? showModal(<Details item={item} tick={() => tick(item)} />) : tick(item))}
                      more={[() => showModal(<Details item={item} tick={() => tick(item)} />), "Chi tiết"]}
                    />
                  ))}
                </List>
              </div>
            ))}
        </>
      )}
    </>
  );
}
