import { ConfirmModal, showModal } from "@decky/ui";

import { change, entriesOf, loadPlay, loadSaves, state } from "./data";
import type { Whole } from "./data";
import { ask } from "./install";
import { deleteEntries } from "./play";
import { say } from "./shared";

/** Takes a game out of Steam and out of Game Hub. Its files and its save stay:
 * no file is deleted from here. */

const steam = () => (window as any).SteamClient;

async function forget(game: Whole): Promise<void> {
  if (game.shortcut) steam().Apps.RemoveShortcut(game.shortcut);
  const ids = entriesOf(game.title).map((entry) => entry.id);
  if (ids.length) await deleteEntries(ids).catch(() => undefined);
  if (game.steam) await ask("forget", { shop: "steam", objectId: String(game.steam) }).catch(() => undefined);
  change({ ...state.settings, deleted: [...(state.settings.deleted ?? []).filter((one) => one !== game.key), game.key] });
  await Promise.all([loadPlay(), loadSaves()]).catch(() => undefined);
}

export function removeGame(game: Whole, done: () => void): void {
  // Steam's own game: Steam deletes it
  if (game.steams && game.steam && !game.shortcut) {
    steam().Installs.OpenUninstallWizard([game.steam], true);
    return;
  }
  showModal(
    <ConfirmModal
      strTitle={`Xóa ${game.title}?`}
      strDescription="Game được gỡ khỏi Steam và thư viện, kèm giờ chơi trong Game Hub. File game và save được giữ nguyên. Để xóa file, dùng Công cụ, Quản lý file."
      strOKButtonText="Xóa"
      strCancelButtonText="Hủy"
      bDestructiveWarning
      onOK={async () => {
        await forget(game);
        say(game.title, "Đã xóa khỏi Game Hub và Steam.");
        done();
      }}
    />,
  );
}
