import assert from "node:assert/strict";
import fs from "node:fs";
import { createRequire } from "node:module";
const ts = createRequire(import.meta.url)("typescript");
const code = ts.transpileModule(fs.readFileSync(new URL("../src/health.ts", import.meta.url), "utf8"), { compilerOptions: { module: ts.ModuleKind.ES2020, target: ts.ScriptTarget.ES2020 } }).outputText;
const h = await import("data:text/javascript;base64," + Buffer.from(code).toString("base64"));
let mended = false;
const list = [
  { id: "A", group: "g", name: "Tốt", run: () => ({ state: "pass", text: "ok" }) },
  { id: "B", group: "g", name: "Ném lỗi", run: () => { throw new Error("boom | x"); } },
  { id: "C", group: "g", name: "Treo", seconds: 0.2, run: () => new Promise(() => {}), grave: true },
  { id: "D", group: "g", name: "Cần B", needs: ["B"], run: () => ({ state: "pass", text: "không được chạy" }) },
  { id: "E", group: "g", name: "Sửa được", run: async () => (mended ? { state: "pass", text: "hết" } : { state: "warn", text: "chưa" }), fix: { name: "Sửa", run: async () => { mended = true; } } },
];
const told = [];
const began = Date.now();
const one = await h.runAll(list, {}, (run) => told.push(run.now), { stop: false, pause: false });
assert(Date.now() - began < 2000, "one that hangs holds up nothing");
assert.deepEqual(Object.values(one.done).map((d) => d.state), ["pass", "fail", "fail", "skip", "warn"]);
assert.match(one.done.D.proof, /B/); assert.deepEqual(told, ["A", "B", "C", "D", "E", undefined]);
assert.deepEqual(h.sorted(list, one.done).map((c) => c.id), ["C", "B", "E", "D", "A"], "what may lose data first");
assert.deepEqual(h.sum(list, one.done), { bad: 2, warn: 1, open: 1, good: 1, all: 5 });
// again: what is new, what stayed, what is over
await list[4].fix.run();
const two = await h.runAll(list, { ...one.done, A: { state: "pass" } }, () => {}, { stop: false, pause: false });
assert.deepEqual([two.done.B.change, two.done.E.change, two.done.A.change], ["still", "gone", undefined]);
const three = await h.runAll([{ ...list[0], run: () => ({ state: "fail", text: "hỏng" }) }], one.done, () => {}, { stop: false, pause: false });
assert.equal(three.done.A.change, "new");
// stopped on the way: the rest is untested, not good
const hold = { stop: false, pause: false };
const cut = await h.runAll(list, {}, (run) => { if (run.now === "B") hold.stop = true; }, hold);
assert(cut.stopped && !cut.done.C && h.sum(list, cut.done).open === 3);
// held, then on
const held = { stop: false, pause: true }; setTimeout(() => { held.pause = false; }, 250);
const slow = Date.now(); await h.runAll([list[0]], {}, () => {}, held); assert(Date.now() - slow >= 200);
const text = h.report(list, one, { "Phiên bản": "1.5.0" }, [{ code: "moved", text: "Khung lệch", page: "home", times: 2 }]);
assert.match(text, /2 lỗi, 1 cần xem, 1 chưa kiểm tra, 1 đạt, trên 5 mục/); assert.match(text, /\| D \| Cần B \| UNTESTED/); assert.match(text, /boom \/ x/); assert.match(text, /Khung lệch \(home\), 2 lần/);
console.log("Health tests passed");
