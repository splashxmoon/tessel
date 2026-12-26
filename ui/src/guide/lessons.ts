/**
 * Short lessons in the real app. A lesson never does a step for a person and never holds the app: it watches what is
 * there and moves on once a step is done, however it was done. All of it is plain data, so it is tested without a window.
 */

/** What a lesson can see of the app. */
export type Seen = {
  /** The workspace: design, draft, print, or one of the tests. */
  mode: string;
  script: string; parts: number;
  /** Values of the sizes, in order. */
  sizes: number[];
  /** The tool in hand, by its id. */
  tool: string | null;
  /** Chosen parts and faces. */
  chosen: number; faces: number;
  /** No sketch, choosing its plane, or drawing; and how many things are drawn. */
  sketch: "none" | "plane" | "open"; drawn: number;
  /** Where in the versions the model stands. */
  version: number;
  /** Camera place, to know that the view was turned. */
  camera: string;
  holds: number; pushes: number;
  stress: "none" | "running" | "done";
  /** The number of the stress answer on show, so that an old one does not pass for a new one. */
  answer: number;
  slice: "none" | "running" | "done"; layer: number; layers: number;
  /** Files saved since the app opened. */
  saved: number;
  agentShown: boolean; signedIn: boolean; agent: "idle" | "working"; asked: number;
  /** Changes the agent has made to the model. */
  changes: number;
};
export type Step = {
  say: string;
  /** One more sentence for who wants to know why, or how else. */
  more?: string;
  /** What to point at, by selector; the first one that is there. */
  at?: string[];
  /** Whether it is done, from how things were when the step began and how they are. */
  done: (now: Seen, then: Seen) => boolean;
};
export type LessonId = "first" | "size" | "sketch" | "holds" | "print" | "agent";
export type Lesson = {
  id: LessonId; title: string; about: string; minutes: number;
  /** What is on the bed when it begins: an example by name, or only a coin, for scale. */
  start: { example: string } | "coin";
  steps: Step[];
  /** What to say at the end. */
  end: string;
};

/** A bed with one known thing on it. The coin is 23.25 mm across and 2.33 mm thick (European Central Bank, 1 euro). */
export const COIN = `// Your first part goes beside this 1 euro coin. It only shows how large things are: delete it when you like.
part("coin", cylinder(11.625, 2.33).move(-30, -20, 0), "#c9a24a");
not_printed("coin");
`;

const named = (label: string) => `[aria-label="${label}"]`;
const tool = (label: string) => [`.ribbon ${named(label)}`, named("Search everything")];
const count = (s: string, r: RegExp) => s.match(r)?.length ?? 0;
const more = (r: RegExp) => (now: Seen, then: Seen) => count(now.script, r) > count(then.script, r);

/** Holds and pushes, or its folded heading: it folds itself while an earlier answer is on show. */
const SETUP = ["#section-stress-setup", ".side .section:not([data-open]) > header"];

