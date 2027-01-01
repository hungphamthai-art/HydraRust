// 1.4.3: what Steam's page keeps of a game is old until somebody asks again.
import assert from "node:assert/strict";
import { editOptions } from "../src/launchOptions.ts";
const steam = new Map([[3000000001, ""], [7, "A=1 %command%"]]);
const cache = new Map([[3000000001, { strLaunchOptions: "" }], [7, { strLaunchOptions: "A=1 %command%" }]]);
let slow = 0;
let open = 0;
globalThis.window = {
  appDetailsStore: { GetAppDetails: (id) => cache.get(id) }, // never brought up to date
  SteamClient: { Apps: {
    RegisterForAppDetails(id, tell) { open++; const now = { strLaunchOptions: steam.get(id) }; setTimeout(() => tell(now), 1); return { unregister() { open--; } }; },
    SetAppLaunchOptions(id, text) { setTimeout(() => steam.set(id, text), slow); },
    SetShortcutLaunchOptions(id, text) { setTimeout(() => steam.set(id, text), slow); },
  } },
};
const mine = 'WINEDLLOVERRIDES="dxgi=n,b" %command%';
let done = await editOptions(3000000001, (now) => (now === "" ? mine : undefined));
assert.deepEqual([done.ok, done.after], [true, mine], "an empty line of a shortcut");
slow = 2500; // Steam takes its time
done = await editOptions(7, () => "B=1 %command%");
assert.ok(done.ok, "and a slow Steam");
await new Promise((r) => setTimeout(r, 30));
assert.equal(open, 0, "nobody goes on listening");
console.log("1.4.3 launch option tests passed");
