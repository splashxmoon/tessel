/**
 * Puts an agent's circuit together with the person's, who may have gone on
 * working meanwhile. Things are known by their part, their net or their place
 * on the board. Where both changed the same thing, the person's stays.
 */
import { whole } from "./design.ts";
import type { Design, Net, Part, Pin } from "./types.ts";

type Any = Record<string, unknown>;
/** The core knows only its own fields: `b` may hold more than `a`, not anything else. */
export function like(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a === "number" && typeof b === "number") return Math.abs(a - b) < 1e-9;
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((x, i) => like(x, b[i]));
  if (a && b && typeof a === "object" && typeof b === "object" && !Array.isArray(b)) return Object.keys(a).every((k) => like((a as Any)[k], (b as Any)[k] ?? null));
  return (a ?? null) === (b ?? null);
}
/** The same with nothing said about who knows more. */
const same = (a: unknown, b: unknown) => like(a, b) && like(b, a);
export const key = (p: Pin) => `${p.part}.${p.pin}`;

export type Change = { /** Stays the same while the suggestion does. */ id: string; how: "add" | "remove" | "change"; title: string; lines: string[] };
const bodyOf = ({ symbol: _s, place: _p, ...p }: Part) => p;
const placeOf = (p?: Part) => (p?.place ? { at: p.place.at, turn: p.place.turn, back: p.place.back } : null);
const about = (p: Part) => [p.kind.replace(/_/g, " "), p.value, p.footprint].filter(Boolean).join(", ");

/** What an agent did to a circuit, in the words of a person. */
export function changes(base: Design, to: Design): Change[] {
  const out: Change[] = [], was = new Map(base.parts.map((p) => [p.id, p])), now = new Map(to.parts.map((p) => [p.id, p])), names = new Map([...base.parts, ...to.parts].map((p) => [p.id, p.name]));
  const pin = (p: Pin) => `${names.get(p.part) ?? "?"}.${p.pin}`, some = (l: string[]) => (l.length > 10 ? `${l.slice(0, 10).join(", ")} and ${l.length - 10} more` : l.join(", "));
  if (base.name !== to.name) out.push({ id: "name", how: "change", title: `Name it "${to.name}"`, lines: [] });
  for (const p of to.parts) {
    const o = was.get(p.id);
    if (!o) out.push({ id: `part:${p.id}`, how: "add", title: `Add ${p.name}`, lines: [about(p)] });
    else if (!same(bodyOf(o), bodyOf(p))) {
      const l = (["name", "kind", "value", "footprint"] as const).filter((k) => o[k] !== p[k]).map((k) => `${o[k] || "nothing"} → ${p[k] || "nothing"}`);
      out.push({ id: `part:${p.id}`, how: "change", title: `Change ${o.name}`, lines: l.length ? l : ["Its details"] });
    }
  }
  for (const p of base.parts) if (!now.has(p.id)) out.push({ id: `part:${p.id}`, how: "remove", title: `Remove ${p.name}`, lines: [] });
  const nets = new Map(base.nets.map((n) => [n.name, n]));
  for (const n of to.nets) {
    const o = nets.get(n.name), a = new Set(o?.pins.map(key)), b = new Set(n.pins.map(key)), put = n.pins.filter((p) => !a.has(key(p))), out_ = o?.pins.filter((p) => !b.has(key(p)) && now.has(p.part)) ?? [];
    if (!o) out.push({ id: `net:${n.name}`, how: "add", title: `Connect ${n.name}`, lines: [some(n.pins.map(pin))] });
    else if (put.length || out_.length || o.class !== n.class) out.push({ id: `net:${n.name}`, how: "change", title: `Change ${n.name}`, lines: [put.length ? `Joins ${some(put.map(pin))}` : "", out_.length ? `Lets go of ${some(out_.map(pin))}` : "", o.class !== n.class ? `Class ${n.class || "none"}` : ""].filter(Boolean) });
  }
  for (const n of base.nets) if (!to.nets.some((x) => x.name === n.name)) out.push({ id: `net:${n.name}`, how: "remove", title: `Take ${n.name} apart`, lines: [] });
  const sheet = (d: Design) => ({ o: d.board.outline, l: d.board.layers, t: d.board.thickness, c: d.board.copper });
  if (!same(sheet(base), sheet(to))) {
    const xy = [0, 1].map((k) => { const v = (to.board.outline[0] ?? []).map((p) => p[k]); return v.length ? +(Math.max(...v) - Math.min(...v)).toFixed(2) : 0; });
    out.push({ id: "board", how: base.board.outline.length ? "change" : "add", title: base.board.outline.length ? "Change the board" : "Make the board", lines: [`${xy[0]} x ${xy[1]} mm, ${to.board.layers} ${to.board.layers === 1 ? "layer" : "layers"}, ${Math.max(0, to.board.outline.length - 1)} holes`] });
  }
  if (!same(base.rules, to.rules)) out.push({ id: "rules", how: "change", title: "Change the board's rules", lines: [] });
  const moved = to.parts.filter((p) => placeOf(p) && !same(placeOf(was.get(p.id)), placeOf(p)));
  if (moved.length) out.push({ id: "places", how: "change", title: moved.length === 1 ? `Place ${moved[0].name}` : `Place ${moved.length} parts`, lines: [some(moved.map((p) => p.name))] });
  if (!same(base.board.zones, to.board.zones)) out.push({ id: "zones", how: "change", title: "Fill with copper", lines: [some(to.board.zones.map((z) => z.net))] });
  if (!same(base.board.texts, to.board.texts)) out.push({ id: "texts", how: "change", title: "Change the words on the board", lines: [] });
  if (!same([base.board.tracks, base.board.vias], [to.board.tracks, to.board.vias])) out.push({ id: "copper", how: "change", title: "Draw the tracks", lines: [`${to.board.tracks.length} tracks, ${to.board.vias.length} vias`] });
  return out;
}

