import { DialogButton, Focusable, ModalRoot, Spinner, staticClasses } from "@decky/ui";
import { callable } from "@decky/api";
import { useEffect, useState } from "react";

import { loadPlay, state } from "./data";
import { long } from "./play";
import { minor } from "./shared";
import { hoursAgain, hoursOf, plain } from "./steamtime";

type Row = ReturnType<typeof hoursOf>[number] & { file: number | null };
const check = callable<[shown: ReturnType<typeof hoursOf>], Row[]>("hours_check");

/** Where each game's hours come from: when Steam's are missing in Game Hub,
 * this says which place has them. */
export function HoursCheck({ closeModal }: { closeModal?: () => void }) {
  const [rows, setRows] = useState<Row[]>();
  const look = async () => {
    setRows(undefined);
    await hoursAgain().catch(() => undefined);
    await loadPlay();
    setRows(await check(hoursOf()).catch(() => []));
  };
  useEffect(() => {
    look();
  }, []);
  const time = (minutes: number | null) => (minutes ? long(minutes * 60000) : "không có");
  return (
    <ModalRoot closeModal={closeModal}>
      <div className={staticClasses.Title}>Kiểm tra giờ chơi</div>
      <div style={minor}>Vừa lấy lại giờ từ Steam. Nếu còn thiếu, chụp trang này gửi lại.</div>
      {!rows && <Spinner style={{ height: "2em" }} />}
      {rows && !rows.length && <div style={{ margin: "14px 0" }}>Steam không cho biết game nào được thêm bằng tay.</div>}
      <Focusable style={{ margin: "12px 0" }}>
        {(rows ?? []).map((row) => {
          const hub = state.timeline.summary?.games.find((game) => plain(game.title) === plain(row.title));
          return (
            <Focusable key={row.shortcut} onActivate={() => undefined} style={{ padding: "7px 0" }}>
              <div style={{ fontWeight: 700 }}>
                {row.title}: {hub ? long(hub.totalMs) : "chưa có trong Game Hub"}
              </div>
              <div style={minor}>
                Steam danh sách {time(row.list)}, trang game {time(row.page)}, file {time(row.file)}
              </div>
              {hub && (
                <div style={minor}>
                  {hub.devices.map((device) => `${device.name} ${long(device.playedMs)}`).join(", ")}
                </div>
              )}
            </Focusable>
          );
        })}
      </Focusable>
      <Focusable style={{ display: "flex", gap: "8px" }}>
        <DialogButton onClick={look}>Lấy lại</DialogButton>
        <DialogButton onClick={closeModal}>Đóng</DialogButton>
      </Focusable>
    </ModalRoot>
  );
}
