import { ConfirmModal, Focusable, ModalRoot, showModal, staticClasses, } from "@decky/ui";
import { GoButton as DialogButton } from "./busy";
import { addEventListener, openFilePicker, removeEventListener } from "@decky/api";
import { useEffect, useReducer, useState } from "react";
import { LuLanguages, LuTrash2 } from "react-icons/lu";

import { callable } from "./calls";
import { notify, state } from "./data";
import type { Whole } from "./data";
import { AMBER, Art, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, SUB, Tabs, Text, grow, line } from "./kit";
import type { Go } from "./parts";
import { ago, explain, minor, say, size } from "./shared";
import { plain } from "./steamtime";

/**
 * Translations the user sent from the PC. They are put in only when the user
 * presses the button, and the copy in Drive is deleted afterwards.
 */

interface Match {
  title: string;
  dir: string;
  here: number;
  equal: number;
  of: number;
  /** The same version of the game, as far as one can tell. */
  sure: boolean;
}
interface Offer {
  id: string;
  title: string;
  steam: number | null;
  device: string;
  createdMs: number;
  size: number;
  files: number;
  matches: Match[];
}
interface Installed {
  title: string;
  dir: string;
  on: boolean;
  kept: boolean;
  busy: boolean;
  size: number;
  files: number;
  installedMs: number;
}
interface Moving {
  title: string;
  step: "fetching" | "checking" | "placing" | "done";
  done: number;
  total: number;
}
type Answer = { error?: string };

const getPatches = callable<
  [],
  { installed?: Installed[]; offered?: Offer[]; moving?: Moving | null; error?: string | null }
>("patches");
const install = callable<[id: string, title: string, folder: string, keep: boolean], Answer>("install_patch");
const stop = callable<[], void>("stop_patch");
const turn = callable<[folder: string, on: boolean], Answer>("switch_patch");
const removePatch = callable<[folder: string], Answer>("remove_patch");
const deletePatch = callable<[id: string], Answer>("delete_patch");

const known: {
  installed: Installed[];
  offered: Offer[];
  moving: Moving | null;
  error: string;
  looking: boolean;
  at: number;
} = { installed: [], offered: [], moving: null, error: "", looking: false, at: 0 };
const pages = new Set<() => void>();
const changed = () => pages.forEach((tell) => tell());

export const offers = (): Offer[] => known.offered;

async function load(): Promise<void> {
  if (known.looking) return;
  known.looking = true;
  changed();
  const answer = await getPatches().catch((error) => ({ error: String(error) }) as Awaited<ReturnType<typeof getPatches>>);
  known.looking = false;
  known.moving = answer.moving ?? null;
  known.error = answer.error ?? "";
  if (answer.installed) known.installed = answer.installed;
  if (answer.offered && !answer.error) known.offered = answer.offered;
  if (!answer.moving) known.at = Date.now();
  changed();
}

function useViet() {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => {
    pages.add(again);
    return () => {
      pages.delete(again);
    };
  }, []);
  return known;
}

/** Listens as long as the plugin runs. Drive is asked once after the start,
 * later only when the page is opened. */
export function startViet(): () => void {
  const first = setTimeout(load, 15000);
  const listener = addEventListener<[Moving & { error?: string; left?: string | null }]>("patch", (now) => {
    if (now.step !== "done") {
      known.moving = now;
      changed();
      return;
    }
    known.moving = null;
    if (now.error) notify("warn", `Chưa cài được Việt hoá`, `${now.title}: ${explain(now.error)}`);
    else {
      notify("done", "Đã cài Việt hoá", `${now.title}. ${now.left ? "Chưa xóa được bản trên Drive." : "Bản trên Drive đã xóa."}`, now.title);
    }
    load();
  });
  return () => {
    clearTimeout(first);
    removeEventListener("patch", listener);
  };
}

