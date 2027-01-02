import { addEventListener, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";

import { checkUpdate, downloadUpdate, say } from "./shared";
import type { Update } from "./shared";

// Decky Loader's own installer: it asks the user, checks the hash, and
// replaces the plugin
const INSTALL_AS_UPDATE = 2;
function installUpdate(update: Update, path: string): Promise<void> {
  const backend = (window as any).DeckyBackend;
  if (!backend?.call) return Promise.reject(new Error("no installer"));
  return backend.call(
    "utilities/install_plugin",
    `file://${path}`,
    "Game Hub",
    update.version,
    update.sha256,
    INSTALL_AS_UPDATE,
  );
}

/** Asked once an hour at most, not each time the page opens. */
let last: { at: number; update: Update } | undefined;

export function useUpdate() {
  const [update, setUpdate] = useState<Update | undefined>(last?.update);
  /** 0 to 1 while the new version comes down. */
  const [part, setPart] = useState<number>();
  useEffect(() => {
    const listener = addEventListener<[{ done: number; total: number }]>("updating", ({ done, total }) =>
      setPart(total ? done / total : 0),
    );
    return () => removeEventListener("updating", listener);
  }, []);
  const check = useCallback(async () => {
    setUpdate(undefined);
    const found = await checkUpdate().catch((error) => ({ error: String(error) }) as Update);
    if (!found.error) last = { at: Date.now(), update: found };
    setUpdate(found);
  }, []);
  useEffect(() => {
    if (!last || Date.now() - last.at > 3600000) check();
  }, [check]);
  const press = async () => {
    if (!update?.newer) return check();
    if (part !== undefined) return undefined;
    setPart(0);
    const answer = await downloadUpdate().catch((error) => ({ error: String(error), path: undefined }));
    setPart(undefined);
    if (!answer.path) return say("Game Hub", answer.error?.startsWith("offline")?"Mất kết nối. Bấm lại để tải tiếp.":answer.error||"Chưa tải xong bản mới.");
    try {
      await installUpdate(("feed" in answer && answer.feed)||update, answer.path);
    } catch {
      say("Game Hub", "Không mở được trình cài của Decky. Hãy cài lại từ file zip.");
    }
    return undefined;
  };
  return { update, press, part };
}
export type Updating = ReturnType<typeof useUpdate>;
