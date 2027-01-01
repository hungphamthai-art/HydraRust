import { useEffect, useState } from "react";
import { LuActivity } from "react-icons/lu";

import { callable } from "./calls";
import { Box, DIM, Icon, Item, T } from "./panel";
import { size } from "./shared";

/** What the device's sensors say, beside a download. Read only while it is on
 * the screen; what a sensor doesn't say is a dash, and never a 0. */
type Numbers = Record<string, number | string | null | undefined> & { atMs: number };
const getNumbers = callable<[], Numbers>("device_numbers");
let wide = false;

const said = (value: unknown, unit = "") => (typeof value === "number" ? `${Math.round(value * 10) / 10}${unit}` : "—");
const speed = (value: unknown) => (typeof value === "number" ? `${size(value)}/s` : "—");
const both = (used: unknown, total: unknown) => (typeof used === "number" ? `${size(used)}${typeof total === "number" ? ` / ${size(total)}` : ""}` : "—");

export function NumbersLine() {
  const [now, setNow] = useState<Numbers>();
  const [open, setOpen] = useState(wide);
  useEffect(() => {
    let gone = false;
    let timer: ReturnType<typeof setTimeout>;
    const look = async () => {
      const found = await getNumbers().catch(() => undefined);
      if (gone) return;
      setNow(found && typeof found.atMs === "number" ? found : undefined);
      timer = setTimeout(look, open ? 2000 : 4000);
    };
    void look();
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [open]);
  const pin = now?.batteryState === "Charging" ? "sạc" : now?.batteryState === "Discharging" ? "xả" : "";
  const rows: [string, string][] = now
    ? [
        ["Công suất APU", `${said(now.apuWatts, " W")}${typeof now.limitWatts === "number" && now.limitWatts > 0 ? `, giới hạn ${now.limitWatts} W` : ""}`],
        ["Pin", `${said(now.battery, "%")}${typeof now.batteryWatts === "number" && pin ? `, ${pin} ${said(now.batteryWatts, " W")}` : ""}`],
        ["CPU", `${said(now.cpuBusy, "%")} · ${said(now.cpuC, "°C")} · ${said(now.cpuMhz, " MHz")}`],
        ["GPU", `${said(now.gpuBusy, "%")} · ${said(now.gpuC, "°C")} · ${said(now.gpuMhz, " MHz")}`],
        ["RAM", both(now.ramUsed, now.ramTotal)],
        ["RAM cho GPU", `${both(now.vramUsed, now.vramTotal)}`],
        ["RAM chia sẻ GPU", both(now.sharedUsed, now.sharedTotal)],
        ["Mạng", `↓ ${speed(now.netDown)}  ↑ ${speed(now.netUp)}`],
        ["Ổ đĩa", `đọc ${speed(now.diskRead)}, ghi ${speed(now.diskWrite)}`],
        ["SSD", said(now.ssdC, "°C")],
        ["Quạt", said(now.fanRpm, " vòng/phút")],
      ]
    : [];
  return (
    <>
      <Item
        high={36}
        open={() => {
          wide = !open;
          setOpen(!open);
        }}
        left={<Icon color="#8fc7ff"><LuActivity /></Icon>}
        title={now ? `${said(now.apuWatts, " W")} · ${said(now.gpuC ?? now.cpuC, "°C")} · Pin ${said(now.battery, "%")}` : "Đang đọc cảm biến"}
        text={open ? "Bấm để thu gọn" : "Bấm để xem đủ thông số"}
      />
      {open && now && (
        <Box style={{ gap: "3px" }}>
          {rows.map(([name, value]) => (
            <div key={name} style={{ display: "flex", gap: "8px", height: "17px" }}>
              <T size={11} color={DIM} style={{ flex: "0 0 92px" }}>{name}</T>
              <T size={11} bold style={{ flex: 1, textAlign: "right" }}>{value}</T>
            </div>
          ))}
        </Box>
      )}
    </>
  );
}
