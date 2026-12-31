import { toaster } from "@decky/api";
import { Navigation, QuickAccessTab } from "@decky/ui";
import { useState } from "react";
import { LuAlertTriangle, LuBell, LuCheck, LuCloud, LuTrophy } from "react-icons/lu";

import { state } from "./data";
import type { Popup } from "./data";
import { play } from "./sounds";

/** What Game Hub says over a game. Steam draws the frame; inside is the
 * game's cover, its name, and one line with the color of the news. Styles are
 * written out here: the popup is a page of its own without the menu's. */

const KINDS: Record<Popup["kind"], { color: string; icon: any }> = {
  save: { color: "#67c1f5", icon: LuCloud },
  done: { color: "#7fd35b", icon: LuCheck },
  warn: { color: "#ffb84d", icon: LuAlertTriangle },
  trophy: { color: "#ffd257", icon: LuTrophy },
};
const cover = (steam: number) =>
  `https://shared.steamstatic.com/store_item_assets/steam/apps/${steam}/library_600x900.jpg`;

function Picture({ popup }: { popup: Popup }) {
  const { color, icon: Icon } = KINDS[popup.kind] ?? { color: "#c3c9d6", icon: LuBell };
  const address = popup.icon || (popup.steam ? cover(popup.steam) : "");
  const [broken, setBroken] = useState(false);
  const plain = !address || broken;
  return (
    <div style={{ position: "relative", width: "100%", height: "100%", minWidth: "44px", minHeight: "44px" }}>
      {plain ? (
        <div
          style={{
            position: "absolute",
            inset: 0,
            borderRadius: "8px",
            background: `${color}26`,
            color,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: "22px",
          }}
        >
          <Icon />
        </div>
      ) : (
        <>
          <img
            src={address}
            onError={() => setBroken(true)}
            style={{
              position: "absolute",
              inset: 0,
              width: "100%",
              height: "100%",
              objectFit: "cover",
              borderRadius: "8px",
              boxShadow: popup.kind === "trophy" ? `0 0 0 2px ${color}` : "none",
            }}
          />
          <div
            style={{
              position: "absolute",
              right: "-4px",
              bottom: "-4px",
              width: "18px",
              height: "18px",
              borderRadius: "50%",
              background: color,
              color: "#10151c",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              fontSize: "11px",
              boxShadow: "0 0 0 2px #1b2028",
            }}
          >
            <Icon />
          </div>
        </>
      )}
    </div>
  );
}

const one = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;

export function toast(popup: Popup): void {
  const { color } = KINDS[popup.kind] ?? { color: "#c3c9d6" };
  if (popup.kind === "trophy") play(undefined, popup.rare);
  toaster.toast({
    title: <div style={{ ...one, fontWeight: 700 }}>{popup.title}</div>,
    body: (
      <div style={{ minWidth: 0 }}>
        <div style={{ ...one, color, fontWeight: 600 }}>{popup.text}</div>
        {popup.more && <div style={{ ...one, opacity: 0.7, fontSize: "0.88em" }}>{popup.more}</div>}
      </div>
    ),
    logo: <Picture popup={popup} />,
    duration: (state.settings.popupSeconds ?? 4) * 1000 + (popup.kind === "warn" ? 2000 : 0),
    // an achievement has its own
    playSound: popup.kind === "warn",
    onClick: () => Navigation.OpenQuickAccessMenu(QuickAccessTab.Decky),
  });
}
