import { DialogButton } from "@decky/ui";
import { useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";

/** What a press does right away, whatever comes of it: the button gives way at
 * once, and turns for as long as the work it started goes on. */

const isWork = (one: unknown): one is Promise<unknown> => typeof (one as Promise<unknown> | undefined)?.then === "function";

export function useBusy(open?: () => unknown) {
  const [hit, setHit] = useState(false);
  const [since, setSince] = useState(0);
  const alive = useRef(true);
  const now = useRef(false);
  useEffect(() => {
    alive.current = true;
    return () => void (alive.current = false);
  }, []);
  useEffect(() => {
    if (!hit) return undefined;
    const timer = setTimeout(() => setHit(false), 180);
    return () => clearTimeout(timer);
  }, [hit]);
  const press = open
    ? () => {
        // twice in a row would do it twice
        if (now.current) return;
        setHit(true);
        const work = open();
        if (!isWork(work)) return;
        now.current = true;
        setSince(Date.now());
        const over = () => {
          now.current = false;
          if (alive.current) setSince(0);
        };
        work.then(over, over);
      }
    : undefined;
  return { press, hit, since };
}

/** Turns, and after a while says for how long already. */
export function Turning({ since }: { since: number }) {
  const [, again] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => again((n) => n + 1), 1000);
    return () => clearInterval(timer);
  }, []);
  const seconds = Math.floor((Date.now() - since) / 1000);
  return (
    <span className="gh-turning">
      <style>{"@keyframes gh-turning{to{transform:rotate(360deg)}}.gh-turning{display:inline-flex;align-items:center;gap:6px;flex:none;font-size:11px;line-height:14px;font-weight:600;white-space:nowrap}.gh-turning i{width:14px;height:14px;box-sizing:border-box;border-radius:50%;border:2px solid currentColor;border-right-color:transparent;animation:gh-turning .7s linear infinite}"}</style>
      <i />
      {seconds >= 2 && `${seconds} giây`}
    </span>
  );
}

/** Steam's own button, that says it was pressed. */
export function GoButton({ onClick, children, style, ...rest }: { onClick?: () => unknown; disabled?: boolean; style?: Record<string, unknown>; children?: ReactNode; [name: string]: unknown }) {
  const { press, hit, since } = useBusy(onClick);
  const working = since > 0;
  return (
    <DialogButton
      {...(rest as object)}
      onClick={press as never}
      style={{ ...style, transform: hit ? "scale(.97)" : undefined, transition: "transform .12s", ...(working ? { opacity: 1, boxShadow: "inset 0 0 0 2px #94b8fb", position: "relative" } : {}) } as never}
    >
      {working ? (
        <div style={{ display: "flex", alignItems: "center", gap: "10px" }}>
          <div style={{ flex: 1, minWidth: 0 }}>{children}</div>
          <Turning since={since} />
        </div>
      ) : (
        children
      )}
    </DialogButton>
  );
}

/** At the top of a window while something is done: seen wherever it was
 * scrolled to. */
export function Doing({ text = "Đang làm, chờ một chút" }: { text?: string }) {
  const [since] = useState(Date.now());
  return (
    <div className="gh-doing" style={{ position: "sticky", top: 0, zIndex: 9, display: "flex", alignItems: "center", gap: "10px", margin: "10px 0", padding: "10px 14px", borderRadius: "10px", background: "#24324d", border: "1px solid #94b8fb", color: "#fff", fontSize: "14px", lineHeight: "18px", fontWeight: 600 }}>
      <span style={{ flex: 1 }}>{text}</span>
      <Turning since={since} />
    </div>
  );
}
