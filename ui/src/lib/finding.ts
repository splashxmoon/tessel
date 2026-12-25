/** Finds parts of the catalogue by the words people use for them. */
export type Family = {
  id: string; name: string; group: string; words: string; source: string; cols: string[]; rough: string; inch: boolean; screw: boolean; sawn: boolean;
  /** What it goes with: "screw", "thread", "over", "bore", "shaft", or nothing. */
  fits: string; rows: { size: string; dims: number[]; lengths: string[] }[];
};
const plain = (s: string) => s.toLowerCase().replace(/×/g, "x").replace(/(\d),(\d)/g, "$1.$2");
/** Every word has to be found; one that is a size, such as M4 or 608, chooses it. The best first. */
export function found(all: Family[], text: string, group = ""): { f: Family; size: string }[] {
  const words = plain(text).replace(/\b(din|iso|nema|asme|en)[\s-]+(?=[a-z]?\d)/g, "$1").split(/\s+/).filter(Boolean), out: { f: Family; size: string; score: number }[] = [];
  for (const f of all) {
    if (group && f.group !== group) continue;
    const name = plain(f.name), id = plain(f.id).replace(/[\s-]/g, ""), more = plain(`${f.group} ${f.words}`), said = more.replace(/\b(din|iso|nema|asme|en)[\s-]+(?=[a-z]?\d)/g, "$1");
    let size = "", score = 0;
    const ok = words.every((w) => {
      const s = w.replace(/^(m\d+(?:\.\d+)?)x\d.*$/, "$1"), one = s.length > 4 && s.endsWith("s") ? s.slice(0, -1) : s;
      const row = f.rows.find((r) => plain(r.size) === w || plain(r.size) === s) ?? f.rows.find((r) => plain(r.size).replace(/[\s-]/g, "") === s || (/\d/.test(s) && plain(r.size).split(/[\s-]/).includes(s)));
      if (row) { size = row.size; score += 3; return true; }
      if (id.includes(one)) { score += 4; return true; }
      if (name.split(/\s/).some((n) => n.startsWith(one))) { score += 3; return true; }
      if (name.includes(one)) { score += 2; return true; }
      if (said.includes(one) || more.includes(one)) { score += 1; return true; }
      return false;
    });
    if (ok) out.push({ f, size, score });
  }
  return (words.length ? out.sort((a, b) => b.score - a.score) : out).map(({ f, size }) => ({ f, size }));
}
