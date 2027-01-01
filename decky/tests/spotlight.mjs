import assert from "node:assert/strict";
import { idOf, pickOne } from "../src/spotlight.ts";
const make = (key, count, percent) => Array.from({ length: count }, (_, n) => ({ game: { key }, trophy: { name: `${key}${n}`, percent, icon: "x", unlock: { atMs: 1 } } }));
const all = [...make("a", 100, 50), ...make("b", 3, 2)];
assert.equal(pickOne([], []), undefined);
// a long run never repeats what was just shown, and every game has its turn
let shown = [];
const seen = new Set();
for (let n = 0; n < 200; n++) {
  const one = pickOne(all, shown);
  assert.ok(!shown.slice(0, 50).includes(idOf(one)));
  shown = [idOf(one), ...shown].slice(0, 60);
  seen.add(one.game.key);
}
assert.deepEqual([...seen].sort(), ["a", "b"]);
// one alone is shown again rather than nothing
assert.equal(pickOne([all[0]], [idOf(all[0])]), all[0]);
console.log("Spotlight tests passed");
