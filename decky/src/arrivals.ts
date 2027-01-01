import { addEventListener, removeEventListener } from "@decky/api";

import { isOver, loadDownloads, state, tellNow } from "./data";
import type { Popup } from "./data";
import { news } from "./arriving";
import type { Told } from "./arriving";

/** A download is told of three times: when it begins, half way, and when it
 * is there. Not each percent, and never what was there at the start. */

export function startArrivals(): () => void {
  const told: Told = new Map();
  let first = true;
  let busy = false;
  const look = async () => {
    if (busy) return;
    busy = true;
    await loadDownloads().catch(() => undefined);
    busy = false;
    const list = (state.downloads ?? []).filter((one) => one && one.objectId);
    const keyed = new Map(list.map((one) => [`${one.shop}/${one.objectId}`, one]));
    for (const { key, stage } of news(told, [...keyed].map(([key, one]) => ({ key, step: one.step, part: one.part ?? 0 })), first)) {
      const one = keyed.get(key)!;
      const words: Partial<Popup> = stage === 3 ? { text: "Đã tải xong", more: "Mở Tải xuống để cài đặt", sort: "install" } : stage === 2 ? { text: "Đã tải được một nửa", more: `${Math.floor((one.part ?? 0) * 100)}%`, sort: "download" } : { text: "Đang tải", more: "Bắt đầu tải xuống", sort: "download" };
      tellNow({ kind: "done", title: one.title, text: "", game: one.title, steam: one.shop === "steam" ? Number(one.objectId) : null, ...words });
    }
    first = false;
  };
  const heard = addEventListener<[{ event: string }]>("store", ({ event }) => void (event !== "ready" && look()));
  const begin = setTimeout(look, 9000);
  const timer = setInterval(() => (state.downloads ?? []).some((one) => one && !isOver(one)) && void look(), 20000);
  return () => {
    clearTimeout(begin);
    clearInterval(timer);
    removeEventListener("store", heard);
  };
}
