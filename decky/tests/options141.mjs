// Launch options: one writer after the other, and nothing written blindly.
import assert from "node:assert/strict";
import { editOptions, isShortcut, readOptions } from "../src/launchOptions.ts";

const store = new Map([[10, "A=1 %command%"], [3000000001, "-x"]]);
let calls = [];
let deaf = false;
let loaded = true;
const answer = (id) => (loaded && store.has(id) ? { strLaunchOptions: store.get(id) } : undefined);
globalThis.window = {
  appDetailsStore: { GetAppDetails: answer },
  SteamClient: { Apps: {
    RegisterForAppDetails(id, tell) { const now = answer(id); if (now) setTimeout(() => tell(now), 1); return { unregister() {} }; },
    SetAppLaunchOptions(id, text) { calls.push(["app", id]); if (!deaf) store.set(id, text); },
    SetShortcutLaunchOptions(id, text) { calls.push(["short", id]); if (!deaf) store.set(id, text); },
  } },
};
assert.ok(isShortcut(3000000001) && !isShortcut(2358720));
// three at once: each sees what the one before left
const all = await Promise.all(["B", "C", "D"].map((name) => editOptions(10, (now) => `${name}=1 ${now}`)));
assert.equal(store.get(10), "D=1 C=1 B=1 A=1 %command%");
assert.ok(all.every((one) => one.ok));
assert.deepEqual([...new Set(calls.map(([kind]) => kind))], ["app"], "a game of Steam's own has one setter");
calls = [];
assert.ok((await editOptions(3000000001, () => "-y")).ok);
assert.deepEqual(calls, [["short", 3000000001]], "and a shortcut its own");
assert.equal((await editOptions(10, () => undefined)).after, store.get(10));
// somebody's mistake doesn't stop the next one
await assert.rejects(editOptions(10, () => { throw new Error("x"); }));
assert.ok((await editOptions(10, () => "ok")).ok);
// Steam doesn't keep it: said, not believed
deaf = true;
const lost = await editOptions(10, () => "new");
assert.deepEqual([lost.ok, lost.why], [false, "not-kept"]);
deaf = false;
// Steam hasn't read it yet: that is not an empty line
loaded = false;
const real = setTimeout;
globalThis.setTimeout = (run, ms, ...more) => real(run, Math.min(ms, 5), ...more);
assert.equal(await readOptions(10), undefined);
calls = [];
const none = await editOptions(10, () => "over it");
assert.deepEqual([none.ok, none.why, calls.length], [false, "unknown", 0]);
console.log("1.4.1 launch option tests passed");
