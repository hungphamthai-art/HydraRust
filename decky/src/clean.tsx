import {
  ConfirmModal,
  DialogButton,
  Focusable,
  ModalRoot,
  Spinner,
  ToggleField,
  showModal,
  staticClasses,
} from "@decky/ui";
import { useCallback, useEffect, useState } from "react";

import { AMBER, Bar, GREEN, GREY, ago, deleteJunk, explain, listJunk, minor, row, say, size } from "./shared";
import type { Junk } from "./shared";

const KINDS: Record<Junk["kind"], string> = {
  prefix: "Compatdata",
  shaders: "Shader cache",
  kept: "File giữ lại từ lần dọn trước",
};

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

/** Ticked from the start: made again by itself, or empty of anything else. */
const isPlain = (junk: Junk) =>
  junk.kind === "shaders" || (junk.kind === "prefix" && !junk.programs.length && !junk.recent);

function describe(junk: Junk): string {
  const parts = [KINDS[junk.kind], `số ${junk.id}`, `dùng ${ago(junk.modifiedMs)}`];
  if (junk.programs.length) parts.push(`CÓ GAME CÀI BÊN TRONG: ${junk.programs.join(", ")}`);
  if (junk.recent) parts.push("vừa dùng hôm nay");
  return parts.join(", ");
}

export function CleanModal({ closeModal }: { closeModal?: () => void }) {
  const [list, setList] = useState<Junk[]>();
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [problem, setProblem] = useState("");
  const [working, setWorking] = useState(false);
  const load = useCallback(async () => {
    setList(undefined);
    const answer = await listJunk(shortcutsInUse()).catch((error) => ({ error: String(error), junk: undefined }));
    setProblem(answer.error ? explain(answer.error) : "");
    const junk = answer.junk ?? [];
    setList(junk);
    setPicked(new Set(junk.filter(isPlain).map((one) => one.path)));
  }, []);
  useEffect(() => {
    load();
  }, [load]);

  const chosen = (list ?? []).filter((junk) => picked.has(junk.path));
  const total = chosen.reduce((sum, junk) => sum + junk.size, 0);
  const programs = chosen.flatMap((junk) => junk.programs);
  const clean = async () => {
    setWorking(true);
    const answer = await deleteJunk(
      chosen.map((junk) => junk.path),
      shortcutsInUse(),
    ).catch((error) => ({ error: String(error), freed: 0, failed: [] as [string, string][] }));
    setWorking(false);
    if (answer.error) say("Dọn dẹp", explain(answer.error));
    else say("Dọn dẹp", `Đã giải phóng ${size(answer.freed ?? 0)}.`);
    const failed = answer.failed ?? [];
    await load();
    if (failed.length) setProblem(failed.map(([id, why]) => `${id}: ${explain(why)}`).join(" · "));
  };
  const ask = () =>
    showModal(
      <ConfirmModal
        strTitle={`Xóa ${chosen.length} mục, ${size(total)}?`}
        strDescription={`Không hoàn tác được. Save bên trong được đưa lên Drive trước, file cá nhân được chép ra chỗ riêng.${
          programs.length ? ` Game cài bên trong cũng mất: ${programs.join(", ")}.` : ""
        }`}
        strOKButtonText="Xóa"
        strCancelButtonText="Hủy"
        bDestructiveWarning
        onOK={clean}
      />,
    );

  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>Dọn dẹp máy</div>
      <div style={minor}>
        Chỉ hiện thứ không game hay shortcut nào còn dùng. Muốn dọn bản trùng của một game, gỡ shortcut thừa khỏi Steam
        trước.
      </div>
      {problem && <div style={{ color: AMBER, margin: "8px 0" }}>{problem}</div>}
      {(!list || working) && (
        <div style={{ margin: "16px 0" }}>
          <div style={{ ...row, marginBottom: "8px" }}>
            <Spinner style={{ height: "1.5em" }} />
            {working ? "Đang lưu save rồi xóa, đừng tắt máy…" : "Đang đo dung lượng, có thể mất một phút…"}
          </div>
          <Bar color={GREEN} />
        </div>
      )}
      {list && !working && (
        <>
          {!list.length && !problem && <div style={{ margin: "16px 0" }}>Máy sạch rồi, không có gì thừa.</div>}
          <Focusable>
            {list.map((junk) => (
              <ToggleField
                key={junk.path}
                label={
                  <span style={{ display: "flex", justifyContent: "space-between", gap: "12px" }}>
                    <span>{junk.title || "Không rõ game"}</span>
                    <span style={{ color: junk.size > 1024 ** 3 ? AMBER : GREY }}>{size(junk.size)}</span>
                  </span>
                }
                description={describe(junk)}
                checked={picked.has(junk.path)}
                onChange={(on) => {
                  const next = new Set(picked);
                  if (on) next.add(junk.path);
                  else next.delete(junk.path);
                  setPicked(next);
                }}
              />
            ))}
          </Focusable>
          <Focusable style={{ display: "flex", gap: "8px", marginTop: "16px" }}>
            <DialogButton disabled={!chosen.length} onClick={ask}>
              Xóa {chosen.length} mục, {size(total)}
            </DialogButton>
            <DialogButton onClick={() => setPicked(new Set())}>Bỏ tick hết</DialogButton>
            <DialogButton onClick={closeModal}>Đóng</DialogButton>
          </Focusable>
        </>
      )}
    </ModalRoot>
  );
}
