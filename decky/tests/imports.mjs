// No file of the plugin may need itself through others: which of them runs
// first would decide what is there.
import { readFileSync, readdirSync } from "node:fs";
import assert from "node:assert/strict";
const dir = new URL("../src/", import.meta.url);
const files = readdirSync(dir).filter((f) => /\.tsx?$/.test(f) && !f.endsWith(".d.ts"));
const name = (f) => f.replace(/\.tsx?$/, "");
const needs = new Map(
  files.map((f) => [
    name(f),
    [...readFileSync(new URL(f, dir), "utf8").matchAll(/^import (?!type )[^;]*? from "\.\/(\w+)"/gms)].map((m) => m[1]),
  ]),
);
const cycles = new Set();
const walk = (one, way) => {
  const at = way.indexOf(one);
  if (at >= 0) return void cycles.add(way.slice(at).concat(one).join(" -> "));
  if (seen.has(one)) return;
  for (const next of needs.get(one) ?? []) walk(next, [...way, one]);
  seen.add(one);
};
const seen = new Set();
for (const one of needs.keys()) walk(one, []);
assert.deepEqual([...cycles], []);
console.log("Import tests passed:", needs.size, "files");
