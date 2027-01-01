// 1.8.0: whether a copy of a game writes its achievements, and when that is sure
import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
const ts = createRequire(import.meta.url)("typescript");
const code = ts.transpileModule(fs.readFileSync(new URL("../src/verdict.ts", import.meta.url), "utf8"), { compilerOptions: { module: ts.ModuleKind.ES2020, target: ts.ScriptTarget.ES2020 } }).outputText;
const { judge, easiest } = await import("data:text/javascript;base64," + Buffer.from(code).toString("base64"));
const M = 60_000, T = 1_800_000_000_000, free = 9e9;
const base = { received: 0, keeper: "RUNE", readable: true, list: true, ground: { prefix: true, writable: true, free } };
const sure = (more) => judge({ ...base, ...more }).sure;
assert.equal(sure({}), "likely");
assert.equal(sure({ received: 3 }), "yes");
assert.equal(sure({ fileHas: true, fileMs: T }), "yes");
// before it was tried, "no" is never said
for (const more of [{ keeper: undefined }, { keeper: undefined, playedMs: 3600e3 }, { list: false }, { readable: false }]) assert(!["yes", "no"].includes(sure(more)), JSON.stringify(more));
assert.equal(sure({ keeper: undefined, playedMs: 11 * M }), "unlikely");
// reached in the game: it came, was written, or nothing was
assert.equal(sure({ received: 1, before: 0, reachedMs: T }), "yes");
assert.equal(sure({ reachedMs: T }), "waiting"); assert.equal(sure({ reachedMs: T, fileMs: T - 9 * M }), "waiting");
assert.equal(sure({ reachedMs: T, fileMs: T + 1000 }), "likely");
assert.equal(sure({ reachedMs: T, fileMs: T, readable: false }), "waiting");
assert.match(judge({ ...base, list: false, reachedMs: T }).advice, /Bật ghi cúp/);
// a folder that is shut or a full drive isn't the copy's fault
assert.equal(sure({ ground: { prefix: true, writable: false, free }, reachedMs: T }), "waiting");
assert.equal(sure({ ground: { prefix: true, writable: true, free: 1000 }, reachedMs: T }), "waiting");
// another copy: what the one before wrote says nothing of it
const other = { changed: true, before: 5, received: 5, startMs: T, fileHas: true, fileMs: T - M };
assert.equal(sure(other), "likely"); assert.equal(sure({ ...other, reachedMs: T + 9 * M }), "waiting");
assert.equal(sure({ ...other, received: 6 }), "yes"); assert.equal(sure({ ...other, fileMs: T + M }), "yes");
const list = [{ name: "a", percent: 90, unlock: {} }, { name: "b", percent: 80, hidden: true }, { name: "c", percent: 40 }, { name: "d", percent: 70 }, { name: "e", percent: 99, hub: true }, { name: "f" }];
assert.equal(easiest(list).name, "d"); assert.equal(easiest([]), undefined);
console.log("verdict180: PASS");
