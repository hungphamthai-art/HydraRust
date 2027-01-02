import { ConfirmModal, Focusable, ModalRoot, TextField, showModal, staticClasses } from "@decky/ui";
import { useEffect, useState } from "react";
import { LuMonitor, LuPin } from "react-icons/lu";

import { callable } from "./calls";
import { InsideModal, chooseInto } from "./inside";
import { AMBER, Card, Dot, Empty, GREEN, Head, List, ListRow, SUB, Text, line } from "./kit";
import { choose, explain, say, size, time } from "./shared";
import type { Game, Version } from "./shared";
import { Styles } from "./theme";

const pinVersion = callable<[id: string, on: boolean, note: string], { error?: string }>("pin_version");
interface Compared {
  added: [string, number][];
  removed: [string, number][];
  changed: [string, number, number][];
  same: number;
  error?: string;
}
const compareVersions = callable<[game: string, system: string, older: string, newer: string], Compared>("compare_versions");

type Act = (work: Promise<{ error?: string } | void>, text: string, stay?: boolean) => void;

const last = (path: string) => path.split("/").pop() || path;

/** Two saves side by side: which files differ, and by how much. */
export function Compare({ game, older, newer, closeModal }: { game: Game; older: Version; newer: Version; closeModal?: () => void }) {
  const [found, setFound] = useState<Compared>();
  useEffect(() => {
    compareVersions(game.game, game.system, older.id, newer.id)
      .then(setFound)
      .catch((error) => setFound({ error: String(error), added: [], removed: [], changed: [], same: 0 }));
  }, []);
  const rows = found && !found.error ? [
    ...found.changed.map(([name, before, after]) => [name, before === after ? `Đã đổi, vẫn ${size(after)}` : `${size(before)} thành ${size(after)}`, AMBER]),
    ...found.added.map(([name, bytes]) => [name, `Mới có, ${size(bytes)}`, GREEN]),
    ...found.removed.map(([name, bytes]) => [name, `Không còn, ${size(bytes)}`, SUB]),
  ] : undefined;
  return (
    <ModalRoot closeModal={closeModal}>
      <Styles />
      <div className={staticClasses.Title}>So sánh hai bản save</div>
      <div className="gh" style={{ padding: 0, marginTop: "10px" }}>
        {[older, newer].map((one, at) => (
          <Text key={one.id} color={at ? undefined : SUB}>
            {at ? "Bản mới hơn" : "Bản cũ hơn"}: {one.device}, {time(one.createdMs)} · #{one.id.slice(-8)}
          </Text>
        ))}
        {!found && <Empty>Đang so sánh</Empty>}
        {found?.error && <Empty>{explain(found.error)}</Empty>}
        {rows && found && !found.error && (
          <>
            <Head right={`${found.same} file giống nhau`}>{rows.length ? `${rows.length} file khác nhau` : "Hai bản giống hệt nhau"}</Head>
            {rows.length > 0 && (
              <List>
                {rows.slice(0, 60).map(([name, text, color]) => (
                  <ListRow key={name} open={() => undefined} title={last(name)} text={text} color={color} />
                ))}
              </List>
            )}
          </>
        )}
      </div>
    </ModalRoot>
  );
}

function PinModal({ version, done, closeModal }: { version: Version; done: (note: string) => void; closeModal?: () => void }) {
  const [text, setText] = useState(version.note ?? "");
  return (
    <ConfirmModal
      strTitle="Ghim bản save này"
      strDescription="Bản đã ghim ở lại trên Drive cho tới khi bạn bỏ ghim. Có thể ghi vài chữ để nhớ, ví dụ: trước boss cuối."
      strOKButtonText="Ghim"
      strCancelButtonText="Hủy"
      onOK={() => done(text)}
      onCancel={closeModal}
      closeModal={closeModal}
    >
      <TextField value={text} focusOnMount onChange={(event) => setText(event.target.value)} />
    </ConfirmModal>
  );
}

/** Every version of a save there is to go back to, the newest first. */
export function Versions({ game, working, act, done, hideLocal }: { hideLocal?: boolean; game: Game; working: boolean; act: Act; done: () => void }) {
  const [list, setList] = useState(game.versions);
  const keepLocal = () =>
    showModal(
      <ConfirmModal
        strTitle={game.title}
        strDescription="Dùng save trên máy này làm bản mới nhất? Các bản khác vẫn còn trên Drive."
        strOKButtonText="Dùng bản này"
        strCancelButtonText="Hủy"
        onOK={() => act(choose(game.game, game.system, ""), "Đã chọn xong.")}
      />,
    );
  const pin = async (version: Version, on: boolean, note = "") => {
    const answer = await pinVersion(version.id, on, note).catch((error) => ({ error: String(error) }));
    if (answer?.error) return say(game.title, explain(answer.error));
    setList((now) => now.map((one) => (one.id === version.id ? { ...one, pinned: on, note } : one)));
    done();
  };
  const inside = (version: Version, at: number) =>
    showModal(
      <InsideModal
        game={game}
        version={version}
        use={(aim) => act(aim ? chooseInto(game.game, game.system, version.id, aim) : choose(game.game, game.system, version.id), aim ? "Đã ghi save vào chỗ bạn chọn." : "Đã chọn xong.")}
        more={[
          [version.pinned ? "Bỏ ghim" : "Ghim", () => void (version.pinned ? pin(version, false) : showModal(<PinModal version={version} done={(note) => pin(version, true, note)} />))],
          ...(list.length > 1
            ? [["So sánh", () => void showModal(at < list.length - 1 ? <Compare game={game} older={list[at + 1]} newer={version} /> : <Compare game={game} older={version} newer={list[0]} />)] as [string, () => void]]
            : []),
        ]}
      />,
    );
  const local = !hideLocal && game.localFiles > 0 && game.status !== "synced";
  return (
    <Focusable className="gh" style={{ padding: 0 }}>
      <Head right={list.length || undefined}>Các bản đã lưu</Head>
      {!list.length && !local && (
        <Card>
          <Text wrap color={SUB}>
            Chưa có bản nào trên Drive.
          </Text>
        </Card>
      )}
      <List>
        {local && (
          <ListRow
            left={<LuMonitor size={16} />}
            title={`Máy lúc quét, ${time(game.localModifiedMs)}`}
            text={`${game.localFiles} file, ${size(game.localSize)}, chưa lên Drive`}
            color={AMBER}
            open={() => !working && keepLocal()}
          />
        )}
        {list.slice(0, 40).map((version, at) => (
          <ListRow
            key={version.id}
            left={version.pinned ? <LuPin size={16} color={AMBER} /> : <span style={{ ...line, justifyContent: "center", width: "16px" }}><Dot color={version.newest ? GREEN : SUB} /></span>}
            title={`#${version.id.slice(-8)} · ${version.note || time(version.createdMs)}`}
            text={[version.note ? time(version.createdMs) : "", version.device, `${version.files} file`, size(version.size), version.newest ? "mới nhất" : ""].filter(Boolean).join(", ")}
            open={() => !working && inside(version, at)}
          />
        ))}
      </List>
      <Text size={12} color={SUB} wrap>
        Chỉ gồm file save. Cài đặt hình ảnh, âm thanh, phím bấm ở máy nào giữ ở máy đó.
      </Text>
    </Focusable>
  );
}
