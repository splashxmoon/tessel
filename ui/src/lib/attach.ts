import { bin, call, type Attached } from "@/lib/api";

export const MOST = 8;
const LIMITS: [RegExp, number, string][] = [[/\.pdf$/i, 20, "PDF"], [/\.stl$/i, 30, "mesh"]];
const IMAGE = /\.(png|jpe?g|webp|gif|heic|heif|avif|bmp|tiff?)$/i;

const read = (f: Blob) => new Promise<string>((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result as string); r.onerror = () => no(new Error("That file could not be read.")); r.readAsDataURL(f); });
const decode = (src: string) => new Promise<HTMLImageElement>((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => no(new Error("That picture could not be opened.")); i.src = src; });
/** Redrawn no larger than `most`: that is all an agent sees, and it leaves out where a photo was taken. */
function redraw(i: HTMLImageElement, most: number, type: string) {
  const w = i.naturalWidth || 1000, h = i.naturalHeight || 1000, k = Math.min(1, most / Math.max(w, h)), c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w * k)); c.height = Math.max(1, Math.round(h * k));
  const g = c.getContext("2d")!;
  g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height);
  g.drawImage(i, 0, 0, c.width, c.height);
  return c.toDataURL(type, 0.9);
}
const send = (name: string, url: string) => call<Attached>("attach", { name, data: url.slice(url.indexOf(",") + 1) });

export async function attachPicture(name: string, src: string, lines = false): Promise<Attached> {
  const i = await decode(src);
  return { ...(await send(name, redraw(i, 1600, lines ? "image/png" : "image/jpeg"))), thumb: redraw(i, 144, "image/jpeg") };
}

/** Check a file and hand it to the core, which keeps it with the chat. */
export async function attach(f: File): Promise<Attached> {
  const name = f.name || "picture.png", photo = IMAGE.test(name) || (f.type.startsWith("image/") && !/svg/.test(f.type));
  const [, most, what] = photo ? [0, 40, "picture"] : LIMITS.find(([r]) => r.test(name)) ?? [0, 2, "file"];
  if (f.size > (most as number) * 1e6) throw new Error(`${name} is too large. A ${what} can be up to ${most} MB.`);
  if (photo) {
    const url = URL.createObjectURL(f);
    try { return await attachPicture(name, url, /png|gif|bmp/i.test(f.type || name)); }
    catch (e) { throw new Error(`${name}: ${(e as Error).message}`); }
    finally { URL.revokeObjectURL(url); }
  }
  const got = await send(name, await read(f));
  if (got.kind !== "mesh") return got;
  const url = await picture(got.id);
  try { return { ...got, thumb: redraw(await decode(url), 144, "image/jpeg") }; } finally { URL.revokeObjectURL(url); }
}

/** An address for the kept picture. Whoever asks lets go of it. */
export const picture = async (id: string) => URL.createObjectURL(new Blob([await bin(`file:${id}`)], { type: id.endsWith("png") ? "image/png" : "image/jpeg" }));
export const words = async (id: string) => new TextDecoder().decode(await bin(`file:${id}`));
