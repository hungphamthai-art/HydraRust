// Where a page stands for the button the pad is on.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const text = readFileSync(new URL("../src/frame.tsx", import.meta.url), "utf8");
const body = text.slice(text.indexOf("export function placeFor"), text.indexOf("/** The page is moved from here alone."));
const placeFor = new Function(body.replace("export ", "").replace(/: \{ top: number; bottom: number \}|: number/g, "") + ";return placeFor")();
const [view, whole] = [270, 900];
for (const now of [0, 40, 300, 630]) {
  assert.equal(placeFor({ top: 120, bottom: 160 }, now, view, whole), 0, "first screen: the very top");
  assert.equal(placeFor({ top: 850, bottom: 895 }, now, view, whole), 630, "last screen: the very end");
}
for (let top = 0; top < 860; top += 7) for (const now of [0, 100, 350, 630]) {
  const at = placeFor({ top, bottom: top + 40 }, now, view, whole, 34);
  assert.ok(at >= 0 && at <= 630 && top - at >= (at ? 34 : 0) && top + 40 - at <= view, `${top} from ${now} at ${at}`);
  assert.equal(placeFor({ top, bottom: top + 40 }, at, view, whole, 34), at, "standing on it again moves nothing");
}
assert.equal(placeFor({ top: 10, bottom: 50 }, 0, 270, 200), 0, "a short page never moves");
console.log("1.4.3 frame tests passed");
