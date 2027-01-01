// Closing a game: every time it ran is told apart.
import assert from "node:assert/strict";
import { Sessions, endOf } from "../src/sessions.ts";

const s = new Sessions();
// Steam says it first, then the program: one message, not two
const a = s.gone("God of War", 3000000001);
assert.ok(a);
assert.equal(s.gone("God of War", 3000000001), undefined);
assert.equal(s.closed("s1", "GoW alias", 3000000001), undefined, "the same time, by its number");
assert.equal(a.session, "s1");
// game B is opened and closed while A is still sent
const b = s.closed("s2", "Hades", null);
assert.ok(b);
s.started({ session: "s1", job: "j1" });
s.started({ session: "s2", job: "j2" });
assert.equal(s.finished({ session: "s9", job: "x" }), undefined, "nobody waits for it");
assert.equal(s.finished({ session: "s1", job: "j2" }), undefined, "another job");
assert.equal(s.finished({ session: "s2", job: "j2" }), b);
assert.equal(s.finished({ session: "s2", job: "j2" }), undefined, "told once");
assert.equal(s.closed("s2", "Hades"), undefined, "an old word of a time that ended");
// four minutes: said, and the end still comes
assert.equal(s.late(a), true);
assert.equal(s.late(a), false);
assert.equal(s.finished({ session: "s1", job: "j1" }), a);
// the same game again is a time of its own
assert.ok(s.closed("s3", "God of War", 3000000001));

const end = (status, verifiedRemote = true) => endOf({ status, verifiedRemote });
assert.equal(end("synced").text, "Đã sao lưu tiến trình");
assert.equal(end("unchanged").text, "Save đã đồng bộ");
assert.equal(end("unchanged", false).kind, "warn", "not said to be safe before Drive has it");
for (const bad of ["offline", "failed", "conflict"]) assert.equal(end(bad, false).kind, "warn");
assert.equal(new Set(["offline", "failed", "conflict"].map((x) => end(x).text)).size, 3);
assert.equal(end("no-save"), undefined);
assert.equal(end("not-ours"), undefined, "Steam Cloud is Steam's");
console.log("1.4.1 session tests passed");
