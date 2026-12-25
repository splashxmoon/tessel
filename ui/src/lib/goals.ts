/** What the design must do, as the core tells it, and how the panel says it. */

export type Standing = "pass" | "fail" | "unknown" | "stale" | "unchecked";
export type Goal = {
  /** Counted from 1, as in the script. */
  n: number; title: string; /** The limit in plain words. */ limit: string; part: string;
  /** The test that finds it; null when it is measured on the spot. */
  test: string | null; state: Standing;
  /** Nearer to its limit than the test can tell, or leaning on a guess. */
  close: boolean; figure: string; why: string; notes: string[];
};
/** How far a check is. The goals themselves are fetched when `rev` goes up. */
export type GoalsPoll = { running: boolean; progress: number; doing: string; error: string | null; rev: number };

const DOING: Record<string, string> = { motion: "Moving the parts", heat: "Working out the heat", stress: "Checking if it holds", shake: "Finding how it rings", buckle: "Checking if it folds", flow: "Running the wind tunnel" };
export const doing = (test: string) => DOING[test] ?? "Checking the goals";

export type Mark = { level: "good" | "warn" | "bad" | "none"; word: string };
/** The word for how a goal stands. Never by colour alone. */
export function mark(g: Pick<Goal, "state" | "close">): Mark {
  if (g.state === "pass") return g.close ? { level: "warn", word: "Too close" } : { level: "good", word: "Pass" };
  if (g.state === "fail") return { level: "bad", word: "Fail" };
  if (g.state === "unknown") return { level: "warn", word: "Unknown" };
  return { level: "none", word: g.state === "stale" ? "Out of date" : "Not checked" };
}

/** All of them in a line. Only a clear pass counts as met. */
export function summary(l: Goal[]): Mark & { about: string } {
  const met = l.filter((g) => g.state === "pass" && !g.close).length, n = (f: (g: Goal) => boolean) => l.filter(f).length;
  const rest = ([[n((g) => g.state === "fail"), "not met"], [n((g) => g.state === "pass" && g.close), "too close to be sure"], [n((g) => g.state === "unknown"), "unknown"], [n((g) => g.state === "stale"), "out of date"], [n((g) => g.state === "unchecked"), "not checked"]] as [number, string][]).filter((r) => r[0]);
  const level = met === l.length ? "good" : l.some((g) => g.state === "fail") ? "bad" : l.some((g) => mark(g).level === "warn") ? "warn" : "none";
  const about = rest.map(([k, what]) => `${k} ${what}`).join(", ");
  return { level, word: met === l.length ? (l.length === 1 ? "The goal is met" : `All ${l.length} goals are met`) : `${met} of ${l.length} met`, about: about && `${about}.` };
}

/** What to ask the agent for about the goals that are not clearly met. Null when there is nothing to change. */
export function repair(l: Goal[]): string | null {
  const open = l.filter((g) => g.state === "fail" || g.state === "unknown" || (g.state === "pass" && g.close));
  if (!open.length) return null;
  return `Change the design so that it meets these goals, and leave the goals as they are: ${open.map((g) => `"${g.title}" (${mark(g).word.toLowerCase()}${g.figure ? `, ${g.figure}` : ""})`).join("; ")}. Then check all goals.`;
}