/** `kept`: how many things of the agent's gave way to the person's. */
export function merge(base: Design, mine: Design, their: Design, skip: string[] = []): { design: Design; kept: number } {
  const no = new Set(skip), out = whole(structuredClone(mine));
  let to = structuredClone(their), kept = 0;
  const was = new Map(base.parts.map((p) => [p.id, p]));

  // A part each of them added may have been given the same number, or the same name.
  let next = Math.max(0, ...[...base.parts, ...mine.parts, ...to.parts].map((p) => p.id)) + 1;
  const own = new Map(mine.parts.map((p) => [p.id, p])), moved = new Map<number, number>(), used = new Set(mine.parts.map((p) => p.name)), called = new Map<string, number>();
  for (const p of to.parts) if (!was.has(p.id)) {
    const id = p.id;
    // Put in before, from this same suggestion: then it is that one.
    const twin = own.get(id);
    if (twin && same(bodyOf(twin), bodyOf(p))) continue;
    if (twin) { p.id = next++; moved.set(id, p.id); }
    if (used.has(p.name) && !no.has(`part:${id}`)) {
      const head = p.name.replace(/\d+$/, ""); let n = called.get(head) ?? 1;
      while (used.has(`${head}${n}`) || to.parts.some((x) => x.name === `${head}${n}`)) n++;
      called.set(head, n + 1); p.name = `${head}${n}`; used.add(p.name);
    }
  }
  const back = new Map([...moved].map(([a, b]) => [b, a])), first = (id: number) => back.get(id) ?? id;
  if (moved.size) to = { ...to, nets: to.nets.map((n) => ({ ...n, pins: n.pins.map((p) => ({ ...p, part: moved.get(p.part) ?? p.part })) })) };
  const now = new Map(to.parts.map((p) => [p.id, p]));

  /** One thing, three ways: gives the agent's when only the agent changed it. */
  const pick = <T,>(id: string, b: T, m: T, t: T): T => {
    if (no.has(id) || same(b, t) || like(t, m)) return m;
    if (like(b, m)) return t;
    kept++;
    return m;
  };
  out.name = pick("name", base.name, mine.name, to.name);

  // Parts: what they are, and apart from that where they stand.
  const spot = (p?: Part) => placeOf(p);
  out.parts = [];
  for (const m of mine.parts) {
    const b = was.get(m.id), t = now.get(m.id);
    if (!b) { out.parts.push(m); continue; }
    if (!t) {
      if (no.has(`part:${m.id}`)) out.parts.push(m);
      else if (!like(bodyOf(b), bodyOf(m)) || (m.place?.fixed && !b.place?.fixed)) { kept++; out.parts.push(m); }
      continue;
    }
    const body = pick(`part:${m.id}`, bodyOf(b), bodyOf(m), bodyOf(t)) as Part, place = m.place?.fixed ? m.place : pick("places", spot(b), spot(m), spot(t));
    out.parts.push({ ...m, ...body, symbol: body.kind === m.kind ? m.symbol : null, place: place && { fixed: false, ...m.place, ...place } });
  }
  for (const t of to.parts) if (!was.has(t.id) && !own.has(t.id) && !no.has(`part:${first(t.id)}`)) out.parts.push(no.has("places") ? { ...t, place: null } : t);
  const here = new Map(out.parts.map((p) => [p.id, p]));

  // Nets, pin by pin: both may have joined something to the same one.
  const net = (d: Design) => new Map(d.nets.map((n) => [n.name, n])), [bn, mn, tn] = [net(base), net(mine), net(to)];
  const home = (d: Design) => new Map(d.nets.flatMap((n) => n.pins.map((p) => [key(p), n.name] as const))), bh = home(base), mh = home(mine);
  const taken = new Set<string>(), nets: Net[] = [];
  for (const name of new Set([...mn.keys(), ...tn.keys()])) {
    const b = bn.get(name), m = mn.get(name), t = tn.get(name), off = no.has(`net:${name}`);
    if (!m && (off || !t)) continue;
    const pins = (m?.pins ?? []).filter((p) => off || !b || !b.pins.some((x) => key(x) === key(p)) || !!t?.pins.some((x) => key(x) === key(p)));
    const had = new Set(b?.pins.map(key));
    if (t && !off) for (const p of t.pins) if (!had.has(key(p)) && !pins.some((x) => key(x) === key(p))) {
      // The person put this pin somewhere else meanwhile.
      if (mh.get(key(p)) !== undefined && mh.get(key(p)) !== bh.get(key(p))) { kept++; continue; }
      pins.push(p);
    }
    nets.push({ ...m, ...t, name, class: m && t ? pick(`net:${name}`, b?.class ?? "", m.class, t.class) : (m ?? t)!.class, pins });
  }
  // A pin is in one net. What the agent moved is in its new one, unless that was left out.
  const joined = (n: Net, p: Pin) => { const was_ = bh.get(key(p)); return was_ !== n.name; };
  for (const n of nets) for (const p of n.pins) if (joined(n, p)) taken.add(`${key(p)}@${n.name}`);
  const anew = new Set([...taken].map((k) => k.split("@")[0])), seen = new Set<string>();
  out.nets = nets.map((n) => ({ ...n, pins: n.pins.filter((p) => { const k = key(p); if (!here.has(p.part) || (anew.has(k) && !joined(n, p)) || seen.has(k)) return false; seen.add(k); return true; }) }))
    .filter((n) => n.pins.length || (mn.has(n.name) && !mn.get(n.name)!.pins.length));

  // The board, as a sheet, its rules, and all that lies on it.
  const sheet = (d: Design) => ({ outline: d.board.outline, layers: d.board.layers, thickness: d.board.thickness, copper: d.board.copper });
  Object.assign(out.board, pick("board", sheet(base), sheet(mine), sheet(to)));
  const { classes: bc, ...br } = base.rules, { classes: mc, ...mr } = mine.rules, { classes: tc, ...tr } = to.rules;
  out.rules = { ...mine.rules, ...(Object.fromEntries(Object.keys(mr).map((k) => [k, pick("rules", (br as Any)[k], (mr as Any)[k], (tr as Any)[k])])) as typeof mr), classes: {} };
  for (const k of new Set([...Object.keys(mc), ...Object.keys(tc)])) { const c = pick("rules", bc[k] ?? null, mc[k] ?? null, tc[k] ?? null); if (c) out.rules.classes[k] = c; }
  const there = (n: string) => !n || out.nets.some((x) => x.name === n);
  out.board.zones = pick("zones", base.board.zones, mine.board.zones, to.board.zones).filter((z) => there(z.net));
  out.board.texts = pick("texts", base.board.texts, mine.board.texts, to.board.texts);

  // Copper, net by net. It only stays where it still leads from pin to pin.
  const stand = (d: Design, name: string) => { const parts = new Map(d.parts.map((p) => [p.id, p])); return (d.nets.find((n) => n.name === name)?.pins ?? []).map((p) => { const x = parts.get(p.part); return JSON.stringify([key(p), x?.footprint, placeOf(x)]); }).sort().join(); };
  const copper = (d: Design, n: string) => ({ tracks: d.board.tracks.filter((t) => t.net === n), vias: d.board.vias.filter((t) => t.net === n) });
  out.board.tracks = []; out.board.vias = [];
  for (const n of new Set([...mine.board.tracks, ...mine.board.vias, ...to.board.tracks, ...to.board.vias].map((t) => t.net))) {
    const m = copper(mine, n), c = pick("copper", copper(base, n), m, copper(to, n)), good = stand(out, n) === stand(c === m ? mine : to, n);
    out.board.tracks.push(...c.tracks.filter((t) => good || t.fixed));
    out.board.vias.push(...c.vias.filter((t) => good || t.fixed));
  }
  // Wires on the diagram the same way: an agent draws none.
  const pins = (d: Design, name: string) => (d.nets.find((n) => n.name === name)?.pins ?? []).map(key).sort().join();
  out.sheets = mine.sheets.map((s) => ({ ...s, wires: s.wires.filter((w) => pins(mine, w.net) === pins(out, w.net)), labels: s.labels.filter((l) => !mn.has(l.text) || there(l.text)) }));
  return { design: out, kept };
}
