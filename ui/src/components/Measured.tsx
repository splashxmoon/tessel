import { useEffect, useState } from "react";
import { call, type Facts, type ModelInfo, type Round } from "@/lib/api";
import { length } from "@/lib/overlay";
import type { Unit } from "@/lib/viewport";

/** Round holes and shafts of a kind, counted together. */
export function kinds(all: Round[]): { hole: boolean; d: number; long: number; n: number }[] {
  const out: { hole: boolean; d: number; long: number; n: number }[] = [];
  for (const r of all) {
    const long = Math.hypot(...r.to.map((v, i) => v - r.from[i]));
    const same = out.find((k) => k.hole === r.hole && Math.abs(k.d - r.diameter) < 0.02 && Math.abs(k.long - long) < 0.02);
    if (same) same.n++; else out.push({ hole: r.hole, d: r.diameter, long, n: 1 });
  }
  return out.sort((a, b) => Number(b.hole) - Number(a.hole) || a.d - b.d);
}

/** What the core measures on the finished shape: weight and balance, how parts sit together, every round hole. */
export function Measured({ model, density, unit, sel, onPick }: { model: ModelInfo; density: number; unit: Unit; sel: number[]; onPick: (i: number, add: boolean) => void }) {
  const [f, setF] = useState<Facts | null>(null);
  const [all, setAll] = useState(false), [each, setEach] = useState(false);
  useEffect(() => {
    let on = true;
    // Once a slider has come to rest.
    const t = setTimeout(() => call<Facts>("facts").then((x) => on && setF(x), () => on && setF(null)), 250);
    return () => { on = false; clearTimeout(t); };
  }, [model]);
  if (!f || f.parts.length !== model.parts.length) return null;
  const name = (i: number) => f.parts[i].name;
  const both = (a: number, b: number) => { if (!(sel.length === 1 && sel[0] === a)) onPick(a, false); onPick(b, true); };
  const one = sel.length === 1 ? f.parts[sel[0]] : f.parts.length === 1 ? f.parts[0] : null;
  const rounds = one ? kinds(one.rounds) : [], shown = all ? rounds : rounds.slice(0, 5);
  const mid = one?.centre ?? f.centre;
  const n = (v: number) => (unit === "in" ? v / 25.4 : v).toFixed(unit === "in" ? 3 : 1).replace(/^-(0\.0+)$/, "$1");
  const grams = (x: Facts["parts"][number]) => (x.volume_mm3 / 1000) * (x.density ?? density), total = f.parts.reduce((s, x) => s + grams(x), 0);
  return (
    <>
      <dl className="facts">
        {f.parts.length > 1 && one && <div><dt>{one.name}, solid{one.material ? ` ${one.material}` : ""}</dt><dd>{(one.volume_mm3 / 1000 * (one.density ?? density)).toFixed(1)} g</dd></div>}
        <div><dt title="Where it balances">Centre of mass</dt><dd>{mid.map(n).join(", ")}</dd></div>
        {f.parts.length > 1 && !one && <div><dt><button className="link quiet" aria-expanded={each} onClick={() => setEach(!each)}>{each ? "Hide each part" : "Each part"}</button></dt><dd>{total.toFixed(1)} g in all</dd></div>}
        {f.parts.filter((x) => x.loose.length > 1).map((x) => <div key={x.name}><dt>{x.name}</dt><dd data-warn>{x.loose.length} loose pieces</dd></div>)}
        {shown.map((k) => <div key={`${k.hole}${k.d}${k.long}`}><dt>{k.n > 1 ? `${k.n} × ` : ""}{k.hole ? "Hole" : "Round"} ⌀{length(k.d, unit)}</dt><dd>{length(k.long, unit)} long</dd></div>)}
      </dl>
      {each && !one && f.parts.length > 1 && <div className="masses"><table><thead><tr><th scope="col">Part</th><th scope="col">Weight</th><th scope="col">Centre of mass</th></tr></thead><tbody>{f.parts.map((x, i) => <tr key={i}><th scope="row"><button className="link quiet" onClick={() => onPick(i, false)} title={x.material ? `Solid ${x.material}` : undefined}>{x.name}</button></th><td>{grams(x).toFixed(1)} g</td><td>{x.centre.map(n).join(", ")}</td></tr>)}</tbody></table></div>}
      {rounds.length > 5 && <button className="link quiet" onClick={() => setAll(!all)}>{all ? "Fewer" : `All ${rounds.length} holes and rounds`}</button>}
      {f.parts.length > 1 && (f.clashes.length > 0 || f.gaps.length > 0) && (
        <ul className="fits" aria-label="How the parts fit">
          {f.clashes.map((c) => <li key={`c${c.a}-${c.b}`}><button onClick={() => both(c.a, c.b)} title="Choose both parts"><span>{name(c.a)} and {name(c.b)}</span><b data-bad>overlap {c.volume_mm3 >= 100 ? `${(c.volume_mm3 / 1000).toFixed(2)} cm³` : `${c.volume_mm3.toFixed(1)} mm³`}</b></button></li>)}
          {f.gaps.slice(0, 12).map(([a, b, g]) => <li key={`g${a}-${b}`}><button onClick={() => both(a, b)} title="Choose both parts"><span>{name(a)} and {name(b)}</span><b>{g ? `${length(g, unit)} apart` : "touch"}</b></button></li>)}
        </ul>
      )}
    </>
  );
}
