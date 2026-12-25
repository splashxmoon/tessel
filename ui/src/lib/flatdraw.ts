/** A flat pattern set down on the drawing, beside what is there. */
import { UNIT_MM, type Engine } from "../draft/commands.ts";
import { readDxf } from "../draft/files.ts";
import { move, spin } from "../draft/geom.ts";

export function layOut(engine: Engine, dxf: string): void {
  const { doc } = readDxf(dxf), k = 1 / UNIT_MM[engine.doc.units.unit];
  engine.change(() => {
    const there = engine.span(engine.doc.ents), size = spin([0, 0], 0, k), ents = doc.ents.map((e) => move(e, size)), own = engine.span(ents);
    if (!own) return;
    const missing = doc.layers.filter((l) => l.name !== "0" && !engine.doc.layers.some((x) => x.name === l.name));
    if (missing.length) engine.doc = { ...engine.doc, layers: [...engine.doc.layers, ...missing] };
    const by = there ? { ...spin([0, 0], 0), x: there[2] + 20 * k - own[0], y: there[1] - own[1] } : { ...spin([0, 0], 0), x: -own[0], y: -own[1] };
    for (const e of ents) { const { id: _, ...rest } = move(e, by); engine.add(rest); }
  });
}
