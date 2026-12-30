import { ConfirmModal, DialogButton, Focusable, ModalRoot, showModal, staticClasses } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import { LuBrush, LuCheckSquare, LuLock, LuSearch, LuSquare, LuTrash2, LuX } from "react-icons/lu";

import { get, nameOf, parentOf, why } from "./browse";
import type { Root } from "./browse";
import { ACCENT, AMBER, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, SUB, Tabs, Text, line } from "./kit";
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

export function Clean() {
  const [now, setNow] = useState<Sweep>();
  const [roots, setRoots] = useState<Root[]>([]);
  const [problem, setProblem] = useState("");
  const [, again] = useState(0);
  const [show, setShow] = useState<"all" | "safe" | "old">("all");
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

  const items = [...(now?.items ?? []), ...junks];
  // ticked from the start: what programs make again
  if (now?.step === "done" && !busy && !ticked && items.length) {
    ticked = new Set(items.filter((one) => one.safe).map((one) => one.path));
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
    .filter((one) => show !== "safe" || one.safe)
    .sort((a, b) => (show === "old" ? a.modifiedMs - b.modifiedMs : b.size - a.size));
  const ready = now?.step === "done" && !busy;
  return (
    <>
      <Card>
        <Text size={14} bold wrap>
          Quét và dọn cả máy
        </Text>
        <Text size={12} color={SUB} wrap>
          Bạn chọn từng mục trước khi dọn. Game đang cài, save, ảnh và tài liệu của bạn không bị đụng tới.
        </Text>
        {roots.map((root) => (
          <Text key={root.path} size={12} color={SUB}>
            {root.path}: trống {size(root.free ?? 0)}
          </Text>
        ))}
      </Card>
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
          <Card>
            <div style={line}>
              <div style={{ flex: 1, minWidth: 0 }}>
                <Text size={12} color={SUB}>
                  {now?.stopped ? "Đã dừng giữa chừng, thấy được" : "Có thể dọn"}
                </Text>
                <Text size={22} bold>
                  {size(total(items.filter((one) => !one.kept)))}
                </Text>
              </div>
            </div>
            {ALL.map((kind) => [kind, total(items.filter((one) => one.kind === kind && !one.kept))] as const)
              .filter(([, bytes]) => bytes > 0)
              .map(([kind, bytes]) => (
                <div key={kind} style={{ marginTop: "7px" }}>
                  <div style={{ ...line, justifyContent: "space-between" }}>
                    <Text size={12}>{KINDS[kind]}</Text>
                    <Text size={12} color={SUB}>
                      {size(bytes)}
                    </Text>
                  </div>
                  <Meter part={bytes / Math.max(1, total(items.filter((one) => !one.kept)))} />
                </div>
              ))}
          </Card>
          <Button main disabled={!picked.length} icon={<LuTrash2 />} open={sure}>
            Dọn {picked.length} mục, {size(total(picked))}
          </Button>
          <Focusable style={{ display: "flex", gap: "8px" }}>
            <Button open={() => all((one) => one.safe)}>Chỉ mục an toàn</Button>
            <Button open={() => all(() => false)}>Bỏ chọn hết</Button>
          </Focusable>
          <Tabs
            value={show}
            change={setShow}
            options={[
              ["all", "Lớn nhất"],
              ["old", "Cũ nhất"],
              ["safe", "An toàn"],
            ]}
          />
          <Text size={11} color={SUB} wrap>
            A chọn hoặc bỏ chọn, X xem chi tiết.
          </Text>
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
