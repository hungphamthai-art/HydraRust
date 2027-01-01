import assert from "node:assert/strict";
import { choose, fold, near, score } from "../src/library.ts";
const titles = ["Red Dead Redemption 2", "Grand Theft Auto V", "The Last of Us™ Part I", "Assassin's Creed Shadows", "Marvel's Spider-Man 2", "ELDEN RING", "Alan Wake 2", "Dispatch", "NINJA GAIDEN 4", "Pokémon", "Hades II"];
const find = (text) => titles.map((t) => [t, score(t, text)]).filter((x) => x[1]).sort((a, b) => b[1] - a[1]).map((x) => x[0]);
for (const [text, wanted] of [
  ["rdr2", titles[0]], ["gta5", titles[1]], ["tlou", titles[2]], ["ac shadow", titles[3]], ["assassins creed", titles[3]],
  ["spiderman", titles[4]], ["spider man 2", titles[4]], ["eldn ring", titles[5]], ["elden rign", titles[5]], ["alan wake ii", titles[6]],
  ["dispach", titles[7]], ["ninja gaiden", titles[8]], ["pokemon", titles[9]], ["hades 2", titles[10]],
]) assert.equal(find(text)[0], wanted, text);
assert.deepEqual(find("zzzz"), []);
assert.equal(fold("Đấu Trường"), "dau truong");
assert.ok(near("elden", "eldne") && !near("ring", "wake"));
const g = (key, more = {}) => ({ key, title: key, steam: null, installed: true, ...more });
const day = 86400000, nowMs = 1000 * day;
const all = [g("a", { play: { totalMs: 5, lastMs: nowMs - day } }), g("b"), g("c", { trophies: { complete: true, unlocked: 9, total: 10 } }), g("d", { trophies: { complete: true, unlocked: 3, total: 3 }, installed: false }), g("e", { trophies: { complete: false, unlocked: 3, total: 3 } })];
const knows = { look: (x) => x.key === "b", unread: () => false, nowMs };
const keys = (...x) => choose(all, ...x, knows).map((y) => y.key).join("");
assert.equal(keys("", "now", "usual", {}), "a");
assert.equal(keys("", "new", "usual", {}), "bce");
assert.equal(keys("", "almost", "usual", {}), "c");
// not all of e's are known: it isn't complete
assert.equal(keys("", "whole", "usual", {}), "d");
assert.equal(keys("", "gone", "usual", {}), "d");
assert.equal(keys("", "look", "usual", {}), "b");
assert.equal(keys("", "all", "part", { pinned: ["b"] }), "bdcae");
console.log("Library tests passed");
