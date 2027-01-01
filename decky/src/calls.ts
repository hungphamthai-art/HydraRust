import { callable as plain } from "@decky/api";

import { fault, note, recording } from "./recorder";

/** The way to the backend, for all of Game Hub: what fails or takes long is
 * written down with its name, and while a fault is looked for every call is.
 * What is sent and what comes back isn't kept. */
export const callable = (<Args extends unknown[], Back>(name: string) => {
  const call = plain<Args, Back>(name);
  return async (...args: Args): Promise<Back> => {
    const begun = Date.now();
    try {
      const back = await call(...args);
      const ms = Date.now() - begun;
      const error = (back as { error?: unknown } | undefined)?.error;
      if (error) {
        const text = String(error).slice(0, 200);
        if (recording.on) fault(`call ${name}`, `Phần nền báo lỗi khi làm “${name}”`, { error: text, ms });
        else note("call failed", { name, error: text, ms });
      } else if (recording.on || ms > 6000) note("call", { name, ms });
      if (ms > 20_000 && recording.on) fault(`slow ${name}`, `“${name}” mất ${Math.round(ms / 1000)} giây`);
      return back;
    } catch (error) {
      fault(`call ${name}`, `Phần nền hỏng khi làm “${name}”`, { error: String(error).slice(0, 300), ms: Date.now() - begun });
      throw error;
    }
  };
}) as typeof plain;
