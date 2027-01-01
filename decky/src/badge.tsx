import { afterPatch, appDetailsClasses, createReactTreePatcher, findInReactTree, useParams } from "@decky/ui";
import { routerHook } from "@decky/api";
import { Component, useEffect, useRef, useState } from "react";
import type { ReactNode } from "react";

import { useData } from "./data";
import { GameCard, gameOf } from "./gamecard";
import { FONT, giveLetters } from "./letters";
import { getSettings, useTimeline, watchers } from "./play";
import type { Settings } from "./play";
import { pageOf, readPage, steamTimeOf } from "./steamtime";

// ---- on a game's page in Steam

const shows = (settings: Settings | undefined, name: "show" | "today" | "last" | "save") =>
  settings?.[name] ?? true;

function Badge() {
  const { appid } = useParams<{ appid: string }>();
  const [settings, setSettings] = useState<Settings>();
  const { load } = useTimeline();
  const [off, setOff] = useState(false);
  useEffect(() => {
    const own = () => setOff(true);
    offs.add(own);
    return () => void offs.delete(own);
  }, []);
  const place = useRef<HTMLSpanElement & HTMLDivElement>(null);
  const id = toNumber(appid);
  const title = (window as any).appStore?.GetAppOverviewByAppID?.(id)?.display_name ?? "";
  useEffect(() => {
    getSettings().then(setSettings, () => undefined);
    watchers.add(setSettings);
    return () => {
      watchers.delete(setSettings);
    };
  }, []);
  useEffect(() => {
    if (id) steamTimeOf(id).then(load, () => undefined);
  }, [id, load]);
  useData();
  const game = gameOf(id, title);
  useEffect(() => {
    // Steam fills its page a while after it opens
    const timer = setTimeout(() => id && place.current && readPage(place.current.ownerDocument, id), 2500);
    return () => clearTimeout(timer);
  }, [id]);
  useEffect(() => giveLetters(place.current?.ownerDocument), [!!game]);
  if (off || !settings || !shows(settings, "show") || !game) return <span ref={place} />;
  const small = !!settings.compact;
  return (
    <div
      ref={place}
      className="gh-badge"
      style={{
        position: "absolute",
        top: "44px",
        [settings.left ? "left" : "right"]: "24px",
        zIndex: 5,
        width: small ? "auto" : "252px",
        boxSizing: "border-box",
        padding: small ? "7px 13px" : "5px 14px",
        borderRadius: "14px",
        background: "#101721e8",
        boxShadow: "0 6px 20px #0007",
        color: "#fff",
        pointerEvents: "none",
      }}
    >
      <style>{`.gh-badge, .gh-badge * { font-family: "${FONT}", "Motiva Sans", sans-serif !important; letter-spacing: normal; }`}</style>
      <GameCard app={id} title={title} small={small} settings={settings} />
    </div>
  );
}

/** Those that are drawn now; the plugin takes them off when it goes. */
const offs = new Set<() => void>();

const toNumber = (text: string) => parseInt(text, 10) || 0;

/** Whatever goes wrong in the badge, Steam's page stays. */
class Safe extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

const GAME_PAGE = "/library/app/:appid";

/** Adds the badge to a game's page; undone by what it returns. Steam's page
 * has no official place for it: when an update changes the page, the badge is
 * gone and nothing else. */
export function patchGamePage(): () => void {
  const patch = (tree: any) => {
    try {
      const route = findInReactTree(tree, (node: any) => node?.renderFunc);
      if (!route) return tree;
      const handler = createReactTreePatcher(
        [
          (node: any) => {
            const found = findInReactTree(node, (one: any) => one?.props?.children?.props?.overview)?.props
              ?.children;
            pageOf(found?.props?.overview, found?.props?.details);
            return found;
          },
        ],
        (_: unknown, page: any) => {
          try {
            const container = findInReactTree(
              page,
              (one: any) =>
                Array.isArray(one?.props?.children) &&
                one?.props?.className?.includes(appDetailsClasses.InnerContainer),
            );
            const children = container?.props?.children;
            if (Array.isArray(children) && !children.some((one: any) => one?.key === "gamehub-play")) {
              children.splice(
                1,
                0,
                <Safe key="gamehub-play">
                  <Badge />
                </Safe>,
              );
            }
          } catch (error) {
            console.warn("[Game Hub] badge", error);
          }
          return page;
        },
      );
      afterPatch(route, "renderFunc", handler);
    } catch (error) {
      console.warn("[Game Hub] game page", error);
    }
    return tree;
  };
  routerHook.addPatch(GAME_PAGE, patch);
  return () => {
    routerHook.removePatch(GAME_PAGE, patch);
    // Steam keeps the page it drew: the old one must not stand beside the next
    offs.forEach((off) => off());
    offs.clear();
  };
}
