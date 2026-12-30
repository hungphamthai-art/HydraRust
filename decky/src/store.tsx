import { Navigation } from "@decky/ui";
import { addEventListener, callable, removeEventListener } from "@decky/api";
import { useCallback, useEffect, useState } from "react";
import { LuDownload, LuPlus } from "react-icons/lu";

import { STORE_NAME } from "./data";
import { Art, Button, Card, Empty, GREEN, Head, List, ListRow, Meter, SUB, Text, shortcutOf } from "./kit";
import { say, size } from "./shared";

/**
 * Game Hub's own app, for Gaming Mode: it is downloaded here, put into Steam,
 * and started from here with its controller interface. Which sources it
 * searches is up to the user, in its settings.
 */

interface Installed {
  shop: string;
  objectId: string;
  title: string;
}
interface State {
  path: string;
  /** "" when it isn't here. */
  version: string;
  newer: string;
  busy: boolean;
  games: Installed[];
}
type Pictures = Partial<Record<"tall" | "hero" | "logo" | "wide", [data: string, kind: "jpg" | "png"]>>;

const getState = callable<[], State>("store");
const download = callable<[], { path?: string; error?: string }>("get_store");
const getArt = callable<[steam: number], Pictures>("art");

// Steam's numbers of the four pictures
const KINDS = { tall: 0, hero: 1, logo: 2, wide: 3 } as const;
const quoted = (path: string) => `"${path}"`;
const folder = (path: string) => path.slice(0, path.lastIndexOf("/"));

/** Puts a program into Steam, or finds it there; its number. */
async function shortcut(name: string, program: string, options: string): Promise<number> {
  const { Apps } = (window as any).SteamClient;
  let id = shortcutOf(name);
  if (!id) {
    id = (await Apps.AddShortcut(name, program, folder(program), options)) as number;
    // Steam names it after the file at first, and takes a moment
    await new Promise((done) => setTimeout(done, 700));
    Apps.SetShortcutName(id, name);
  }
  Apps.SetShortcutExe(id, quoted(program));
  Apps.SetShortcutStartDir(id, quoted(folder(program)));
  if (Apps.SetShortcutLaunchOptions) Apps.SetShortcutLaunchOptions(id, options);
  else Apps.SetAppLaunchOptions(id, options);
  return id;
}

async function addPictures(id: number, steam: number): Promise<void> {
  const pictures = await getArt(steam).catch(() => ({}) as Pictures);
  for (const [name, kind] of Object.entries(KINDS)) {
    const picture = pictures[name as keyof typeof KINDS];
    if (!picture) continue;
    await (window as any).SteamClient.Apps.SetCustomArtworkForApp(id, picture[0], picture[1], kind).catch(() => undefined);
  }
}

/** Steam's long number of a shortcut. */
const gameId = (id: number) => ((BigInt(id >>> 0) << 32n) | 0x02000000n).toString();

/** `whole`: the app as on a PC, for touch and the pad's mouse. */
async function start(path: string, whole = false): Promise<void> {
  try {
    const id = await shortcut(STORE_NAME, path, `--deck --x11 --locale vi${whole ? "" : " --big-picture"}`);
    // Steam takes a moment to know the new options
    await new Promise((done) => setTimeout(done, 400));
    Navigation.CloseSideMenus();
    (window as any).SteamClient.Apps.RunGame(gameId(id), "", -1, 100);
  } catch (error) {
    say(STORE_NAME, `Không mở được: ${error}`);
  }
}

/** The app starts the game: it knows with which Proton and in which prefix. */
const runLink = (game: Installed) =>
  `hydralauncher://run?shop=${encodeURIComponent(game.shop)}&objectId=${encodeURIComponent(game.objectId)}`;

