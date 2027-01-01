import assert from "node:assert/strict";
import { ladders, nextOf, partOf, seriesOf, tierOf, trials } from "../src/marks.ts";
const day = 86400000, start = Date.UTC(2026, 0, 5, 5);
const t = (name, atMs, percent, more = {}) => ({ name, title: name, description: "", icon: "", hidden: false, percent, own: false, device: "", unlock: atMs === null ? null : { atMs, how: "detected" }, ...more });
const game = (title, trophies, more = {}) => ({ key: title, title, steam: 1, complete: true, total: trophies.length, unlocked: trophies.filter((x) => x.unlock).length, points: 0, trophies, ...more });
const war = game("God of War", [t("a", start, 40), t("b", start + day, 4), t("c", start + 40 * day, 0.8)]);
const war2 = game("God of War Ragnarök", [t("a", start + 41 * day, 30), t("b", start + 42 * day, 12)]);
const open = game("Hades", [t("a", start, 3), t("b", null, 1)]);
const of = (list) => Object.fromEntries(ladders(list).map((x) => [x.id, x]));
let l = of([war, war2, open]);
assert.equal(l.whole.have, 2); assert.equal(tierOf(l.whole), "silver");
assert.equal(l.whole.rungs[0].atMs, start + 40 * day); assert.equal(l.whole.rungs[1].atMs, start + 42 * day);
assert.equal(nextOf(l.whole).need, 4); assert.equal(partOf(l.whole), 0.5);
assert.equal(l.rare.have, 3); assert.equal(l.rarest.have, 1);
assert.equal(l.hard.have, 0.8); assert.equal(tierOf(l.hard), "master");
assert.equal(l.series.have, 2); assert.equal(tierOf(l.series), "gold");
assert.equal(l.streak.have, 3); // 40, 41, 42
assert.equal(l.long.have, 40); assert.equal(tierOf(l.long), "silver");
// by hand, from hours, of the user's own or Game Hub's: none counts
for (const bad of [{ trust: "manual" }, { way: "hand" }, { way: "hours" }, { own: true }, { hub: true }, { unlock: { atMs: 5, how: "manual" } }]) {
  l = of([game("X", [t("a", 5, 0.1, bad)])]);
  assert.equal(l.whole.have + l.rare.have + l.rarest.have, 0, JSON.stringify(bad));
}
// a list that isn't whole proves nothing about all
assert.equal(of([game("X", [t("a", 5, 9)], { total: 4 })]).whole.have, 0);
assert.equal(of([game("X", [t("a", 5, 9)], { complete: false })]).whole.have, 0);
// without a day it is reached, and the day stays unknown
assert.equal(of([game("X", [t("a", 0, 9)])]).whole.rungs[0].atMs, 0);
assert.ok(of([]).whole.rungs.every((x) => x.atMs === null));
assert.equal(seriesOf("The Last of Us Part II Remastered"), seriesOf("The Last of Us™ Part I"));
assert.equal(seriesOf("Hades II"), "hades");
let r = trials(war); assert.equal(r[0].id, "all"); assert.equal(r[0].tier, "master"); assert.equal(r[0].atMs, start + 40 * day);
r = trials(open); assert.equal(r[0].atMs, null); assert.equal(r[0].have, 1);
assert.deepEqual(trials(game("X", [t("a", 1, 1), t("a", 1, 1)])), []);
console.log("Marks tests passed");
