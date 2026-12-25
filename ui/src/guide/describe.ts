/**
 * "A plate 60 x 40 x 5 with four 4 mm holes" into a script, without an agent.
 * It knows a handful of plain shapes. What it did not understand it says, and
 * never guesses at: a size left out gets the usual one and is named as such.
 */

export type Described = {
  script: string; name: string;
  /** What was made, in a line. */
  said: string;
  /** Sizes that were not given, so the usual ones stand in. */
  assumed: string[];
  /** Words that had no effect. */
  missed: string[];
};

const N = String.raw`(\d+(?:[.,]\d+)?)`, U = String.raw`\s*(mm|cm|in|inch|inches|")?(?![a-z])`;
const K: Record<string, number> = { mm: 1, cm: 10, in: 25.4, inch: 25.4, inches: 25.4, '"': 25.4 };
const COUNTS: Record<string, number> = { a: 1, an: 1, one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, eight: 8, ten: 10, twelve: 12 };
type Kind = "box" | "cylinder" | "tube" | "sphere" | "cone";
/** Longer names first, so a "hollow cylinder" is not a cylinder. */
const SHAPES: [RegExp, Kind, string][] = [
  [/\b(hollow cylinder|tube|pipe|sleeve|bushing|spacer|standoff|washer)\b/, "tube", ""],
  [/\b(plate|sheet|tile|panel)\b/, "box", "plate"], [/\b(box|block|cuboid|cube|brick|bar)\b/, "box", ""],
  [/\b(cylinder|rod|disc|disk|peg|pin|puck|coaster)\b/, "cylinder", ""], [/\b(sphere|ball)\b/, "sphere", ""], [/\b(cone)\b/, "cone", ""],
];
const SMALL = new Set("a an the with and of in on by x to at for me make draw create build design i want need please that is it has mm cm inch inches thick wide long tall high deep diameter across around radius each size sized through part simple small one my".split(" "));
/** The usual size, with a slider that goes from a quarter of it to four times. */
const size = (id: string, name: string, v: number) => `let ${id} = param("${name}", ${dot(v)}, ${dot(Math.max(0.2, v / 4))}, ${dot(v * 4)});`;
const dot = (v: number) => { const s = String(+v.toFixed(3)); return s.includes(".") ? s : `${s}.0`; };