function InstallModal({ offer, closeModal }: { offer: Offer; closeModal?: () => void }) {
  const [folder, setFolder] = useState(offer.matches[0]?.dir ?? "");
  const [keep, setKeep] = useState<"keep" | "replace">("keep");
  const match = offer.matches.find((one) => one.dir === folder);
  const pick = async () => {
    const picked = await openFilePicker(1, "/home", false).catch(() => undefined);
    const path = picked?.realpath ?? picked?.path;
    if (path) setFolder(path);
  };
  const start = async () => {
    const answer = await install(offer.id, offer.title, folder, keep === "keep").catch((error) => ({
      error: String(error),
    }));
    if (answer?.error) {
      say(offer.title, explain(answer.error));
      return;
    }
    closeModal?.();
    load();
  };
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>Cài Việt hoá cho {offer.title}</div>
      <div style={minor}>
        {offer.files} file, {size(offer.size)}, gửi từ {offer.device} {ago(offer.createdMs)}
      </div>
      <div style={{ fontWeight: 700, margin: "14px 0 6px" }}>Thư mục game</div>
      <Focusable style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
        {offer.matches.slice(0, 4).map((one) => (
          <DialogButton
            key={one.dir}
            style={{ textAlign: "left", border: one.dir === folder ? `1px solid ${GREEN}` : undefined }}
            onClick={() => setFolder(one.dir)}
          >
            <div>{one.title}</div>
            <div style={{ ...minor, wordBreak: "break-all" }}>{one.dir}</div>
          </DialogButton>
        ))}
        {!!folder && !match && <div style={{ ...minor, wordBreak: "break-all" }}>{folder}</div>}
        <DialogButton onClick={pick}>Chọn thư mục khác</DialogButton>
      </Focusable>
      {match && !match.sure && (
        <div style={{ color: AMBER, marginTop: "10px" }}>
          Game trên máy này có vẻ khác phiên bản với PC ({match.equal}/{match.of} file giống nhau). Cài vào có thể lỗi, nên
          giữ file gốc.
        </div>
      )}
      {!!folder && !match && (
        <div style={{ color: AMBER, marginTop: "10px" }}>
          App không chắc đây là đúng game. Hãy kiểm tra lại, và nên giữ file gốc.
        </div>
      )}
      <div style={{ fontWeight: 700, margin: "14px 0 6px" }}>File gốc của game</div>
      <Focusable style={{ display: "flex", gap: "6px" }}>
        <DialogButton
          style={{ border: keep === "keep" ? `1px solid ${GREEN}` : undefined }}
          onClick={() => setKeep("keep")}
        >
          Giữ, để đổi qua lại
        </DialogButton>
        <DialogButton
          style={{ border: keep === "replace" ? `1px solid ${GREEN}` : undefined }}
          onClick={() => setKeep("replace")}
        >
          Xóa, đỡ tốn chỗ
        </DialogButton>
      </Focusable>
      <div style={{ ...minor, marginTop: "6px" }}>
        {keep === "keep"
          ? "Đổi được giữa tiếng Việt và bản gốc bất cứ lúc nào."
          : "Muốn về bản gốc thì phải cài lại game."}
      </div>
      <Focusable style={{ display: "flex", gap: "8px", marginTop: "18px" }}>
        <DialogButton disabled={!folder} onClick={start}>
          Cài
        </DialogButton>
        <DialogButton onClick={closeModal}>Hủy</DialogButton>
      </Focusable>
    </ModalRoot>
  );
}

const steps: Record<Moving["step"], string> = {
  fetching: "Đang tải về",
  checking: "Đang kiểm tra file",
  placing: "Đang đặt vào game",
  done: "Xong",
};

function Progress({ moving }: { moving: Moving }) {
  return (
    <Card>
      <Text size={14} bold>
        {moving.title}
      </Text>
      <Text size={12} color={SUB}>
        {steps[moving.step]}
        {moving.total ? `, ${size(moving.done)} trên ${size(moving.total)}` : ""}
      </Text>
      <div style={{ height: "7px" }} />
      <Meter part={moving.total ? moving.done / moving.total : 1} />
      {moving.step === "fetching" && (
        <div style={{ marginTop: "9px", display: "flex" }}>
          <Button open={() => stop()}>Dừng tải</Button>
        </div>
      )}
    </Card>
  );
}

const steamOf = (title: string, steam?: number | null) => steam ?? state.numbers[title] ?? null;

function OfferCard({ offer, busy }: { offer: Offer; busy: boolean }) {
  const best = offer.matches[0];
  const drop = () =>
    showModal(
      <ConfirmModal
        strTitle={`Xóa Việt hoá ${offer.title} khỏi Drive?`}
        strDescription="Muốn cài sau này thì phải gửi lại từ PC."
        strOKButtonText="Xóa"
        strCancelButtonText="Hủy"
        bDestructiveWarning
        onOK={async () => {
          const answer = await deletePatch(offer.id).catch((error) => ({ error: String(error) }));
          if (answer?.error) say(offer.title, explain(answer.error));
          load();
        }}
      />,
    );
  return (
    <Card>
      <div style={{ ...line, marginBottom: "10px" }}>
        <Art title={offer.title} steam={steamOf(offer.title, offer.steam)} shape="tall" style={{ width: "42px", height: "62px", borderRadius: "7px" }} />
        <div style={grow}>
          <Text size={14} bold>
            {offer.title}
          </Text>
          <Text size={11} color={SUB}>
            {offer.files} file, {size(offer.size)}, từ {offer.device}
          </Text>
          <Text size={11} color={best?.sure ? GREEN : AMBER} wrap>
            {!best ? "Chưa thấy game này trên máy" : best.sure ? "Đúng phiên bản game" : "Game có vẻ khác phiên bản"}
          </Text>
        </div>
      </div>
      <Focusable style={{ display: "flex", gap: "8px" }}>
        <Button main disabled={busy} icon={<LuLanguages />} open={() => showModal(<InstallModal offer={offer} />)}>
          Cài Việt hoá
        </Button>
        <div style={{ flex: "none", display: "flex" }}>
          <Button disabled={busy} open={drop}>
            <LuTrash2 />
          </Button>
        </div>
      </Focusable>
    </Card>
  );
}

