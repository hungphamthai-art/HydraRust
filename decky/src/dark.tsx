import { Focusable, ModalRoot, Navigation, showModal } from "@decky/ui";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { addEventListener, removeEventListener } from "@decky/api";
import { callable } from "./calls";
import { isOver, loadDownloads, state } from "./data";
import { note } from "./recorder";
import { say } from "./shared";

/** The screen off while the device goes on loading: black over everything,
 * the light at nothing, and the device kept from sleeping. Any button or a
 * touch brings it back. */

const rest = callable<[dark: boolean, awake?: boolean], { panel?: boolean; light?: boolean; awake?: boolean; heard?: number }>("screen_rest");
const loaded = callable<[], unknown>("screen_loaded");
const busy = () => state.downloads.some((one) => one && !isOver(one) && one.step !== "paused");

const TRIED = "gamehub-dark-tried";
const first = () => {
  try {
    return !localStorage.getItem(TRIED);
  } catch {
    return false;
  }
};
/** Nothing loads, waits, is unpacked or is played. */
const still = () => !busy() && !state.playing;

function Black({ closeModal }: { closeModal?: () => void }) {
  const trying = useRef(first());
  const [told, setTold] = useState(trying.current ? "Lần đầu: màn hình tắt thử 15 giây rồi tự mở lại." : "Đang tắt màn hình. Bấm nút bất kỳ để mở lại.");
  const since = useRef(Date.now());
  const gone = useRef(false);
  const own = useRef<HTMLDivElement>(null);
  const [body, setBody] = useState<HTMLElement>();
  // Steam moves its windows about when they open: the black lies on the page
  // itself, whatever they do
  useLayoutEffect(() => setBody(own.current?.ownerDocument.body), []);
  const wake = () => {
    // the press that opened this isn't the one that closes it
    if (gone.current || Date.now() - since.current < 1200) return;
    gone.current = true;
    closeModal?.();
  };
  useEffect(() => {
    let alive = true;
    const timers: ReturnType<typeof setTimeout>[] = [];
    // time to read it, then all is black
    timers.push(setTimeout(() => {
      if (!alive) return;
      rest(true, busy()).then((answer) => {
        if (!alive) return void rest(false);
        note("screen off", answer);
        const words = [
          answer?.panel === false ? "Máy này chỉ giảm được độ sáng, không tắt hẳn được đèn." : "",
          answer?.awake === false && busy() ? "Máy không cho chặn ngủ. Hãy tắt tự ngủ trong Steam, mục Hiển thị." : "",
        ];
        setTold(words.filter(Boolean).join(" "));
        timers.push(setTimeout(() => alive && setTold(""), 6000));
        if (trying.current) timers.push(setTimeout(() => {
          try {
            localStorage.setItem(TRIED, "1");
          } catch {
            // it is tried again next time
          }
          since.current = 0;
          wake();
          say("Màn hình", "Đã mở lại. Nếu đèn có tắt thì lần sau sẽ tắt cho tới khi bạn bấm nút.");
        }, 15_000));
      }, () => setTold(""));
    }, 2200));
    // the backend hears the buttons itself, and the power button asks Steam
    // to sleep: both mean that the user is back
    const heard = addEventListener("screen_woke", () => {
      since.current = 0;
      wake();
    });
    let asked: { unregister?: () => void } | undefined;
    try {
      asked = (window as any).SteamClient?.System?.RegisterForOnSuspendRequest?.(() => wake());
    } catch {
      // another Steam
    }
    let over = false;
    const look = setInterval(async () => {
      await loadDownloads();
      if (alive && !over && !busy()) {
        over = true;
        void loaded().catch(() => undefined);
        // a minute later it still holds: one may have been tried again
        if (state.settings.sleepAfter) timers.push(setTimeout(async () => {
          await loadDownloads();
          if (!alive || !still()) return void (over = false);
          note("sleep after loading", {});
          since.current = 0;
          wake();
          setTimeout(() => (window as any).SteamClient?.System?.SuspendPC?.(), 1500);
        }, 60_000));
      }
    }, 15_000);
    return () => {
      alive = false;
      timers.forEach(clearTimeout);
      clearInterval(look);
      removeEventListener("screen_woke", heard);
      asked?.unregister?.();
      rest(false).then((answer) => answer?.light === false && say("Màn hình", "Chưa trả lại được độ sáng. Chỉnh bằng thanh độ sáng của Steam."), () => undefined);
    };
  }, []);
  const black = (
    <div
      className="gh-black"
      onClick={wake}
      onTouchStart={wake}
      style={{ position: "fixed", inset: 0, zIndex: 2147483000, background: "#000", display: "flex", alignItems: "center", justifyContent: "center", cursor: "none" }}
    >
      <span style={{ color: "#8a8f99", fontSize: "16px", lineHeight: "24px", padding: "0 40px", textAlign: "center" }}>{told}</span>
    </div>
  );
  const portal = (window as any).SP_REACTDOM?.createPortal;
  return (
    <ModalRoot closeModal={wake} bDisableBackgroundDismiss bHideCloseIcon>
      <Focusable
        autoFocus
        {...({ onButtonDown: wake, onGamepadDirection: wake } as object)}
        onActivate={wake}
        onCancel={wake}
        style={{ minHeight: "40px" }}
      >
        <div ref={own}>{body && typeof portal === "function" ? portal(black, body) : black}</div>
      </Focusable>
    </ModalRoot>
  );
}

export function screenOff() {
  showModal(<Black />);
  Navigation.CloseSideMenus?.();
}
