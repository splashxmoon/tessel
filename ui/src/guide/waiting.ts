/** Whether the model is being built, and since when. Its own small store, so that a quick build draws nothing again. */
export const SLOW = 1000;
/** What a build says that a person stopped. */
export const STOPPED = "Stopped before it was done. Make the script smaller, or open something else.";
let since: number | null = null, halted = false;
const heard = new Set<() => void>();
const tell = () => heard.forEach((f) => f());
export const waiting = {
  get: () => since,
  subscribe: (f: () => void) => { heard.add(f); return () => void heard.delete(f); },
  begin(now = Date.now()) { since = now; halted = false; tell(); },
  end() { since = null; tell(); },
  /** A person pressed Stop: the error that follows is not a fault in the script. */
  halt() { if (since !== null) halted = true; },
  /** The error to show for a build that ended with this one. */
  told: (error: string) => (halted ? STOPPED : error),
};
/** "12 s", or "2 min 5 s". */
export const lasted = (ms: number) => { const s = Math.floor(ms / 1000); return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; };