/** Between the translation and the original, at once. */
function Language({ one }: { one: Installed }) {
  const [working, setWorking] = useState(false);
  const change = async (on: boolean) => {
    if (working || (on === one.on && !one.busy)) return;
    setWorking(true);
    const answer = await turn(one.dir, on).catch((error) => ({ error: String(error) }));
    setWorking(false);
    say(one.title, answer?.error ? explain(answer.error) : on ? "Đang dùng bản Việt hoá." : "Đã về bản gốc.");
    load();
  };
  if (!one.kept) {
    return (
      <Text size={11} color={SUB} wrap>
        Đang dùng Việt hoá. File gốc đã xóa nên không đổi lại được.
      </Text>
    );
  }
  return (
    <>
      <Tabs secondary
        value={one.on ? "vi" : "original"}
        change={(value) => change(value === "vi")}
        options={[
          ["vi", "Tiếng Việt"],
          ["original", "Bản gốc"],
        ]}
      />
      {(one.busy || working) && (
        <Text size={11} color={AMBER} wrap>
          {working ? "Đang đổi" : "Lần đổi trước bị ngắt. Chọn lại một bản để làm nốt."}
        </Text>
      )}
    </>
  );
}

const dropInstalled = (one: Installed) =>
  showModal(
    <ConfirmModal
      strTitle={one.kept ? `Gỡ Việt hoá khỏi ${one.title}?` : `Bỏ ${one.title} khỏi danh sách?`}
      strDescription={
        one.kept ? "Game về bản gốc và file Việt hoá trên máy này bị xóa." : "File Việt hoá vẫn nằm trong game."
      }
      strOKButtonText={one.kept ? "Gỡ" : "Bỏ"}
      strCancelButtonText="Hủy"
      onOK={async () => {
        const answer = await removePatch(one.dir).catch((error) => ({ error: String(error) }));
        if (answer?.error) say(one.title, explain(answer.error));
        load();
      }}
    />,
  );

export function Viet() {
  const { installed, offered, moving, error, looking, at } = useViet();
  const [group,setGroup]=useState<"all"|"new"|"installed">("all");
  useEffect(() => {
    if (Date.now() - known.at > 20000) load();
  }, []);
  return (
    <>
      {moving && <Progress moving={moving} />}
      {error && (
        <Card style={{ borderColor: AMBER }}>
          <Text wrap>{explain(error)}</Text>
        </Card>
      )}
      <Tabs value={group} change={setGroup} options={[["all","Tất cả"],["new","Chờ cài "+offered.length],["installed","Đã cài "+installed.length]]}/>
      {group!=="installed" && <>
      {offered.length > 0 && <Head right={offered.length}>Chờ cài</Head>}
      {offered.map((offer) => (
        <OfferCard key={offer.id} offer={offer} busy={!!moving} />
      ))}
      {!offered.length && !moving && !error && (
        <Empty>
          {looking && !at
            ? "Đang xem trên Drive"
            : "Chưa có Việt hoá nào trên Drive. Trên PC: mở Game Hub, mục Việt hoá, chọn game rồi bấm Lưu lên Drive."}
        </Empty>
      )}
      </>}
      {group==="installed" && !installed.length && <Empty>Chưa cài bản Việt hóa nào.</Empty>}
      {group!=="new" && installed.length > 0 && <Head right={installed.length}>Đã cài</Head>}
      {group!=="new" && installed.map((one) => (
        <Card key={one.dir} style={{ display: "flex", flexDirection: "column", gap: "9px" }}>
          <div style={line}>
            <Art title={one.title} steam={steamOf(one.title)} shape="small" style={{ width: "58px", height: "34px", borderRadius: "6px" }} />
            <div style={grow}>
              <Text size={14} bold>
                {one.title}
              </Text>
              <Text size={11} color={SUB}>
                {one.files} file, {size(one.size)}, cài {ago(one.installedMs)}
              </Text>
            </div>
          </div>
          <Language one={one} />
          <Button open={() => dropInstalled(one)}>{one.kept ? "Gỡ Việt hoá" : "Bỏ khỏi danh sách"}</Button>
        </Card>
      ))}
      <Button disabled={looking || !!moving} open={load}>
        {looking ? "Đang xem trên Drive" : "Xem lại trên Drive"}
      </Button>
    </>
  );
}

/** On a game's own page. */
export function GameViet({ game, go }: { game: Whole; go: Go }) {
  const { installed, offered } = useViet();
  const same = (title: string) => plain(title) === game.key;
  const one = installed.find((other) => same(other.title));
  const offer = offered.find(
    (other) => same(other.title) || (!!other.steam && other.steam === game.steam) || other.matches.some((match) => same(match.title)),
  );
  if (!one && !offer) {
    return null;
  }
  return (
    <>
      <Head>Ngôn ngữ</Head>
      {one && <Language one={one} />}
      {offer && (
        <List>
          <ListRow
            left={<LuLanguages color={GREEN} />}
            title="Có Việt hoá trên Drive"
            text={`${size(offer.size)}, bấm để cài`}
            open={() => (known.moving ? go({ name: "viet" }) : showModal(<InstallModal offer={offer} />))}
          />
        </List>
      )}
    </>
  );
}