export function describe(text: string): Described | null {
  let t = ` ${text.toLowerCase().replace(/[×*]/g, " x ").replace(/ø/g, " diameter ").replace(/\s+/g, " ")} `;
  const shape = SHAPES.find(([r]) => r.test(t));
  if (!shape) return null;
  const word = t.match(shape[0])![0], kind = shape[1], assumed: string[] = [];
  /** The unit said anywhere holds for the numbers that say none. */
  const common = K[t.match(/\d\s*(mm|cm|inches|inch|in|")(?![a-z])/)?.[1] ?? "mm"];
  const num = (n: string, u?: string) => +(Number(n.replace(",", ".")) * (u ? K[u] : common)).toFixed(3);
  /** Takes the first match out of the text and hands back its groups. */
  const take = (r: RegExp): RegExpMatchArray | null => { const m = t.match(r); if (m) t = t.replace(m[0], " "); return m; };
  take(shape[0]);

  // Holes and corners come first, so that their numbers are not taken for the shape's.
  let holes: { n: number; d: number } | null = null;
  const many = String.raw`(?:(\d+|${Object.keys(COUNTS).join("|")})\s+)?`;
  const h1 = take(new RegExp(String.raw`\b${many}${N}${U}\s*(?:diameter |wide |screw )?holes?\b`)), h2 = h1 ? null : take(new RegExp(String.raw`\b${many}holes?\s*(?:of|with|,)?\s*(?:a )?(?:diameter (?:of )?)?${N}${U}`)), h3 = h1 || h2 ? null : take(new RegExp(String.raw`\b${many}holes?\b`));
  const h = h1 ?? h2 ?? h3;
  if (h) {
    const n = h[1] ? COUNTS[h[1]] ?? Number(h[1]) : /holes/.test(h[0]) ? 4 : 1;
    if (!h[2]) assumed.push("holes 5 mm across");
    holes = { n, d: h[2] ? num(h[2], h[3]) : 5 };
  }
  const c = take(new RegExp(String.raw`\b(?:rounded|round|filleted)(?: corners?| edges?)?(?: of| by| with)?(?: a)?(?: radius)?(?: of)? ${N}${U}`))
    ?? take(new RegExp(String.raw`\b${N}${U}\s*(?:rounded |round )?(?:corners?|corner radius|fillets?)\b`)) ?? take(/\b(?:rounded|round)(?: corners| edges)?\b/);
  const given = c?.[1] ? num(c[1], c[2]) : 0, corner = c ? given || 3 : 0;
  if (c && !given && kind === "box") assumed.push("corners rounded by 3 mm");

  const named: Record<string, number> = {}, grab = (key: string, words: string) => {
    const m = take(new RegExp(String.raw`\b${N}${U}\s*(?:in )?(?:${words})\b`)) ?? take(new RegExp(String.raw`\b(?:${words})(?: of| is)? ${N}${U}`));
    if (m) named[key] = num(m[1], m[2]);
  };
  const row = take(new RegExp(String.raw`${N}${U}\s*(?:x|by)\s*${N}${U}(?:\s*(?:x|by)\s*${N}${U})?`));
  const list = row ? [[row[1], row[2]], [row[3], row[4]], [row[5], row[6]]].filter(([n]) => n).map(([n, u]) => num(n!, u ?? row[6] ?? row[4])) : [];
  grab("in", "inside diameter|inner diameter|inside|bore|hole diameter"); grab("out", "outside diameter|outer diameter|outside");
  grab("wall", "walls?"); grab("r", "radius"); grab("d", "diameter|across"); grab("t", "thick|thickness"); grab("h", "tall|high|height"); grab("w", "wide|width"); grab("l", "long|length|deep|depth");
  const loose: number[] = [];
  for (let m; (m = take(new RegExp(String.raw`(?<![a-z\d])${N}${U}`))); ) loose.push(num(m[1], m[2]));
  const next = (key: string | null, name: string, usual: number) => { const v = (key && named[key]) || list.shift() || loose.shift(); if (v) return v; assumed.push(`${name} ${usual} mm`); return usual; };

  const lines: string[] = [];
  let body = "", said = "", top = "0", room = 0;
  const mm = (v: number) => String(+v.toFixed(2));
  if (kind === "box") {
    const cube = word === "cube";
    let [x, y, z] = [0, 0, 0];
    if (cube) { x = named.w ?? named.l ?? named.h ?? list.shift() ?? loose.shift() ?? 0; if (!x) { x = 20; assumed.push("sides of 20 mm"); } y = z = x; }
    else {
      const flat = shape[2] === "plate";
      // Read as people write it: length, width, then height or thickness.
      x = named.l && !named.w && !list.length ? named.l : next("w", "width", 40); y = named.l && named.l !== x ? named.l : next(null, "depth", 30); z = named.t ?? named.h ?? next(null, flat ? "thickness" : "height", flat ? 4 : 20);
    }
    lines.push(size("width", "width", x), size("depth", "depth", y), size("height", "height", z));
    if (corner) lines.push(`let corner = min(${dot(corner)}, min(width, depth) / 2 - 0.1);`);
    body = corner ? "rounded_box(width, depth, height, corner)" : "box(width, depth, height)";
    said = `${cube ? "a cube" : `a ${word}`}, ${mm(x)} x ${mm(y)} x ${mm(z)} mm`; top = "height"; room = Math.min(x, y);
  } else if (kind === "sphere") {
    const d = named.r ? named.r * 2 : next("d", "diameter", 20);
    lines.push(size("across", "diameter", d));
    body = "sphere(across / 2).on_bed()"; said = `a ball, ${mm(d)} mm across`; top = "across"; room = d;
  } else if (kind === "cone") {
    const d = named.r ? named.r * 2 : next("d", "diameter", 20), high = named.h ?? next(null, "height", 30);
    lines.push(size("across", "diameter", d), size("height", "height", high));
    body = "cone(across / 2, 0, height)"; said = `a cone, ${mm(d)} mm across and ${mm(high)} mm tall`; top = "height"; room = d;
  } else if (kind === "cylinder") {
    const d = named.r ? named.r * 2 : next("d", "diameter", 20), high = named.t ?? named.h ?? named.l ?? next(null, "height", /disc|disk|puck|coaster/.test(word) ? 4 : 30);
    lines.push(size("across", "diameter", d), size("height", "height", high));
    body = "cylinder(across / 2, height)"; said = `a ${word}, ${mm(d)} mm across and ${mm(high)} mm tall`; top = "height"; room = d;
  } else {
    const out = named.out ?? next("d", "outside diameter", 20), inner = named.in ?? (holes?.n === 1 ? holes.d : named.wall ? out - 2 * named.wall : next(null, "inside diameter", +(out * 0.5).toFixed(1))), high = named.t ?? named.h ?? named.l ?? next(null, "height", word === "washer" ? 2 : 20);
    if (holes?.n === 1) holes = null;
    if (!(inner > 0 && inner < out)) return null;
    lines.push(size("outside", "outside diameter", out), `let inside = param("inside diameter", ${dot(inner)}, ${dot(inner / 4)}, ${dot(Math.max(inner, out - 0.8))});`, size("height", "height", high));
    lines.push(`check(inside < outside, "the hole is wider than the ${word}");`);
    body = "tube(outside / 2, inside / 2, height)"; said = `a ${word}, ${mm(out)} mm outside, ${mm(inner)} mm inside and ${mm(high)} mm tall`; top = "height"; room = 0;
  }
  const out = ["// Made from your words. Every size is a slider.", ...lines, `let body = ${body};`];
  if (holes && room > holes.d) {
    const { n, d } = holes;
    lines.length = 0;
    out.splice(1 + out.slice(1).findIndex((l) => l.startsWith("let body")), 0, size("hole", "hole", d));
    // Nothing given about where: one goes in the middle, four in the corners, others in a ring.
    if (n === 1) out.push(`body -= cylinder(hole / 2, ${top} + 2).move(0, 0, -1);`);
    else if (n === 4 && kind === "box") out.push(`let edge = hole / 2 + max(3.0, hole * 0.6);`, `body -= cylinder(hole / 2, ${top} + 2).move(0, 0, -1).grid(2, 2, width - 2 * edge, depth - 2 * edge);`);
    else if (n > 1) out.push(`body -= cylinder(hole / 2, ${top} + 2).move(${kind === "box" ? "min(width, depth) * 0.35" : "across * 0.35"}, 0, -1).around(${n});`);
    said += `, with ${n === 1 ? "a hole" : `${n} holes`} of ${mm(d)} mm`;
  } else if (holes) assumed.push(room ? "no holes, as they are wider than the shape" : "no extra holes");
  const name = shape[2] || (kind === "tube" ? word : kind === "box" && word !== "cube" ? word : kind);
  out.push(`part("${name}", body);`, "");
  const missed = [...new Set((t.match(/[a-z]{2,}/g) ?? []).filter((w) => !SMALL.has(w)))];
  return { script: out.join("\n"), name: name[0].toUpperCase() + name.slice(1), said: said[0].toUpperCase() + said.slice(1), assumed, missed };
}

/** The examples nearest to what was asked for, the best first. */
export function nearest<T extends { name: string; words: string }>(text: string, all: T[]): T[] {
  const ask = (text.toLowerCase().match(/[a-z]{3,}/g) ?? []).filter((w) => !SMALL.has(w)).map((w) => w.replace(/(es|s)$/, ""));
  return all.map((x) => { const own = `${x.name} ${x.words}`.toLowerCase(); return { x, n: ask.reduce((n, w) => n + (new RegExp(`\\b${w}`).test(own) ? (x.name.toLowerCase().includes(w) ? 2 : 1) : 0), 0) }; })
    .filter((r) => r.n > 0).sort((a, b) => b.n - a.n).slice(0, 3).map((r) => r.x);
}
