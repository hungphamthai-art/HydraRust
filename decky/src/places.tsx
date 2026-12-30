import {
  ButtonItem,
  ConfirmModal,
  DialogButton,
  Focusable,
  ModalRoot,
  PanelSection,
  PanelSectionRow,
  Spinner,
  showModal,
  staticClasses,
} from "@decky/ui";
import { addEventListener, callable, openFilePicker, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import type { ReactNode } from "react";
import { FaCheck, FaFile, FaFolder, FaGamepad, FaSearch, FaTimes } from "react-icons/fa";

import {
  AMBER,
  BLUE,
  Bar,
  GREEN,
  Hero,
  WORDS,
  ago,
  choose,
  confirm,
  describeTrace,
  explain,
  findSave,
  getFinding,
  getTraces,
  ignore,
  minor,
  oneLine,
  row,
  say,
  setFolders,
  size,
  stopFinding,
  takeBack,
  time,
  useCopy,
} from "./shared";
import type { Copy, Finding, Game, Missing, Trace, Unknown, Version } from "./shared";

type Answer = { error?: string } | void;

const importSaves = callable<
  [path: string, game: string],
  { added?: string[]; kept?: string[]; empty?: string[]; error?: string }
>("import_saves");
/** One game's save from a backup, beside the one it has. */
async function fromBackup(path: string, game: string): Promise<{ error?: string }> {
  const answer = await importSaves(path, game);
  if (answer.error || answer.added?.length) return answer;
  return { error: answer.kept?.length ? "same-save" : answer.empty?.length ? "empty-backup" : "zip:" };
}

const FILE = 0;
const FOLDER = 1;
/** Steam's own folder of a prefix, told apart by its number. */
const prefixId = (path: string) => path.match(/compatdata\/(\d+)/)?.[1];
const short = (path: string) =>
  path.replace(/^.*\/compatdata\/(\d+)\/pfx\/drive_c\/users\/[^/]+\//, "[$1] ").replace(/^\/home\/[^/]+\//, "~/");

/** Runs one action, says how it went, and closes. */
function useAction(title: string, done: () => void, closeModal?: () => void) {
  const [working, setWorking] = useState(false);
  const act = async (work: Promise<Answer>, text: string, stay = false) => {
    setWorking(true);
    const answer = (await work.catch((error) => ({ error: String(error) }))) as { error?: string } | undefined;
    setWorking(false);
    say(title, answer?.error ? explain(answer.error) : text);
    if (answer?.error) return;
    if (!stay) closeModal?.();
    done();
  };
  return { working, act };
}

export function PathRow(props: { color: string; title: string; text: string; open: () => void }) {
  const [focused, setFocused] = useState(false);
  return (
    <Focusable
      onActivate={props.open}
      onClick={props.open}
      onGamepadFocus={() => setFocused(true)}
      onGamepadBlur={() => setFocused(false)}
      style={{
        padding: "8px 10px",
        marginBottom: "6px",
        borderRadius: "10px",
        borderLeft: `3px solid ${props.color}`,
        background: focused ? "#ffffff2e" : "#ffffff0d",
        cursor: "pointer",
      }}
    >
      <div style={{ ...oneLine, fontSize: "13px", lineHeight: "17px", fontWeight: 600, color: "#fff" }}>
        {props.title}
      </div>
      <div style={{ ...minor, ...oneLine }}>{props.text}</div>
    </Focusable>
  );
}

function Title({ children }: { children: ReactNode }) {
  return <div style={{ fontWeight: 700, margin: "16px 0 6px" }}>{children}</div>;
}

const column = { display: "flex", flexDirection: "column", gap: "8px" } as const;

/** Where a game's save is: any number of folders and files. */
function Places(props: {
  game: string;
  title: string;
  paths: string[];
  chosen: boolean;
  working: boolean;
  act: (work: Promise<Answer>, text: string, stay?: boolean) => Promise<void>;
  closeModal?: () => void;
}) {
  const [paths, setPaths] = useState(props.paths);
  const save = (next: string[]) => {
    setPaths(next);
    return props.act(setFolders(props.game, next), next.length ? "Đã lưu chỗ save." : "App sẽ tự tìm lại.", true);
  };
  const add = async (kind: number) => {
    const from = paths[0]?.replace(/\/[^/]*$/, "") || "/home";
    const picked = await openFilePicker(kind as any, from, kind === FILE, true, undefined, undefined, true, true).catch(
      () => undefined,
    );
    const path = picked?.realpath || picked?.path;
    if (path && !paths.includes(path)) await save([...paths, path]);
  };
  return (
    <>
      <Title>Nơi lưu save</Title>
      <Focusable style={column}>
        {paths.map((path) => (
          <Focusable key={path} style={{ ...row, gap: "8px" }}>
            <div style={{ flex: 1, minWidth: 0, fontSize: "12px", wordBreak: "break-all" }}>{short(path)}</div>
            <DialogButton
              style={{ width: "40px", minWidth: "40px", padding: "8px" }}
              disabled={props.working}
              onClick={() => save(paths.filter((other) => other !== path))}
            >
              <FaTimes />
            </DialogButton>
          </Focusable>
        ))}
        <Focusable style={{ display: "flex", gap: "8px" }}>
          <DialogButton disabled={props.working} onClick={() => add(FOLDER)}>
            <FaFolder /> Thêm thư mục
          </DialogButton>
          <DialogButton disabled={props.working} onClick={() => add(FILE)}>
            <FaFile /> Thêm file
          </DialogButton>
        </Focusable>
        <DialogButton
          disabled={props.working}
          onClick={async () => {
            await props.act(findSave(props.game), "Đang chuẩn bị. Đợi báo sẵn sàng rồi mở game.");
          }}
        >
          <FaSearch /> Tìm khi chơi: app xem game ghi file ở đâu
        </DialogButton>
        {props.chosen && (
          <DialogButton disabled={props.working} onClick={() => save([])}>
            Bỏ lựa chọn, để app tự tìm
          </DialogButton>
        )}
      </Focusable>
    </>
  );
}

function Copies({
  game,
  working,
  act,
}: {
  game: Game;
  working: boolean;
  act: (work: Promise<Answer>, text: string) => void;
}) {
  const copies = game.copies ?? [];
  if (copies.length < 2) return null;
  const newest = Math.max(...copies.map((copy) => copy.modifiedMs));
  // one folder with a folder for each account, not several prefixes
  const accounts = copies.every((copy) => !/compatdata|[\\/]pfx$/.test(copy.prefix) && /[\\/][\da-f_-]*\d[\da-f_-]*$/i.test(copy.prefix));
  const label = (copy: Copy) =>
    `${ago(copy.modifiedMs)}, ${copy.files} file, ${size(copy.size)}${copy.modifiedMs === newest ? ", chơi gần nhất" : ""}`;
  return (
    <>
      <Title>Có {copies.length} bản save trên máy này</Title>
      <div style={{ ...minor, marginBottom: "8px" }}>
        {accounts
          ? "Mỗi thư mục số là một ID mà game từng chạy. App tự dùng ID chơi gần nhất và chép save từ máy kia vào đó. Nếu sai thì chọn lại ở đây."
          : "Mỗi lần thêm lại game vào Steam là một bản mới. App chỉ đồng bộ một bản, các bản kia vẫn nằm yên."}
      </div>
      <Focusable style={column}>
        {copies.map((copy) => (
          <DialogButton
            key={copy.prefix}
            disabled={working || copy.used}
            style={{ textAlign: "left", border: copy.used ? `1px solid ${GREEN}` : undefined }}
            onClick={() => act(useCopy(game.game, copy.prefix), "Đã đổi bản save.")}
          >
            <div style={{ color: copy.used ? GREEN : undefined }}>
              {copy.used ? "Đang dùng: " : "Dùng bản này: "}
              {accounts ? `ID ${copy.prefix.split(/[\\/]/).pop()}` : (prefixId(copy.prefix) ?? copy.prefix)}
            </div>
            <div style={minor}>{label(copy)}</div>
          </DialogButton>
        ))}
      </Focusable>
    </>
  );
}

/** Where the save is, under which account, and what became of it. */
function Track({
  game,
  working,
  act,
}: {
  game: Game;
  working: boolean;
  act: (work: Promise<Answer>, text: string) => void;
}) {
  const [traces, setTraces] = useState<Trace[]>([]);
  useEffect(() => {
    getTraces()
      .then((answer) => setTraces((answer.traces ?? []).filter((one) => one.game === game.game)))
      .catch(() => undefined);
  }, []);
  const back = (one: Trace) =>
    showModal(
      <ConfirmModal
        strTitle={game.title}
        strDescription={`Lấy lại save của máy này như trước lúc ${time(one.atMs)}? Save hiện tại cũng được giữ lại, đổi ý thì lấy lại được.`}
        strOKButtonText="Lấy lại"
        strCancelButtonText="Hủy"
        onOK={() => act(takeBack(game.game, one.backup ?? ""), "Đã lấy lại save trước đó.")}
      />,
    );
  return (
    <>
      <Title>Theo dõi save</Title>
      <div style={{ ...minor, marginBottom: "8px", overflowWrap: "anywhere" }}>
        {game.places.length ? `Đang lưu ở ${game.places.map(short).join(", ")}` : "Chưa có save trên máy này"}
        {game.account ? `. ID đang dùng: ${game.account}` : ""}
        {game.moved ? ". App tự thấy chỗ này khi bạn chơi" : ""}.
      </div>
      <Focusable style={column}>
        {traces.slice(0, 12).map((one) =>
          one.backup || one.what === "unsure" ? (
            <DialogButton
              key={`${one.atMs}${one.what}`}
              disabled={working}
              style={{ textAlign: "left" }}
              onClick={() =>
                one.backup ? back(one) : act(setFolders(game.game, [one.to]), "Đã nhận chỗ save này.")
              }
            >
              <div>{one.backup ? "Lấy lại save trước lúc này" : "Đúng, đây là chỗ save"}</div>
              <div style={minor}>
                {time(one.atMs)}: {describeTrace(one)}
              </div>
            </DialogButton>
          ) : (
            <div key={`${one.atMs}${one.what}`} style={{ ...minor, overflowWrap: "anywhere" }}>
              {time(one.atMs)}: {describeTrace(one)}
            </div>
          ),
        )}
        {!traces.length && <div style={minor}>Chưa có thay đổi nào.</div>}
      </Focusable>
    </>
  );
}

export function GameModal({ game, closeModal, done }: { game: Game; closeModal?: () => void; done: () => void }) {
  const { working, act } = useAction(game.title, done, closeModal);
  const ask = (version: Version | null) =>
    showModal(
      <ConfirmModal
        strTitle={game.title}
        strDescription={
          version
            ? `Dùng save từ ${version.device}, ${time(version.createdMs)}? Save hiện tại trên máy này được giữ lại trên Drive.`
            : "Dùng save trên máy này làm bản mới nhất? Các bản khác vẫn còn trên Drive."
        }
        strOKButtonText="Dùng bản này"
        strCancelButtonText="Hủy"
        onOK={() => act(choose(game.game, game.system, version?.id ?? ""), "Đã chọn xong.")}
      />,
    );
  const unlinked = game.status === "needs-confirmation" || game.status === "ignored";
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{game.title}</div>
      <div>
        {WORDS[game.status]}
        {game.message ? `: ${explain(game.message)}` : ""}
      </div>
      {working && <Spinner style={{ height: "2em" }} />}
      {unlinked && (
        <Focusable style={{ marginTop: "12px" }}>
          <DialogButton disabled={working} onClick={() => act(confirm([game.game]), "Đã xác nhận.")}>
            <FaCheck /> Đúng là save của game này
          </DialogButton>
        </Focusable>
      )}
      <Copies game={game} working={working} act={act} />
      <Track game={game} working={working} act={act} />
      {!unlinked && (
        <>
          <Title>Các bản đã lưu</Title>
          <div style={{ ...minor, marginBottom: "8px" }}>
            Chỉ gồm file save. File cài đặt hình ảnh, âm thanh, phím bấm ở máy nào giữ ở máy đó.
          </div>
          <Focusable style={column}>
            {game.localFiles > 0 && game.status !== "synced" && (
              <DialogButton disabled={working} onClick={() => ask(null)}>
                Máy này: {time(game.localModifiedMs)}, {size(game.localSize)}
              </DialogButton>
            )}
            {game.versions.slice(0, 20).map((version) => (
              <DialogButton key={version.id} disabled={working} onClick={() => ask(version)}>
                {version.newest ? "★ " : ""}
                {version.device}: {time(version.createdMs)}, {version.files} file, {size(version.size)}
              </DialogButton>
            ))}
            {!game.versions.length && <div style={minor}>Chưa có bản nào trên Drive.</div>}
          </Focusable>
        </>
      )}
      <Places
        game={game.game}
        title={game.title}
        paths={game.places}
        chosen
        working={working}
        act={act}
        closeModal={closeModal}
      />
      {!unlinked && (
        <Focusable style={{ marginTop: "16px" }}>
          <DialogButton
            disabled={working}
            onClick={async () => {
              const file = await openFilePicker(FILE as any, "/home", true, true, undefined, ["zip"]).catch(() => undefined);
              if (file) await act(fromBackup(file.realpath || file.path, game.game), "Đã đưa bản này lên Drive. Chọn bản muốn chơi ở trên.");
            }}
          >
            Thêm bản save từ backup Ludusavi (.zip)
          </DialogButton>
        </Focusable>
      )}
      {game.status !== "ignored" && (
        <Focusable style={{ marginTop: "16px" }}>
          <DialogButton disabled={working} onClick={() => act(ignore(game.game), "Đã bỏ qua.")}>
            Không đồng bộ game này
          </DialogButton>
        </Focusable>
      )}
    </ModalRoot>
  );
}

export function MissingModal({ game, closeModal, done }: { game: Missing; closeModal?: () => void; done: () => void }) {
  const { working, act } = useAction(game.title, done, closeModal);
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>{game.title}</div>
      <div>Chưa biết game này lưu ở đâu.</div>
      {working && <Spinner style={{ height: "2em" }} />}
      {game.suggested.length > 0 && (
        <>
          <Title>Vừa ghi khi bạn chơi</Title>
          <Focusable style={column}>
            {game.suggested.map((path) => (
              <DialogButton
                key={path}
                disabled={working}
                style={{ fontSize: "12px", wordBreak: "break-all" }}
                onClick={() => act(setFolders(game.game, [path]), "Đã nhận chỗ save.")}
              >
                Đúng, đây là save: {short(path)}
              </DialogButton>
            ))}
          </Focusable>
        </>
      )}
      <Places
        game={game.game}
        title={game.title}
        paths={[]}
        chosen={false}
        working={working}
        act={act}
        closeModal={closeModal}
      />
    </ModalRoot>
  );
}

