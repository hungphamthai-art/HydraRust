/** Which downloads there is something to say of. */

export interface Way {
  key: string;
  step: string;
  part: number;
}
export type Told = Map<string, number>;
const stageOf = (one: Way) => (one.step === "done" || one.step === "ready" ? 3 : one.step === "unpacking" ? 2.5 : one.step === "loading" ? (one.part >= 0.5 ? 2 : 1) : 0);
/** What is new since the last look. Pure, so that it can be checked. */
export function news(told: Told, now: Way[], first: boolean): { key: string; stage: number }[] {
  const out: { key: string; stage: number }[] = [];
  for (const one of now) {
    const stage = stageOf(one);
    const before = told.get(one.key) ?? 0;
    if (stage <= before) continue;
    told.set(one.key, stage);
    if (!first && stage !== 2.5) out.push({ key: one.key, stage });
  }
  for (const key of [...told.keys()]) if (!now.some((one) => one.key === key)) told.delete(key);
  return out;
}
