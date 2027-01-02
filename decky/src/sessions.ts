import type { Finished, Job } from "./contracts";
import type { Popup } from "./data";

/** Every time a game runs is told apart. The end of one is only what the
 * program says of that very time: never what is missing in a list, and never
 * what was sent of another game. No clock and no popup here: it is checked by
 * tests/sessions141.mjs. */

const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

type Said = Pick<Popup, "kind" | "sort" | "text" | "more">;
/** The words for an end; none when there is nothing to say of it. */
export function endOf(done: Pick<Finished, "status" | "verifiedRemote">): Said | undefined {
  switch (done.status) {
    case "synced":
    case "unchanged":
      // only what Drive has
      if (!done.verifiedRemote) return { kind: "warn", sort: "warn", text: "Chưa xác nhận được trên Drive", more: "Tự kiểm tra lại sau" };
      return done.status === "synced"
        ? { kind: "save", sort: "upload", text: "Đã sao lưu tiến trình", more: "Đã có trên Google Drive" }
        : { kind: "save", sort: "ready", text: "Save không đổi", more: "Không tải thêm bản mới" };
    case "conflict":
      return { kind: "warn", sort: "conflict", text: "Save có hai phiên bản", more: "Chọn bản muốn giữ" };
    case "offline":
      return { kind: "warn", sort: "warn", text: "Chưa có mạng để sao lưu", more: "Tự thử lại sau" };
    case "failed":
      return { kind: "warn", sort: "warn", text: "Chưa sao lưu được", more: "Tự thử lại sau" };
    default:
      return undefined;
  }
}

export interface Waited {
  title: string;
  shortcut?: number;
  /** Known once the program saw it close: Steam says it earlier. */
  session?: string;
  job?: string;
  /** It took too long, and that was said. */
  late?: boolean;
}

/** Who is waited for. Pure: no clock and no popup in it. */
export class Sessions {
  private list: Waited[] = [];
  private ended = new Set<string>();

  private same(one: Waited, title: string, shortcut?: number | null): boolean {
    return (!!shortcut && !!one.shortcut && one.shortcut >>> 0 === shortcut >>> 0) || plain(one.title) === plain(title);
  }
  /** Steam's word: which time it was is not known yet. */
  gone(title: string, shortcut?: number): Waited | undefined {
    if (this.list.some((one) => !one.late && this.same(one, title, shortcut))) return undefined;
    const one: Waited = { title, shortcut };
    this.list.push(one);
    return one;
  }
  /** The program's word. The same time as Steam's, when that has none yet. */
  closed(session: string, title: string, shortcut?: number | null): Waited | undefined {
    if (this.ended.has(session) || this.list.some((one) => one.session === session)) return undefined;
    const known = this.list.find((one) => !one.session && this.same(one, title, shortcut));
    if (known) {
      known.session = session;
      return undefined;
    }
    const one: Waited = { title, shortcut: shortcut ?? undefined, session };
    this.list.push(one);
    return one;
  }
  started(job: Pick<Job, "session" | "job">): void {
    const one = this.list.find((other) => other.session === job.session);
    if (one) one.job = job.job;
  }
  /** The end of a time that is waited for: once, and only of its own job. */
  finished(done: Pick<Finished, "session" | "job">): Waited | undefined {
    if (this.ended.has(done.session)) return undefined;
    const at = this.list.findIndex((one) => one.session === done.session);
    if (at < 0) return undefined;
    const one = this.list[at];
    if (one.job && one.job !== done.job) return undefined;
    this.list.splice(at, 1);
    this.ended.add(done.session);
    if (this.ended.size > 200) this.ended.delete(this.ended.values().next().value!);
    return one;
  }
  /** Too long: it is said, and the work goes on. */
  late(one: Waited): boolean {
    if (one.late || !this.list.includes(one)) return false;
    one.late = true;
    return true;
  }
  forget(one: Waited): void {
    this.list = this.list.filter((other) => other !== one);
  }
  waits(one: Waited): boolean {
    return this.list.includes(one);
  }
  clear(): void {
    this.list = [];
  }
}
