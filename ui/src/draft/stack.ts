/** Tolerance stack-up along a chain of sizes. */
export type Link = { name: string; /** 1 adds to the gap, -1 takes from it. */ way: 1 | -1; size: number; /** Signed deviations from the size. */ up: number; low: number; /** The tolerance came from the general note. */ general?: boolean; /** The part it belongs to. */ part?: string };
export type Stack = { nominal: number; worst: [number, number]; rss: [number, number]; middle: number; /** Plus and minus about the middle. */ spread: number; root: number; /** How much of the worst-case spread each link brings, 0 to 1. */ share: number[] };
/** Worst case adds every tolerance; root-sum-square takes them as independent. Uneven tolerances count from their middle. */
export function stack(chain: Link[]): Stack {
  if (!chain.length) throw new Error("A stack-up needs at least one size.");
  for (const l of chain) if (l.up < l.low) throw new Error(`The upper limit of ${l.name} is below its lower limit.`);
  const half = chain.map((l) => (l.up - l.low) / 2), nominal = chain.reduce((n, l) => n + l.way * l.size, 0), middle = chain.reduce((n, l) => n + l.way * (l.size + (l.up + l.low) / 2), 0);
  const spread = half.reduce((a, b) => a + b, 0), root = Math.sqrt(half.reduce((a, b) => a + b * b, 0));
  return { nominal, middle, spread, root, worst: [middle - spread, middle + spread], rss: [middle - root, middle + root], share: half.map((h) => (spread ? h / spread : 0)) };
}
/** Whether a gap stays where it has to be, and by how much it misses. */
export function verdict(s: Stack, need: [number | null, number | null]): { worst: boolean; rss: boolean; short: number } {
  const [lo, hi] = need, out = (r: [number, number]) => Math.max(lo === null ? -Infinity : lo - r[0], hi === null ? -Infinity : r[1] - hi), e = 1e-9; return { worst: out(s.worst) <= e, rss: out(s.rss) <= e, short: Math.max(0, out(s.worst)) };
}
