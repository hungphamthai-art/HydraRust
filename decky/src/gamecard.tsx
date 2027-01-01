import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { LuCheckCircle2, LuCircleDashed, LuClock, LuCloud, LuGamepad2, LuMonitorUp, LuPackage, LuTrophy } from "react-icons/lu";

import { callable } from "./calls";
import { loadGraphics, loadSupport, loadTrophies, state, games, playedMs, useData } from "./data";
import type { Whole } from "./data";
import { isNow } from "./parts";
import { profileOf, saveShort } from "./modern";
import { long } from "./play";
import type { Settings } from "./play";
import { ago } from "./shared";
import { MarkSign, cupsOf, trackOf } from "./support";

/** What Steam's own page of a game shows of Game Hub: how its save is, its
 * achievements and what is left of them, frame generation and its runtimes.
 * Which device it was played on isn't told here. */

const installedOf = callable<[app: number, program: string], { good?: number; other?: boolean }>("game_runtimes");
const GREEN = "#7ee2a8";
const DIM = "#a9b0bc";

interface More {
  proton?: string;
  runtimes?: number;
  /** OptiScaler lies beside the game, put there by something else. */
  other?: boolean;
}
export interface Fact {
  name: "save" | "cups" | "graphics" | "runtime";
  label: string;
  value: string;
  color?: string;
  /** The sign at the end of the line: how far it is known to work. */
  mark?: ReactNode;
  part?: number;
}
/** "proton-cachyos-11.0-20261005-slr-x86_64" is no name to read. */
export const protonOf = (name = "") => {
  const cachy = /^proton-cachyos-([\d.]+)/i.exec(name);
  return cachy ? `CachyOS ${cachy[1]}` : name || undefined;
};
/** Pure, so that it can be checked: one line for each, never two. */
export function factsOf(game: Whole, more: More, wanted: Settings, app = 0): Fact[] {
  const save = saveShort(game);
  const own = game.trophies;
  const track = trackOf(game, state.support, state.filed[String(game.shortcut ?? app)]);
  const profile = state.graphics[String(app)] ?? profileOf(game);
  const on = profile && profile.status !== "off";
  const at = game.save?.localFiles ? game.save.localModifiedMs : 0;
  const fine = save.color === GREEN || save.text === "Đã sao lưu";
  const list: Fact[] = [
    { name: "save", label: "Save", value: fine && at ? ago(at).replace(" trước", "") : save.text, color: fine ? undefined : save.color === DIM ? DIM : save.color, mark: fine ? <LuCheckCircle2 color={GREEN} /> : undefined },
    { name: "cups", label: "Cúp", value: cupsOf(game, track, state.filed[String(game.shortcut ?? app)]), color: own ? undefined : DIM, part: own?.complete ? own.unlocked / Math.max(1, own.total) : undefined, mark: <MarkSign track={track} size={15} /> },
    {
      name: "graphics",
      label: "Frame Gen",
      value: !on ? (more.other ? "OptiScaler" : "Tắt") : profile.fg === "mako" ? "MAKO ×2" : profile.multiplier > 1 ? `×${profile.multiplier}${profile.sr === "native" ? "" : ` · ${{ fsr4: "FSR 4.1", fsr3: "FSR 3.1", xess: "XeSS" }[profile.sr]}`}` : { native: "Tắt", fsr4: "FSR 4.1", fsr3: "FSR 3.1", xess: "XeSS" }[profile.sr],
      color: on || more.other ? undefined : DIM,
      mark: on ? profile.status === "active-verified" ? <LuCheckCircle2 color={GREEN} /> : <LuCircleDashed color="#8fc7ff" /> : undefined,
    },
    { name: "runtime", label: "Proton", value: protonOf(more.proton) ?? "Mặc định", color: more.proton ? undefined : DIM },
  ];
  const off: Record<Fact["name"], boolean> = { save: wanted.save === false, cups: wanted.today === false, graphics: wanted.last === false, runtime: wanted.last === false };
  return list.filter((one) => !off[one.name]);
}

const ICONS: Record<Fact["name"], ReactNode> = { save: <LuCloud />, cups: <LuTrophy />, graphics: <LuMonitorUp />, runtime: <LuPackage /> };

export function gameOf(id: number, title = ""): Whole | undefined {
  const same = title.trim().toLowerCase();
  const all = games();
  return all.find((one) => (one.shortcut !== undefined && one.shortcut >>> 0 === id) || one.steams?.appid === id) ?? (same ? all.find((one) => one.title.trim().toLowerCase() === same) : undefined);
}

export function GameCard({ app, title, small, settings }: { app: number; title: string; small: boolean; settings: Settings }) {
  useData();
  const [more, setMore] = useState<More>({});
  useEffect(() => {
    let gone = false;
    setMore({});
    void loadGraphics();
    void loadTrophies();
    void loadSupport();
    const found = (window as any).appDetailsStore?.GetAppDetails?.(app);
    const proton = found?.strCompatToolDisplayName || found?.strCompatToolName || "";
    const program = String(found?.strShortcutExe || found?.strInstallFolder || "").trim().replace(/^"|"$/g, "");
    installedOf(app, program).then((answer) => !gone && setMore({ proton, runtimes: answer?.good, other: answer?.other }), () => !gone && setMore({ proton }));
    return () => void (gone = true);
  }, [app]);
  const game = gameOf(app, title);
  if (!game) return null;
  const line = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;
  const row = { display: "flex", alignItems: "center", gap: "10px", minWidth: 0 } as const;
  const icon = { display: "flex", alignItems: "center", justifyContent: "center", width: "18px", height: "18px", flex: "none", fontSize: "17px" } as const;
  const now = isNow(game);
  return (
    <>
      <div style={{ ...row, height: small ? undefined : "34px" }}>
        <span style={{ ...icon, color: "#94b8fb" }}>{now ? <LuGamepad2 /> : <LuClock />}</span>
        <span style={{ ...line, flex: 1, fontSize: "16px", lineHeight: "22px", fontWeight: 700 }}>{playedMs(game) >= 60000 ? `Đã chơi ${long(playedMs(game))}` : "Chưa chơi"}</span>
        {now && <span style={{ flex: "none", fontSize: "11px", lineHeight: "18px", padding: "0 8px", borderRadius: "9px", color: "#0d1a14", background: GREEN, fontWeight: 700 }}>Đang chơi</span>}
      </div>
      {!small &&
        factsOf(game, more, settings, app).map((one) => (
          <div key={one.name} data-fact={one.name} style={{ ...row, position: "relative", height: "34px", borderTop: "1px solid #ffffff17" }}>
            <span style={{ ...icon, color: "#c3cad6" }}>{ICONS[one.name]}</span>
            <span style={{ flex: "none", fontSize: "13px", lineHeight: "18px", color: "#c3cad6" }}>{one.label}</span>
            <span style={{ ...line, flex: 1, textAlign: "right", fontSize: "13.5px", lineHeight: "18px", fontWeight: 700, color: one.color ?? "#fff" }}>{one.value}</span>
            <span style={{ ...icon, width: "16px", fontSize: "15px" }}>{one.mark}</span>
            {one.part !== undefined && (
              <span style={{ position: "absolute", left: "28px", right: 0, bottom: "2px", height: "2px", borderRadius: "1px", background: "#ffffff1f", overflow: "hidden" }}>
                <span style={{ display: "block", width: `${one.part * 100}%`, height: "100%", background: "#f0c25a" }} />
              </span>
            )}
          </div>
        ))}
    </>
  );
}