export const LESSONS: Lesson[] = [
  {
    id: "first", title: "Your first part", about: "A block with a hole and round edges, by hand", minutes: 2, start: "coin",
    end: "That is a real part, made by hand. Every step is in the history at the right, and every one can be undone.",
    steps: [
      { say: "Choose Box in the tools above.", more: "Each tool says what it wants next, just above the command box.", at: tool("Box"), done: (n, t) => n.tool === "BOX" || n.parts > t.parts },
      { say: "Set its sizes below, then press Done.", more: "Click somewhere on the bed first if you want it in another place. Return works too.", at: [".tool-bar"], done: (n, t) => n.parts > t.parts },
      { say: "Turn the view: drag with the mouse, or use two fingers.", more: "Scroll or pinch to zoom. F fits everything again.", at: [".stage"], done: (n, t) => n.camera !== t.camera },
      { say: "Choose Hole, then click the top of the block.", at: tool("Hole"), done: (n, t) => (n.tool === "HOLE" && n.faces > 0) || more(/\.(hole|screw_hole|counterbore|countersink)\(/g)(n, t) },
      { say: "Pick a screw or type a diameter, then press Done.", more: "With a screw such as M4 the size comes from the standard, so you need not look it up.", at: [".tool-bar"], done: more(/\.(hole|screw_hole|counterbore|countersink)\(/g) },
      { say: "Choose Round edges, click an edge or two, then press Done.", at: tool("Round edges"), done: more(/\.round_edges\(/g) },
    ],
  },
  {
    id: "size", title: "Change a size", about: "Sliders, exact numbers and undo", minutes: 1, start: { example: "Phone stand" },
    end: "A model remembers how it is made, so one size changes everything that depends on it.",
    steps: [
      { say: "Drag any slider under Sizes, and watch the stand follow.", at: ["#section-sizes", named("Side panel")], done: (n, t) => n.version !== t.version && n.sizes.some((v, i) => v !== t.sizes[i]) },
      { say: "Now click the number beside a slider, type another one and press Return.", more: "Use it when you know the size, such as the thickness of your phone.", at: ["#section-sizes .slider-value", "#section-sizes"], done: (n, t) => n.version !== t.version && n.sizes.some((v, i) => v !== t.sizes[i]) },
      { say: "Take it back with ⌘Z, or the arrow at the top.", more: "Under Versions you can go back to any earlier point.", at: [named("Undo")], done: (n, t) => n.version < t.version },
    ],
  },
  {
    id: "sketch", title: "Draw it, then pull it up", about: "A flat outline made into a solid", minutes: 2, start: "coin",
    end: "Any flat outline can become a part this way. Double-click a size in a sketch to change it later.",
    steps: [
      { say: "Choose Sketch in the tools above.", at: tool("Sketch"), done: (n) => n.sketch !== "none" },
      { say: "Choose Top, to draw as if looking down on the bed.", at: [".sketch-start li"], done: (n) => n.sketch === "open" },
      { say: "Choose Rectangle, then click two opposite corners.", more: "The rules that keep it square are added for you.", at: [`.ribbon ${named("Rectangle")}`, ".ribbon"], done: (n, t) => n.sketch === "open" && n.drawn > t.drawn },
      { say: "Under Extrude, give a height and press Finish.", more: "Revolve spins the outline around the green line instead.", at: [".sketch-ends", ".sketch-side"], done: (n, t) => n.sketch === "none" && /\bsketch\(/.test(n.script) && n.parts > t.parts },
    ],
  },
  {
    id: "holds", title: "Does it hold?", about: "Hold a bracket, push on it, read the answer", minutes: 2, start: { example: "Shelf bracket" },
    end: "A safety factor of 2 means it could take about twice that push. It is a sum on a solid part and no proof, so test anything that matters.",
    steps: [
      { say: "Open the workspace menu at the top, choose Simulate, then Stress.", at: [`.side ${named("Simulation")}`, ".workspace"], done: (n) => n.mode === "stress" },
      { say: "Under Holds and pushes, press Choose a held face, then click the flat back, where the wall is.", more: "Turn the view to reach the back.", at: SETUP, done: (n) => n.holds > 0 },
      { say: "Say where it is pushed: press Add a push, then click the top near the front.", more: "Type how hard. 100 N is about 10 kg.", at: SETUP, done: (n) => n.pushes > 0 },
      { say: "Press the button at the foot of the panel, and wait for the answer.", at: [".side .panel-foot"], done: (n, t) => n.stress === "done" && n.answer !== t.answer },
      { say: "Read the safety factor, and turn the view to find the most worked spot.", more: "Red is where it is worked hardest.", at: ["#section-stress-result"], done: (n, t) => n.camera !== t.camera },
    ],
  },
  {
    id: "print", title: "Print or export", about: "From the model to layers, or to a file", minutes: 2, start: { example: "Phone stand" },
    end: "3MF is best for slicers, STEP for other CAD programs. With a Bambu Lab printer you can also send it from here.",
    steps: [
      { say: "Open the workspace menu at the top and choose Print.", at: [".workspace"], done: (n) => n.mode === "print" },
      { say: "Check that the printer and material are yours, then press Slice.", at: [".side.print .next"], done: (n) => n.slice === "done" },
      { say: "Drag the slider below to look through the layers.", at: [".layer-bar"], done: (n) => n.layers > 0 && n.layer < n.layers },
      { say: "Save it: open the menu with the file name and choose Export 3MF.", more: "Nothing is sent to a printer in this lesson.", at: [".file-menu .ui-button"], done: (n, t) => n.saved > t.saved },
    ],
  },
  {
    id: "agent", title: "Work with an agent", about: "Ask for a change, watch it, keep it or take it back", minutes: 2, start: { example: "Phone stand" },
    end: "You stay in charge: you can stop the agent at any time, and undo takes back what it did.",
    steps: [
      { say: "Show the agent with ⌘B.", at: [named("Show the agent")], done: (n) => n.agentShown },
      { say: "Sign in with the Claude or ChatGPT plan you have.", more: "No plan? Leave this lesson. Everything else in Tessel works without an agent.", at: [".connect", ".who"], done: (n) => n.signedIn },
      { say: "Ask for a change, such as “Add a slot for the charging cable”, and send it.", at: [".composer"], done: (n, t) => n.agent === "working" || n.asked > t.asked },
      { say: "Watch it work. Stop is always there, below the model.", more: "It writes the same script you can read under Script.", at: [".live-bar"], done: (n) => n.agent === "idle" },
      { say: "Take its change back with ⌘Z, and bring it again with ⇧⌘Z.", at: [named("Undo")], done: (n, t) => n.version < t.version },
    ],
  },
];
export const lessonOf = (id: string | null | undefined) => LESSONS.find((l) => l.id === id) ?? null;

/** Where a person is in each lesson. A number is the next step; "done" is all of them. */
export type Progress = Partial<Record<LessonId, number | "done">>;
export type Running = { id: LessonId; step: number; /** How things were when this step began. */ then: Seen } | null;

export const begin = (id: LessonId, p: Progress, now: Seen): NonNullable<Running> => {
  const at = p[id];
  return { id, step: typeof at === "number" ? at : 0, then: now };
};
/** Moves on when the step on show is done. The same object back means nothing changed. */
export function watch(r: NonNullable<Running>, now: Seen): NonNullable<Running> {
  const l = lessonOf(r.id)!, s = l.steps[r.step];
  return s && s.done(now, r.then) ? { ...r, step: r.step + 1, then: now } : r;
}
export const over = (r: NonNullable<Running>) => r.step >= lessonOf(r.id)!.steps.length;
/** The lesson to offer next: the first that is not finished, one that was left half way before all others. */
export const next = (p: Progress): Lesson | null => LESSONS.find((l) => typeof p[l.id] === "number" && p[l.id] !== 0) ?? LESSONS.find((l) => p[l.id] !== "done") ?? null;
