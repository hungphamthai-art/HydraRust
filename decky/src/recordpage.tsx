import { useEffect, useReducer } from "react";
import { LuAlertTriangle, LuCheck, LuCircleDot, LuPlay, LuRuler, LuSquare, LuX } from "react-icons/lu";

import { Box, DIM, FINE, Icon, Item, Pill, T, WARN } from "./panel";
import { onRecording, recording, setPictures, startRecording, stopRecording } from "./recorder";
import { frontOf } from "./steamtime";
import { state } from "./data";
import type { Whole } from "./data";
import { testable } from "./parts";

/** Draws again with every fault, and every second while it goes on. */
export function useRecording() {
  const [, again] = useReducer((count: number) => count + 1, 0);
  useEffect(() => onRecording(again), []);
  useEffect(() => {
    const timer = setInterval(() => recording.on && again(), 1000);
    return () => clearInterval(timer);
  }, []);
  return recording;
}
const clock = (ms: number) => `${Math.floor(ms / 60000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;
/** What of the settings changes how things look; not the user's own words. */
export const looks = () => {
  const { look, classic, left, compact, libraryLayout, popupSeconds, graphics, quiet, tellOpen, tellSave, tellTrophy } = state.settings;
  return { settings: { look: look && { ...look, wall: look.wall ? "own" : undefined }, classic, left, compact, libraryLayout, popupSeconds, graphics, quiet, tellOpen, tellSave, tellTrophy }, front: frontOf(), filed: state.filed };
};

let chosen = 0;
export function RecordPage({ tour }: { tour: (game?: Whole) => void }) {
  const now = useRecording();
  const [, again] = useReducer((count: number) => count + 1, 0);
  const shown = now.on ? now : now.end;
  const faults = shown?.faults ?? [];
  const checks = shown?.checks ?? [];
  const sending = now.busy === "send";
  const list = testable();
  const game = list[chosen % Math.max(1, list.length)];
  const bad = checks.filter((one) => !one.good).length;
  const tone = now.on ? "#ff8a8a" : now.end ? (now.end.good ? FINE : WARN) : undefined;
  const sum = `${checks.length ? `${checks.length - bad}/${checks.length} mục đạt, ` : ""}${faults.length} lỗi`;
  return (
    <>
      <Box style={{ height: "74px", justifyContent: "center", borderColor: tone }}>
        <T size={13.5} bold={700} color={tone}>
          {sending ? "Đang gửi" : now.on ? `${now.test ? "Đang test game" : "Đang ghi"} ${clock(Date.now() - now.startedMs)}, ${faults.length} lỗi` : now.end ? (now.end.good ? `Xong: ${sum}` : "Chưa gửi được") : "Tìm lỗi và gửi"}
        </T>
        <T size={11} color={DIM} lines={2}>
          {sending
            ? "Chờ một chút, đừng tắt máy"
            : now.test
              ? `Vào ${now.test.title}, lưu một lần rồi tự thoát game. App sẽ tự gửi.`
              : now.on
                ? "Cứ dùng bình thường, mở game cũng được. Xong quay lại đây bấm Dừng và gửi."
                : now.end
                  ? now.end.text
                  : "Test tự động, hoặc ghi lại lúc bạn dùng. Không cài hay xóa gì."}
        </T>
      </Box>
      {now.on ? (
        <Pill main first off={sending} icon={<LuSquare fill="currentColor" />} open={() => void stopRecording(looks())}>
          {sending ? "Đang gửi" : "Dừng và gửi"}
        </Pill>
      ) : (
        <Pill main first icon={<LuRuler />} open={() => tour()}>
          Test toàn bộ app
        </Pill>
      )}
      <Pill off={now.on || !game} icon={<LuPlay fill="currentColor" />} open={() => tour(game)}>
        Test cả lúc mở game
      </Pill>
      <Pill off={now.on} icon={<LuCircleDot />} open={() => startRecording()}>
        Ghi lại lúc tôi dùng
      </Pill>
      {shown &&
        checks.map((one) => (
          <Item key={one.name} high={42} left={<Icon color={one.good ? FINE : WARN}>{one.good ? <LuCheck /> : <LuX />}</Icon>} title={one.name} text={one.text} color={one.good ? undefined : WARN} />
        ))}
      {faults.map((one) => (
        <Item key={`${one.code}${one.page}`} high={42} left={<Icon color={WARN}><LuAlertTriangle /></Icon>} title={one.text} text={`${one.page}${one.times > 1 ? `, ${one.times} lần` : ""}`} color={WARN} />
      ))}
      <Item
        high={42}
        title="Game để test"
        text={game ? `${game.title}. Bấm để đổi` : "Chưa có game nào trong Steam"}
        open={() => {
          chosen++;
          again();
        }}
      />
      <Item
        high={42}
        title="Quay màn hình khi ghi"
        text={now.on ? (now.screen ? "Đang quay cả màn hình, không tiếng" : now.screen === false && now.pictures ? "Chỉ quay được bảng và thông báo" : now.pictures ? "Đang mở máy quay" : "Đang tắt") : "Bảng, thông báo và cả màn hình"}
        open={() => !now.on && setPictures(!recording.pictures)}
        right={
          <span style={{ width: "32px", height: "18px", borderRadius: "9px", background: now.pictures ? FINE : "#4a5262", position: "relative", flex: "none" }}>
            <span style={{ position: "absolute", top: "2px", left: now.pictures ? "16px" : "2px", width: "14px", height: "14px", borderRadius: "7px", background: now.pictures ? "#0a0b12" : "#fff" }} />
          </span>
        }
      />
      <T size={10.5} color={DIM} lines={7}>
        File ghi nút đã bấm, tên game, vị trí khung, lỗi và log đồ họa. Không có nội dung save hay mật khẩu. Video quay những gì hiện trên màn hình, nên đừng mở tin nhắn riêng khi đang ghi. Báo cáo lên Drive của bạn, video chỉ nằm ở Downloads.
      </T>
    </>
  );
}