export function Store() {
  const [state, setState] = useState<State>();
  const [part, setPart] = useState<{ done: number; total: number }>();
  const [adding, setAdding] = useState("");
  const load = useCallback(async () => {
    setState(await getState().catch(() => undefined));
  }, []);
  useEffect(() => {
    load();
    const listener = addEventListener<[{ done: number; total: number }]>("store", setPart);
    return () => {
      removeEventListener("store", listener);
    };
  }, [load]);
  if (!state) return <Empty>Đang xem</Empty>;

  const get = async () => {
    setPart({ done: 0, total: 0 });
    const answer = await download().catch((error) => ({ error: String(error) }));
    setPart(undefined);
    if (answer.error) {
      const why = answer.error.replace(/^offline: /, "");
      say("Tải game", why === "damaged" ? "File tải về bị hỏng, bấm lại để tải lại." : `Chưa tải xong: ${why}. Bấm lại để tải tiếp.`);
    }
    await load();
  };
  const add = async (game: Installed) => {
    setAdding(game.objectId);
    try {
      const id = await shortcut(game.title, state.path, runLink(game));
      if (game.shop === "steam") await addPictures(id, Number(game.objectId));
      say(game.title, "Đã thêm vào Steam.");
    } catch (error) {
      say(game.title, `Không thêm được vào Steam: ${error}`);
    }
    setAdding("");
  };
  const waiting = state.games.filter((game) => !shortcutOf(game.title));
  const loading = part || state.busy;
  return (
    <>
      {loading && (
        <Card>
          <Text bold>Đang tải app</Text>
          <Text size={11} color={SUB}>
            {part?.total ? `${size(part.done)} trên ${size(part.total)}` : "Đang nối tới máy chủ"}
          </Text>
          <div style={{ height: "7px" }} />
          <Meter part={part?.total ? part.done / part.total : 0} />
        </Card>
      )}
      {!state.version && !loading && (
        <>
          <Card>
            <Text size={14} bold wrap>
              Tìm, tải và cài game ngay ở đây
            </Text>
            <Text size={12} color={SUB} wrap>
              Dùng chính app Game Hub bên Windows, bản điều khiển bằng tay cầm. Cần tải một lần, khoảng 230 MB, không phải qua
              Desktop.
            </Text>
          </Card>
          <Button main icon={<LuDownload />} open={get}>
            Cài phần tải game
          </Button>
        </>
      )}
      {!!state.version && (
        <>
          <Button main icon={<LuDownload />} open={() => start(state.path)}>
            Mở kho game (tay cầm)
          </Button>
          <Button open={() => start(state.path, true)}>Mở app đầy đủ như PC</Button>
          <Text size={11} color={SUB} wrap>
            Lần đầu: trên PC mở Game Hub, trang Save game, bấm Chuyển Hydra sang máy khác. Mở app ở đây là có sẵn nguồn tải, thư
            viện và Real-Debrid. Tải xong app tự giải nén rồi mở trình cài; cài xong thì file cài tự xóa.
          </Text>
          {state.newer && !loading && <Button open={get}>Cập nhật app lên {state.newer}</Button>}
        </>
      )}
      {waiting.length > 0 && (
        <>
          <Head right={waiting.length}>Đã cài, chưa có trong Steam</Head>
          <List>
            {waiting.map((game) => (
              <ListRow
                key={`${game.shop}/${game.objectId}`}
                left={
                  <Art
                    title={game.title}
                    steam={game.shop === "steam" ? Number(game.objectId) : null}
                    shape="small"
                    style={{ width: "58px", height: "34px", borderRadius: "6px" }}
                  />
                }
                title={game.title}
                text={adding === game.objectId ? "Đang thêm" : "Bấm để thêm vào Steam"}
                right={<LuPlus color={GREEN} style={{ flex: "none" }} />}
                open={() => !adding && add(game)}
              />
            ))}
          </List>
        </>
      )}
      <Text size={11} color={SUB}>
        {state.version ? `App bản ${state.version}` : ""}
      </Text>
    </>
  );
}