export function UnknownModal(props: {
  save: Unknown;
  games: Game[];
  missing: Missing[];
  closeModal?: () => void;
  done: () => void;
}) {
  const { save, games, missing } = props;
  const { working, act } = useAction(save.name, props.done, props.closeModal);
  const known = [
    ...missing.map((game) => ({ id: game.game, title: game.title, places: [] as string[] })),
    ...games.map((game) => ({ id: game.game, title: game.title, places: game.places })),
  ].filter((game, at, all) => all.findIndex((other) => other.id === game.id) === at);
  known.sort((a, b) => Number(b.title === save.maybe) - Number(a.title === save.maybe));
  return (
    <ModalRoot closeModal={props.closeModal}>
      <div className={staticClasses.Title}>Save này của game nào?</div>
      <div style={{ fontSize: "12px", wordBreak: "break-all" }}>{short(save.path)}</div>
      <div style={{ ...minor, margin: "4px 0 12px" }}>
        {save.files} file, {size(save.size)}, {ago(save.modifiedMs)}
      </div>
      {working && <Spinner style={{ height: "2em" }} />}
      <Focusable style={column}>
        {known.map((game) => (
          <DialogButton
            key={game.id}
            disabled={working}
            onClick={() => act(setFolders(game.id, [...game.places, save.path]), `Đã gán cho ${game.title}.`)}
          >
            {game.title}
          </DialogButton>
        ))}
        {!known.length && <div>Chưa có game nào để gán.</div>}
      </Focusable>
    </ModalRoot>
  );
}

