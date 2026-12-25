/** The parts list as it is shown: assemblies, then the same bought parts together, then single parts. */
import { members, type Group } from "./assemble.ts";
export type Line = { key: string; name: string; parts: number[]; inner: Line[] | null };
export function rowsOf(parts: { name: string }[], groups: Group[], stock: [number, { code: string }][], find = ""): Line[] {
  const at = new Map<string, number[]>(), code = new Map(stock.map(([i, s]) => [i, s.code])), q = find.trim().toLowerCase();
  parts.forEach((p, i) => at.set(p.name, [...(at.get(p.name) ?? []), i]));
  const fits = (i: number) => !q || parts[i].name.toLowerCase().includes(q) || !!code.get(i)?.toLowerCase().includes(q);
  const flat = (list: number[], under: string): Line[] => {
    const same = new Map<string, number[]>(), out: Line[] = [];
    for (const i of list) { const c = code.get(i); if (c) same.set(c, [...(same.get(c) ?? []), i]); }
    const seen = new Set<string>();
    for (const i of list) {
      const c = code.get(i), l = c ? same.get(c)! : [];
      if (l.length < 3) { out.push({ key: `p${i}`, name: parts[i].name, parts: [i], inner: null }); continue; }
      if (seen.has(c!)) continue;
      seen.add(c!);
      out.push({ key: `s${under}/${c}`, name: parts[l[0]].name.replace(/ \d+$/, ""), parts: l, inner: l.map((j) => ({ key: `p${j}`, name: parts[j].name, parts: [j], inner: null })) });
    }
    return out;
  };
  const inside = new Set(groups.flatMap((g) => g.parts)), used = new Set<number>();
  const tree = (g: Group, seen: string[]): Line[] => {
    const own = [...new Set(members(groups, g.name).flatMap((n) => at.get(n) ?? []))].filter(fits);
    own.forEach((i) => used.add(i));
    if (!own.length || seen.includes(g.name)) return [];
    const subs = g.parts.flatMap((n) => { const s = groups.find((x) => x.name === n); return s ? tree(s, [...seen, g.name]) : []; }), below = new Set(subs.flatMap((s) => s.parts));
    return [{ key: `g${g.name}`, name: g.name, parts: own, inner: [...subs, ...flat(own.filter((i) => !below.has(i)), g.name)] }];
  };
  const top = groups.filter((g) => !inside.has(g.name)).flatMap((g) => tree(g, []));
  return [...top, ...flat(parts.map((_, i) => i).filter((i) => !used.has(i) && fits(i)), "")];
}
