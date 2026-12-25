import { call } from "./api.ts";

const PIECE = 6 << 20;
const text64 = (b: Blob) => new Promise<string>((ok, no) => { const r = new FileReader(); r.onload = () => { const s = r.result as string; ok(s.slice(s.indexOf(",") + 1)); }; r.onerror = () => no(new Error("That file could not be read.")); r.readAsDataURL(b); });

/** Hands a dropped file to the core piece by piece, and gives back where it is. The window never holds all of it. */
export async function feed(f: File, id: number, on: { far?: (p: number) => void; stopped?: () => boolean } = {}): Promise<string> {
  let path = "", at = 0;
  do {
    if (on.stopped?.()) throw new Error("The import was cancelled");
    const data = await text64(f.slice(at, at + PIECE));
    path = await call<string>("import_feed", { id, name: f.name, at, data });
    at += PIECE;
    on.far?.(Math.min(1, at / Math.max(1, f.size)));
  } while (at < f.size);
  return path;
}
export const forget = (id: number) => void call("import_forget", { id }).catch(() => {});
let last = 0;
export const nextFeed = () => Date.now() * 100 + (last++ % 100);