/** The search while playing: it goes on when this page is closed. */
export function FindCard({ done }: { done: () => void }) {
  const [now, setNow] = useState<Finding>();
  const [closed, setClosed] = useState(false);
  const look = useCallback(async () => {
    setNow(await getFinding().catch(() => undefined));
  }, []);
  useEffect(() => {
    look();
    const listener = addEventListener<[Finding]>("finding", (finding) => {
      setClosed(false);
      setNow(finding);
    });
    return () => {
      removeEventListener("finding", listener);
    };
  }, [look]);
  if (!now?.game || closed || now.step === "stopped") return null;
  const end = async () => {
    await stopFinding();
    setClosed(true);
  };
  const use = async (paths: string[]) => {
    const answer = await setFolders(now.game, paths);
    say(now.title, answer?.error ? explain(answer.error) : "Đã nhận chỗ save.");
    if (answer?.error) return;
    await end();
    done();
  };
  const likely = now.places.filter((place) => place.likely).map((place) => place.path);
  const cards = {
    preparing: ["Đang chuẩn bị", "Ghi nhớ hiện trạng, chờ một chút rồi mới mở game."],
    waiting: ["Giờ mở game đi", "Vào game và lưu một lần. App đang theo dõi."],
    playing: ["Đang theo dõi game", "Hãy lưu trong game. Chưa thấy file save nào."],
    found: ["Đã tìm thấy save", now.running ? "Bạn có thể đóng game." : "Bấm dưới để dùng chỗ này."],
    nothing: ["Chưa thấy save", "Chọn một chỗ khả nghi bên dưới, hoặc tự chọn thư mục."],
  }[now.step];
  const color = now.step === "found" ? GREEN : now.step === "nothing" ? AMBER : BLUE;
  return (
    <PanelSection>
      <PanelSectionRow>
        <Hero
          color={color}
          icon={now.step === "found" ? <FaCheck /> : now.step === "playing" ? <FaGamepad /> : <FaSearch />}
          title={cards[0]}
          text={now.title}
          detail={cards[1]}
        >
          {color === BLUE && <Bar color={BLUE} />}
        </Hero>
      </PanelSectionRow>
      {likely.length > 1 && (
        <PanelSectionRow>
          <ButtonItem layout="below" onClick={() => use(likely)}>
            Dùng cả {likely.length} chỗ
          </ButtonItem>
        </PanelSectionRow>
      )}
      {["found", "nothing"].includes(now.step) &&
        now.places.map((place) => (
          <PathRow
            key={place.path}
            color={place.likely ? GREEN : AMBER}
            title={`${place.likely ? "Dùng" : "Có thể là"} ${short(place.path)}`}
            text={place.files.join(", ")}
            open={() => use([place.path])}
          />
        ))}
      <PanelSectionRow>
        <ButtonItem layout="below" onClick={end}>
          {now.step === "nothing" || now.step === "found" ? "Đóng" : "Dừng tìm"}
        </ButtonItem>
      </PanelSectionRow>
    </PanelSection>
  );
}
