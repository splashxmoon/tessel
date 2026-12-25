/**
 * Sums in a field: `width / 2`, `1in + 3`, `40/3`. Names are sizes the script
 * has, in millimetres; a plain number next to a length is in the unit on show.
 * What comes out is the value now and how the script writes it.
 */
export type Sum = { v: number; /** For the script; null when no name is in it, so the number itself will do. */ text: string | null };
type Part = { v: number; /** Known to be a length, in mm. */ len: boolean; t: string; /** How tightly it binds: 1 a sum, 2 a product, 3 one thing. */ b: number; named: boolean };

const MADE: Record<string, [number, (...a: number[]) => number, string]> = {
  min: [2, Math.min, "min"], max: [2, Math.max, "max"], abs: [1, Math.abs, "abs"], sqrt: [1, Math.sqrt, "sqrt"],
  round: [1, Math.round, "round"], floor: [1, Math.floor, "floor"], ceil: [1, Math.ceil, "ceiling"],
  sin: [1, (a) => Math.sin((a * Math.PI) / 180), "sind"], cos: [1, (a) => Math.cos((a * Math.PI) / 180), "cosd"], tan: [1, (a) => Math.tan((a * Math.PI) / 180), "tand"],
};
const TO: Record<string, number> = { mm: 1, cm: 10, m: 1000, in: 25.4, '"': 25.4 };
const show = (n: number) => String(+n.toFixed(6));

/** `unit` is how many mm a plain number stands for; 1 for angles and counts. Throws what is wrong, in words. */
export function sum(s: string, names: Record<string, number> = {}, unit = 1): Sum {
  let i = 0, deep = 0;
  const skip = () => { while (/\s/.test(s[i] ?? "")) i++; return s[i] ?? ""; };
  const eat = (c: string) => { if (skip() !== c) return false; i++; return true; };
  const inside = (p: Part, b: number) => (p.b < b ? `(${p.t})` : p.t);
  /** A plain number that meets a length is one too, in the unit on show. */
  const long = (p: Part): Part => (p.len || unit === 1 ? { ...p, len: true } : { ...p, len: true, v: p.v * unit, t: p.named ? `${inside(p, 2)} * ${unit}` : show(p.v * unit), b: p.named ? 2 : 3 });
  const add = (): Part => {
    let a = mul();
    for (;;) {
      const c = skip();
      if (c !== "+" && c !== "-") return a;
      i++;
      let b = mul();
      if (a.len !== b.len) { a = long(a); b = long(b); }
      a = { v: c === "+" ? a.v + b.v : a.v - b.v, len: a.len, t: `${a.t} ${c} ${inside(b, c === "-" ? 2 : 1)}`, b: 1, named: a.named || b.named };
    }
  };
  const mul = (): Part => {
    let a = one();
    for (;;) {
      const c = skip();
      if (c !== "*" && c !== "/" && c !== "×" && c !== "÷") return a;
      i++;
      const b = one(), times = c === "*" || c === "×";
      if (!times && b.v === 0) throw new Error("That divides by zero.");
      a = { v: times ? a.v * b.v : a.v / b.v, len: times ? a.len || b.len : a.len && !b.len, t: `${inside(a, 2)} ${times ? "*" : "/"} ${inside(b, 3)}`, b: 2, named: a.named || b.named };
    }
  };
  const one = (): Part => {
    if (++deep > 200) throw new Error("That sum is too long.");
    if (eat("-")) { const a = one(); return { ...a, v: -a.v, t: `-${inside(a, 3)}`, b: 2 }; }
    if (eat("+")) return one();
    if (eat("(")) { const a = add(); if (!eat(")")) throw new Error("A bracket is not closed."); return a; }
    skip();
    const n = s.slice(i).match(/^(\d+\.?\d*|\.\d+)\s*(mm|cm|in|m|")?(?![\w])/);
    if (n) { i += n[0].length; const k = n[2] ? TO[n[2]] : null, v = +n[1] * (k ?? 1); return { v, len: k !== null, t: show(v), b: 3, named: false }; }
    const w = s.slice(i).match(/^[A-Za-z_]\w*/)?.[0];
    if (!w) throw new Error(i >= s.trimEnd().length ? "The sum stops short." : `"${s.slice(i).trim().slice(0, 12)}" does not fit there.`);
    i += w.length;
    if (skip() === "(") {
      const f = MADE[w];
      if (!f) throw new Error(`There is no "${w}()" here. There are ${Object.keys(MADE).join(", ")}.`);
      i++;
      const l = [add()];
      while (eat(",")) l.push(add());
      if (!eat(")")) throw new Error("A bracket is not closed.");
      if (l.length !== f[0]) throw new Error(`${w}() takes ${f[0] === 1 ? "one value" : "two values"}.`);
      const all = l.some((p) => p.len) ? l.map(long) : l;
      // The language rounds and takes roots of numbers with a point only.
      const whole = /^(sqrt|round|floor|ceil)$/.test(w);
      return { v: f[1](...all.map((p) => p.v)), len: all[0].len && !/^(sin|cos|tan)$/.test(w), t: `${f[2]}(${all.map((p) => (whole ? `${inside(p, 2)} * 1.0` : p.t)).join(", ")})`, b: 3, named: all.some((p) => p.named) };
    }
    if (w === "PI") return { v: Math.PI, len: false, t: "PI", b: 3, named: true };
    if (!Object.hasOwn(names, w)) { const l = Object.keys(names); throw new Error(`There is no size called "${w}".${l.length ? ` There ${l.length === 1 ? "is" : "are"} ${l.slice(0, 6).join(", ")}${l.length > 6 ? " and more" : ""}.` : " Name one in the script first: let width = 40.0;"}`); }
    return { v: names[w], len: true, t: w, b: 3, named: true };
  };
  if (!s.trim()) throw new Error("Type a number or a sum.");
  let a = add();
  if (skip()) throw new Error(`"${s.slice(i).trim().slice(0, 12)}" does not fit there.`);
  if (!a.len) a = { ...long(a), len: true };
  if (!Number.isFinite(a.v)) throw new Error("That does not come out as a number.");
  return { v: a.v, text: a.named ? a.t : null };
}
