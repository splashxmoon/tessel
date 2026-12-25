/** Why something cannot be used now, and the one step that changes it. */
export type State = { locked: boolean; model: boolean; /** The script does not build. */ broken: boolean; parts: number; joints: boolean; goals: number; draft: boolean };
export type Fix = "stop" | "script" | "part" | "insert" | "design" | "choose" | { example: string };
export type Off = { why: string; fix: Fix; /** The words on the button. */ does: string };

export function why(a: { label: string; group: string }, s: State): Off {
  if (a.group === "Chosen part") return { why: "Choose a part first: click it in the view.", fix: "choose", does: "Choose a part" };
  if (s.locked) return { why: "The agent is working on the model.", fix: "stop", does: "Stop the agent" };
  if (!s.model) return s.broken ? { why: "The script does not build, so there is no model.", fix: "script", does: "Show the script" } : { why: "There is no model yet.", fix: "part", does: "Start a new part" };
  if (s.draft) return { why: "This works on the model, not on a drawing.", fix: "design", does: "Go to Design" };
  if (a.label === "Run the movement" && !s.joints) return { why: "Nothing moves in this model yet: no parts are joined by a hinge or slider.", fix: { example: "Crank press" }, does: "Open one that moves" };
  if (a.label === "Check all goals" && !s.goals) return { why: "This model has no goals yet.", fix: { example: "Shelf bracket" }, does: "Open one with goals" };
  if (s.parts < 2) return { why: "It needs two parts, and there is one.", fix: "insert", does: "Insert a model" };
  return { why: "It cannot be used here.", fix: "design", does: "Go to Design" };
}

/** The same for a whole panel: what holds it up, or null. */
export function held(s: State & { cut: boolean; explore: boolean }): { why: string; fix: Fix | "roll"; does: string } | null {
  if (s.locked) return { why: "The agent is working on the model. This goes on when it is done.", fix: "stop", does: "Stop the agent" };
  if (s.broken) return { why: s.model ? "The script does not build, so this is still the model from before." : "The script does not build, so there is nothing to check yet.", fix: "script", does: "Show the script" };
  if (!s.model) return { why: "The model is still being built. This opens as soon as it is there.", fix: "script", does: "" };
  if (s.cut && s.explore) return { why: "The model is rolled back, and exploring needs all of it.", fix: "roll", does: "Roll forward" };
  return null;
}
