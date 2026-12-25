import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { EmptyState } from "@/components/ui/empty-state";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Spinner } from "@/components/ui/spinner";
import { TextField } from "@/components/ui/text-field";
import { Tooltip } from "@/components/ui/tooltip";
import { Chat, type Idea, type Queued } from "@/components/Chat";
import { useDrafts } from "@/components/Chats";
import { attach, attachPicture, MOST } from "@/lib/attach";
import { cap, DesignPanel, type Tab } from "@/components/DesignPanel";
import { FlowPanel, type Flags, type Run } from "@/components/FlowPanel";
import { Icons } from "@/components/icons";
import { Import, type Job } from "@/components/Import";
import { MenuAt, PartBar, PartDialogs, useParts } from "@/components/Parts";
import { TestHead } from "@/components/Simulate";
import { AirChoice, FastPanel } from "@/components/FastPanel";
import { EnginePanel } from "@/components/EnginePanel";
import { GoalsPanel } from "@/components/GoalsPanel";
import { MotionPanel } from "@/components/MotionPanel";
import { StressPanel } from "@/components/StressPanel";
import { ExplorePanel } from "@/components/ExplorePanel";
import { PrintPanel } from "@/components/PrintPanel";
import { MakeHead, MakePanel } from "@/components/MakePanel";
import { Edge, Palette, Shortcuts, type Action } from "@/components/Shell";
import { ChosenBar, CommandLine, Ribbon, ToolBar, useTools, type Tools } from "@/components/Tools";
import { TOOLS } from "@/lib/tools";
import { Configs } from "@/components/Configs";
import { LayerBar, LiveBar, LOOKS, PaintKey, PAINTS, ViewBar, type Eyes } from "@/components/ViewBar";
import { beside, pivot, UNDONE } from "@/lib/edits";
import * as C from "@/lib/configs";
import { insert } from "@/lib/insert";
import { heard, load as loadKeys } from "@/lib/keys";
import { carryCut } from "@/lib/history";
import { curves, fileName, isCad, isForeign, isModel } from "@/lib/cad";
import { useWork } from "@/lib/useWork";
import * as V from "@/lib/versions";
import { extras, layOut, read as readSettings, tests as testSettings } from "@/lib/settings";
import { COMPUTER, hear, isMac } from "@/lib/platform";
import { feed, forget, nextFeed } from "@/lib/feed";
import { WorkBar, WorkDialogs } from "@/components/Work";
import { Compare, CompareKey } from "@/components/Versions";
import { usePlate } from "@/lib/plate";
import type { Folded, HeatReport, Shaken } from "@/components/StressMore";
import type { Goal } from "@/lib/goals";
import { askOf, atWork, heatAsk, heldBack, isTest, missing, shakeAsk, SIMS, TESTS, type SimId, type TestId } from "@/lib/sim";
import { stressStore } from "@/lib/stressview";
import { Player, readTrack, Turning, type Spinner as Turner, type MotionReport, type MotionState } from "@/lib/motion";
import { engineAsk, type EngineAnswer, type EngineSetup, type EngineState } from "@/lib/engine";
import { FAST, fastAsk, type FastAnswer } from "@/lib/fast";
import { flowStore } from "@/lib/flowview";
import { useSim } from "@/lib/useSim";
import { bin, bye, bytes, call, DEFAULTS, handed, inApp, keep, openUrl, recall, pickOpen, pickSave, reveal, tone, type Account, type Attached, type ChatItem, type Check, type ModelInfo, type Param, type Poll, type Prefs, type Skill, type Start } from "@/lib/api";
import { Viewport, type Camera, type From, type Handle, type Mode, type Unit } from "@/lib/viewport";
import type { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { blank, COMMANDS, Engine, type Doc } from "@/draft/commands.ts";
import { DraftView } from "@/draft/DraftView";
import { readDxf, toSolid, views, writeDxf } from "@/draft/files.ts";
import { refresh } from "@/draft/views.ts";
import { Sketching, type Session } from "@/sketch/Sketching";

const NEW = `// A new part. Sizes in millimetres.
let width = param("width", 40.0, 10.0, 120.0);
let depth = param("depth", 30.0, 10.0, 120.0);
let height = param("height", 12.0, 2.0, 80.0);
let hole = param("hole", 6.0, 0.0, 20.0);

let body = rounded_box(width, depth, height, 4);
if hole > 0.0 { body -= cylinder(hole / 2, height + 2).move(0, 0, -1); }
body
`;
const PANELS = { left: 346, right: 326, wide: 460, showLeft: true, showRight: true };
const EYES: Eyes = { look: "edges", flat: false, sizes: false, measure: false, cut: 1, axis: "y", cutting: false, by: null, paint: "none" };
const plain = (p: string | null) => p ? fileName(p).replace(/\.(tessel|rhai|dxf|step|stp|stl|3mf|obj|ply|off|amf|glb|gltf|svg)$/i, "") : undefined;
const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** What the drawing looks like, for an agent to see. */
function picture() {
  const from = document.querySelector<HTMLCanvasElement>(".draft-canvas");
  if (!from) return "";
  const k = Math.min(1, 1600 / from.width), to = document.createElement("canvas");
  to.width = from.width * k;
  to.height = from.height * k;
  const g = to.getContext("2d")!;
  g.fillStyle = document.documentElement.classList.contains("dark") ? "#17181c" : "#f4f5f8";
  g.fillRect(0, 0, to.width, to.height);
  g.drawImage(from, 0, 0, to.width, to.height);
  return to.toDataURL("image/png");
}

export function App() {
  const [boot, setBoot] = useState<Start | null>(null), boot_ = useRef<Start | null>(null);
  /** Why Tessel did not start. */
  const [down, setDown] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("design");
  const [script, setScript] = useState("");
  /** Where the model is rolled back to in the script, or null for all of it. The script itself is never touched by it. */
  const [cut, setCut] = useState<number | null>(null);
  const [model, setModel] = useState<ModelInfo | null>(null);
  const [rev, setRev] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [check, setCheck] = useState<Check | null>(null);
  const [prefs, setPrefsState] = useState<Prefs>(DEFAULTS);
  const [accounts, setAccounts] = useState<Account[] | null>(null);
  const [showAccounts, setShowAccounts] = useState(false);
  const [poll, setPoll] = useState<Poll | null>(null);
  const [items, setItems] = useState<ChatItem[]>([]);
  const [draft, setDraft] = useState("");
  const [toast, setToast] = useState<{ text: string; bad?: boolean; path?: string; id: number } | null>(null);
  const [layers, setLayers] = useState(0);
  const [layer, setLayerState] = useState(0);
  const [flags, setFlagsState] = useState<Flags>({ streams: true, plane: true, pressure: true });
  const [plane, setPlaneState] = useState(0.5);
  const [eyes, setEyesState] = useState<Eyes>(EYES);
  const [tab, setTab] = useState<Tab>("sizes");
  /** The line of the script being pointed out. */
  const [row, setRow] = useState<number | null>(null);
  useEffect(() => setRow(null), [script]);
  const [panels, setPanelsState] = useState(() => ({ ...PANELS, ...recall<Partial<typeof PANELS>>("panels", {}) }));
  const [vw, setVw] = useState(innerWidth);
  useEffect(() => { const f = () => setVw(innerWidth); addEventListener("resize", f); return () => removeEventListener("resize", f); }, []);
  const [sizing, setSizing] = useState(false);
  const [sel, setSelState] = useState<number[]>([]);
  const part = sel.at(-1) ?? -1;
  const setSel = (l: number[]) => setSelState(l);
  const setPart = (i: number) => setSelState(i < 0 ? [] : [i]);
  /** Parts to choose by name once the next build is in. */
  const want = useRef<string[] | null>(null);
  const [handle, setHandle] = useState<Handle>("move");
  const [snap, setSnapState] = useState(() => recall("snap", true));
  const [unit, setUnitState] = useState<Unit>(() => recall("unit", "mm"));
  const [cams, setCams] = useState<{ name: string; cam: Camera }[]>(() => recall("views", []));
  const [menu, setMenu] = useState<{ x: number; y: number; items: DropdownMenuItem[]; label: string } | null>(null);
  /** How far the parts are pulled apart, for looking. */
  const [apart, setApart] = useState(0);
  const [table, setTable] = useState(false);
  /** The files of other programs being opened, one after another. */
  const [cads, setCads] = useState<Job[]>([]);
  /** Two versions held against each other in the view. */
  const [versus, setVersus] = useState<V.Compared | null>(null);
  const [naming, setNaming] = useState<{ cam: Camera; name: string; at: number | null } | null>(null);
  /** The colours on the model: from and to, and the thinnest wall found. */
  const [range, setRange] = useState<Record<string, [number, number]>>({ thickness: [0, 4], draft: [1, 0], curve: [0, 1] }), [thin, setThin] = useState<{ rev: number; all: Float32Array[]; least: number } | null>(null);
  useEffect(() => { loadKeys(); }, []);
  const [grab, setGrab] = useState<[number, number, number] | null>(null);
  const [hidden, setHiddenState] = useState<number[]>([]);
  const [base, setBase] = useState<Record<string, number>>({});
  const [recent, setRecent] = useState<string[]>(() => recall("recent", []));
  const [runs, setRuns] = useState<Run[]>([]);
  const [queued, setQueued] = useState<Queued[]>([]);
  const [files, setFiles] = useState<Attached[]>([]);
  const [adding, setAdding] = useState(0);
  const [skills, setSkills] = useState<Skill[]>([]);
  const [asking, setAsking] = useState(false);
  const [keys, setKeys] = useState(false);
  const [dropping, setDropping] = useState(false);
  const [ghost, setGhost] = useState<{ engine: Engine; line: string } | null>(null);
  const [theme, setTheme] = useState<string>(() => localStorage.getItem("theme") ?? "system");
  const [work, setWork] = useState<Poll["chat"]["live"]>(null);
  const [grid, setGrid] = useState(() => recall("grid", true));
  const [flowRev, setFlowRev] = useState(-1);
  /** The test last looked at. */
  const [test, setTest] = useState<TestId>("flow");
  /** The Print tab shows how a shop would make it, on the model as designed. */
  const [making, setMaking] = useState(false);
  useEffect(() => { if (isTest(mode)) setTest(mode); }, [mode]);
  const [dark, setDark] = useState(document.documentElement.classList.contains("dark"));
  const [engine] = useState(() => { const e = new Engine(); e.model = (job) => call("drawing", job); return e; });
  const [, sketched] = useState(0);
  const [plan, setPlan] = useState<string | null>(null);
  /** The sketch being drawn on a plane or a face: null when there is none, without a session while its plane is chosen. */
  const [sketchOn, setSketchOn] = useState<{ session: Session | null } | null>(null);
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<Viewport | null>(null);
  const live = useRef({ mode: "design" as Mode, tools: null as Tools | null, menu: (_i: number, _x: number, _y: number) => {}, handle: (_k: Handle, _v: [number, number, number], _d: boolean) => {}, script: "", prefs: DEFAULTS, rev: 0, items: 0, chatRev: 0, field: 0, flown: 0, /** The fast air has the view. */ swift: false, strained: "", flowing: false, slicing: false, polling: false, drawn: 0, frame: 0, shown: false, phase: "", name: "Claude", asked: "", line: "", version: "", tested: "", chat: "", newBed: () => {}, /** The drawing, until it is kept. */ doc: null as Doc | null, /** Settings that wait for their model to be built. */ after: null as (() => void) | null, settling: null as Record<string, unknown> | null, /** Opens files the computer hands over. */ take: (_l: string[]) => {}, /** When a key with ⌘ was last pressed here. */ keyed: 0 });
  /** The agent's drawing as it grows, one command at a time. */
  const sketch = useRef<{ engine: Engine; text: string; at: number; whole: boolean } | null>(null);
  live.current.script = script;
  live.current.mode = mode;
  live.current.prefs = prefs;

  const say = useCallback((t: string, bad = false, at?: string) => setToast({ text: t, bad, path: at, id: Date.now() }), []);
  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.bad ? 9000 : 4500);
    return () => clearTimeout(t);
  }, [toast]);
  const proj = useWork({ script, cut, say, view }), path = proj.path;
  live.current.version = V.now(proj.tree)?.label ?? "";

  const bed = usePlate({ rev, on: mode === "print" && !making, prefs, machine: boot?.machines.find((m) => m.name === prefs.machine), view, say });
  const [each, setEach] = useState<[number, number][]>([]);
  live.current.newBed = bed.reset;
  // Slicing something that has since been moved shows the wrong thing.
  useEffect(() => { if (bed.moved && layers) { setLayers(0); view.current?.setPaths(null); } }, [bed.moved]); // eslint-disable-line

  // ---- Building ----

  const [tick, setTick] = useState(0);
  const building = useRef<{ busy: boolean; next: (() => void) | null }>({ busy: false, next: null });
  /** One build at a time; only the latest request waits its turn. */
  const build = useCallback((src: string, opts: { set?: Record<string, number>; fit?: boolean; keep?: string; fresh?: boolean; back?: string; backCut?: number | null; /** Rolled back to here; left out, the whole script is built. */ cut?: number | null } = {}) => {
    const upto = opts.cut ?? null;
    setCut(upto);
    setVersus(null);
    trying.current.id++;
    trying.current.next = null;
    let left = 3;
    const run = async () => {
      building.current.busy = true;
      try {
        const r = await call<{ rev: number; model: ModelInfo }>("build", { script: src, set: opts.set ?? {}, ...(upto !== null && { upto: bytes(src.slice(0, upto)) }) });
        const data = await bin("mesh");
        view.current?.setModel(data, r.model.parts.map((p) => p.color), r.model.min, r.model.max, !!opts.fit);
        live.current.rev = r.rev;
        live.current.shown = false;
        // The colours belong to the shape that was checked.
        view.current?.setStress(null);
        live.current.strained = "";
        if (opts.fresh) { stressStore.reset(); setBase(Object.fromEntries(r.model.params.map((p) => [p.name, p.value]))); setHiddenState([]); setSelState([]); setApart(0); }
        // Parts are known by their place, so a different set starts visible.
        else setHiddenState((h) => { const l = h.filter((i) => i < r.model.parts.length); view.current?.setHidden(l); return l; });
        // After an edit, the parts it made or changed stay chosen.
        const names = r.model.parts.map((p) => p.name.toLowerCase());
        if (want.current) { const w = want.current.map((n) => n.toLowerCase()); setSelState(names.flatMap((n, i) => (w.includes(n) ? [i] : []))); want.current = null; }
        else if (!opts.fresh) setSelState((l) => l.filter((i) => i < names.length));
        setGrab(null);
        // A drag in progress must not reset the slider under the pointer.
        if (!opts.set) setModel(r.model);
        setRev(r.rev);
        setError(null);
        setLayers(0);
        view.current?.setPaths(null);
        if (opts.keep) {
          const id = proj.add(src, opts.keep, upto);
          // A picture, once the camera has come to rest.
          if (id) setTimeout(() => { if (live.current.rev === r.rev) proj.shot(id); }, 750);
        }
      } catch (e) {
        // Cut short, by work that was opening: once more, unless something newer waits.
        if (text(e) === "superseded") { if (!building.current.next && left-- > 0) building.current.next = run; return; }
        // A change made by hand that cannot be built is taken back.
        if (opts.back !== undefined && live.current.script === src) { want.current = null; view.current?.endTrial(); setScript(opts.back); setCut(opts.backCut ?? null); setTick((t) => t + 1); say(`That cannot be done here: ${text(e)}`, true); }
        else setError(text(e));
      } finally {
        building.current.busy = false;
        const n = building.current.next;
        building.current.next = null;
        if (n) n(); else live.current.after?.();
      }
    };
    if (building.current.busy) building.current.next = run;
    else void run();
  }, [say]);
  /** What the tools see: the script as far as it is built, and what comes after. */
  const shown = cut === null ? script : script.slice(0, cut), rest = cut === null ? "" : script.slice(cut);
  /** What a tool in hand would make, on screen only. */
  const trying = useRef<{ id: number; busy: boolean; next: (() => void) | null }>({ id: 0, busy: false, next: null });
  const trial = (made: string, done: (error: string | null) => void) => {
    setVersus(null);
    const id = ++trying.current.id, src = made + rest;
    const run = async () => {
      trying.current.busy = true;
      try {
        const m = await call<ModelInfo>("try", { script: src, ...(rest && { upto: bytes(made) }) }), data = await bin("try");
        if (id === trying.current.id) { view.current?.setModel(data, m.parts.map((p) => p.color), m.min, m.max, false, true); done(null); }
      } catch (e) {
        if (id === trying.current.id && text(e) !== "superseded") { view.current?.endTrial(); done(text(e)); }
      } finally {
        trying.current.busy = false;
        const n = trying.current.next;
        trying.current.next = null;
        n?.();
      }
    };
    if (trying.current.busy) trying.current.next = run; else void run();
  };
  const restore = () => { trying.current.id++; trying.current.next = null; view.current?.endTrial(); };
  const load = useCallback((src: string, label: string) => {
    proj.hold();
    setScript(src);
    live.current.newBed();
    build(src, { fit: true, keep: label, fresh: true });
  }, [build]);
  const typing = useRef(0);
  const edit = (src: string) => {
    setScript(src);
    clearTimeout(typing.current);
    typing.current = window.setTimeout(() => build(src, { keep: "Edited the script" }), 450);
  };
  const commit = async (p: Param, value: number) => {
    // A size that the configuration in use sets is changed there.
    const t = C.read(script), own = t.ok && t.table ? C.valueOf(t.table, t.table.active, p.name) : null;
    if (typeof own === "string") return say(`"${p.name}" is worked out as ${own} in this configuration. Change it in the table.`, true);
    if (own !== null && t.ok && t.table) return change(C.write(script, C.set(t.table, t.table.active, p.name, value)), `${cap(p.name)} ${+p.value.toFixed(3)} → ${+value.toFixed(3)} in ${t.table.active}`);
    const baked = await call<string | null>("bake", { script, name: p.name, value, whole: p.whole });
    if (baked === null) return say(`"${p.name}" is worked out in the script, so change it there.`, true);
    setScript(baked);
    const n = (v: number) => +v.toFixed(3);
    build(baked, { cut: carryCut(script, baked, cut), keep: `${cap(p.name)} ${n(p.value)} → ${n(value)}` });
  };
  const reset = async () => {
    let src = script;
    const t = C.read(src);
    let table = t.ok ? t.table : null;
    for (const p of model?.params ?? []) if (base[p.name] !== undefined && base[p.name] !== p.value) if (table && typeof C.valueOf(table, table.active, p.name) === "number") table = C.set(table, table.active, p.name, base[p.name]); else src = (await call<string | null>("bake", { script: src, name: p.name, value: base[p.name], whole: p.whole })) ?? src;
    if (table) src = C.write(src, table);
    setScript(src);
    build(src, { keep: "Sizes reset", cut: carryCut(script, src, cut) });
  };
  /** A control's change: into the script, built, and kept as a version. */
  const change = (src: string, label: string, pick?: string[], at = carryCut(script, src, cut)) => {
    if (src === script) return;
    want.current = pick ?? null;
    setScript(src);
    build(src, { keep: label, back: error ? undefined : script, backCut: cut, cut: at });
  };
  /** The same from a tool, which sees the script as far as it is built. */
  const shape = (src: string, label: string, pick?: string[]) => {
    if (src === shown) return cut === null ? undefined : say("That has to wait: it is still being made here. Roll forward first.", true);
    change(src + rest, label, pick, cut === null ? null : src.length);
  };
  /** Builds the model up to a step, or all of it. The script stays as it is. */
  const roll = (to: number | null) => { if (to !== cut || error) { setSelState([]); build(script, { cut: to }); } };
  const goTo = (id: string) => {
    if (!proj.has(id)) return;
    clearTimeout(typing.current);
    proj.hold();
    const v = proj.go(id);
    if (!v) return;
    setScript(v.script);
    build(v.script, { cut: v.cut });
  };
  const travel = (d: number) => { const v = d < 0 ? proj.undo : proj.redo; if (v) goTo(v.id); };
  /** What two versions differ by, on the model. */
  const showVersus = (c: V.Compared) => void bin("work:versus").then((data) => { restore(); tools.close(); setMode("design"); setSelState([]); view.current?.setModel(data, c.colors ?? [], c.min!, c.max!, false, true); setVersus(c); }, (e) => say(text(e), true));
  const endVersus = () => { restore(); setVersus(null); };
  useEffect(() => { if (versus && mode !== "design") endVersus(); }, [mode]); // eslint-disable-line
  /** Puts opened work on the screen, with its drawing and its settings. */
  const adopt: typeof proj.hands.current.adopt = (w, label) => {
    const l = live.current, kept = w.drawing as Doc | null, doc = kept && Array.isArray(kept.ents) && Array.isArray(kept.layers) ? { ...blank(), ...kept } : blank();
    // As it was, until the model it belongs to is built.
    l.settling = w.settings;
    engine.load(doc);
    l.doc = null;
    setPlan(null); setSketchOn(null); setRuns([]);
    const set = readSettings(w.settings, boot_.current?.machines.map((m) => m.name) ?? [], DEFAULTS);
    l.newBed();
    if (set.plan) layOut(bed, set.plan, set.extras);
    if (w.settings) { const { machine, material, slice, flow } = set; setPrefs({ ...(machine && { machine }), ...(material && { material }), ...(slice && { slice }), ...(flow && { flow }) }); }
    l.after = () => {
      l.after = null; l.settling = null;
      // Development only: holds and pushes in the address go before those of the project.
      if (set.stress && !(import.meta.env.DEV && /push=|floor/.test(location.hash))) { stressStore.set(set.stress.setup); stressStore.warm(set.stress.heat); stressStore.turn(set.stress.turns); }
    };
    setScript(w.script);
    build(w.script, { fit: true, keep: label, fresh: true, cut: w.cut });
  };

  // ---- Start ----

  const setPrefs = useCallback((p: Partial<Prefs>) => {
    setPrefsState((old) => {
      const next = { ...old, ...p };
      void call("prefs", { prefs: next });
      return next;
    });
  }, []);
  const findAccounts = useCallback(async () => {
    const list = await call<Account[]>("accounts").catch(() => [] as Account[]);
    setAccounts(list);
    const now = live.current.prefs.account;
    if (!list.some((a) => a.id === now && a.ready)) {
      const first = list.find((a) => a.ready);
      if (first) setPrefs({ account: first.id, model: "" });
    }
  }, [setPrefs]);
  useEffect(() => {
    const v = (view.current = new Viewport(host.current!));
    // Development only: checks drive the view the way a pointer would.
    if (import.meta.env.DEV) Object.assign(window, { tessel: { view: v, script: () => live.current.script, load: (src: string) => load(src, "Opened for a check") } });
    v.onPick = (i, add) => {
      if (live.current.mode !== "design") return;
      // A tool that joins or spaces out parts collects them with each click.
      if (live.current.tools?.tool?.need === "parts") add = true;
      setSelState((l) => (i < 0 ? (add ? l : []) : !add ? [i] : l.includes(i) ? l.filter((j) => j !== i) : [...l, i]));
    };
    v.onMenu = (i, x, y) => live.current.menu(i, x, y);
    v.onSpot = (s, add) => live.current.tools?.onSpot(s, add);
    v.onBox = (parts, spots, add) => live.current.tools?.onBox(parts, spots, add);
    v.onPiece = (list) => live.current.tools?.onPiece(list);
    v.onPlace = (at) => live.current.tools?.setAt(at);
    v.onHandle = (kind, value, done) => live.current.handle(kind, value, done);
    void call<Start>("start").then((s) => {
      setBoot(s);
      boot_.current = s;
      let doc = engine.doc, wait = 0;
      engine.listen(() => {
        sketched(engine.version);
        if (engine.doc === doc) return;
        doc = live.current.doc = engine.doc;
        clearTimeout(wait);
        wait = window.setTimeout(() => { const d = live.current.doc; if (d) void call("keep_drawing", { doc: d }).then(() => { if (live.current.doc === d) live.current.doc = null; proj.touch(); }, (e) => say(text(e), true)); }, 800);
      });
      // "opus" and "sonnet" still mean 5.5 to Claude Code; a choice saved by those names moves to 5.6.
      const newer: Record<string, string> = { opus: "claude-opus-5-6", sonnet: "claude-sonnet-5-6" };
      if (s.prefs) setPrefsState({ ...DEFAULTS, ...s.prefs, model: newer[s.prefs.model ?? ""] ?? s.prefs.model ?? DEFAULTS.model, slice: { ...DEFAULTS.slice, ...s.prefs.slice }, flow: { ...DEFAULTS.flow, ...s.prefs.flow } });
      // Files it was started with open on top of where it was left.
      const ask = () => void handed().then((l) => live.current.take(l), () => {});
      proj.begin().then(() => { ask(); hear("opened", ask); }, (e) => setDown(text(e)));
      void findAccounts();
      if (s.printer.printer?.has_code) void call("printer_connect", { printer: null }).catch(() => {});
    }).catch((e) => setDown(text(e)));
    return () => { v.dispose(); view.current = null; };
  }, []); // eslint-disable-line

  // ---- Panels and looking ----

  const wide = mode === "design" && (tab === "script" || tab === "help");
  // The model always keeps some room: panels give way in a small window.
  const room = vw - 484 - 52, left = panels.showRight ? Math.max(290, Math.min(panels.left, room - 298)) : panels.left;
  const right = Math.max(298, Math.min(wide ? panels.wide : panels.right, room - (panels.showLeft ? left : 0)));
  const space = { left: panels.showLeft ? left + 26 : 0, right: panels.showRight ? right + 26 : 0 };
  const setPanels = (p: Partial<typeof PANELS>, done = true) => setPanelsState((o) => { const n = { ...o, ...p }; if (done) keep("panels", n); return n; });
  useEffect(() => { view.current?.setInset(space.left, space.right); }, [space.left, space.right]);
  const setEyes = (e: Partial<Eyes>) => setEyesState((o) => ({ ...o, ...(e.cutting !== undefined && { cut: e.cutting ? 0.5 : 1, by: null }), ...e }));
  useEffect(() => { view.current?.setLook(eyes.look); }, [eyes.look]);
  useEffect(() => { view.current?.setFlat(eyes.flat); }, [eyes.flat]);
  useEffect(() => { view.current?.setSizes(eyes.sizes); }, [eyes.sizes]);
  useEffect(() => { view.current?.setMeasure(eyes.measure); }, [eyes.measure]);
  useEffect(() => { view.current?.setSection(eyes.by === "pick" ? 1 : eyes.cut, eyes.axis); }, [eyes.cut, eyes.axis, eyes.by]);
  useEffect(() => {
    const b = eyes.cutting && mode === "design" && eyes.by && eyes.by !== "pick" ? eyes.by : null, k = b?.flip ? -1 : 1;
    view.current?.setSlab(b && { p: b.p.map((v, i) => v + b.n[i] * (b.off + 0.01 * k)) as [number, number, number], n: b.n.map((v) => v * k) as [number, number, number] });
  }, [eyes.cutting, eyes.by, mode, rev]);
  useEffect(() => { view.current?.setExplode(mode === "design" && model && apart ? model.explode.map((g) => g.map((v) => v * apart) as [number, number, number]) : []); }, [apart, model, mode, rev]);
  useEffect(() => { view.current?.setRefs(model?.extra.refs ?? []); }, [model]);
  // Colours over the surface belong to the shape as it is now.
  useEffect(() => {
    const v = view.current, k = mode === "design" ? eyes.paint : "none", r = range[k] ?? [0, 1];
    if (!v || !rev) return;
    if (k !== "thickness" || thin?.rev === rev) return v.paint(k, thin?.all ?? null, r[0], r[1]);
    let on = true;
    void bin("thickness").then((data) => {
      if (!on) return;
      const n = new Uint32Array(data), f = new Float32Array(data), all: Float32Array[] = [];
      let least = Infinity;
      for (let p = 0, at = 1; p < n[0]; p++) { const c = n[at++], l = f.subarray(at, at + c); at += c; all.push(l); for (const x of l) if (x > 0 && x < least) least = x; }
      setThin({ rev, all, least });
    }).catch((e) => on && say(text(e), true));
    return () => { on = false; };
  }, [eyes.paint, range, thin, rev, mode]); // eslint-disable-line
  useEffect(() => { view.current?.setGrid(grid); keep("grid", grid); }, [grid]);
  useEffect(() => { view.current?.choose(mode === "design" ? sel : []); }, [sel, mode, rev]);
  useEffect(() => { view.current?.setUnit(unit); keep("unit", unit); }, [unit]);
  useEffect(() => { keep("snap", snap); }, [snap]);
  const setHidden = (l: number[]) => { setHiddenState(l); view.current?.setHidden(l); };
  const remember = useCallback((p: string) => setRecent((o) => { const n = [p, ...o.filter((x) => x !== p)].slice(0, 8); keep("recent", n); return n; }), []);

  useEffect(() => { view.current?.setMode(mode === "print" && making ? "design" : mode); }, [mode, making]);
  // Parts that turn in the wind: those chosen, as far as this model has them, seen turning in the view.
  const [chosen, setChosen] = useState<Turner[]>([]), [fast, setFast] = useState(false), [gaps, setGaps] = useState(1);
  const [where, setWhere] = useState<{ name: string; centre: Turner["axis"]; thin: Turner["axis"] }[]>([]);
  const spinners = useMemo(() => chosen.filter((s) => where.some((p) => p.name === s.name)), [chosen, where]);
  useEffect(() => {
    if (mode !== "flow" || !model) return;
    let off = false;
    void call<{ parts: { name: string; lo: number[]; hi: number[]; centre: Turner["axis"] }[] }>("facts").then((f) => {
      if (!off) setWhere(f.parts.map((p) => { const d = p.hi.map((v, k) => v - p.lo[k]), k = d.indexOf(Math.min(...d)); return { name: p.name, centre: p.centre.map((v) => +v.toFixed(3)) as Turner["axis"], thin: [0, 1, 2].map((i) => +(i === k)) as Turner["axis"] }; }));
    }, () => {});
    return () => { off = true; };
  }, [mode, rev, model]);
  const { direction, cells, ground } = prefs.flow;
  // Said before the run, not found out by waiting.
  useEffect(() => {
    if (mode !== "flow" || !model) return;
    let off = false;
    const t = setTimeout(() => void call<number>("flow_ahead", { settings: live.current.prefs.flow }).then((n) => { if (!off) setGaps(n); }, () => { if (!off) setGaps(1); }), 300);
    return () => { off = true; clearTimeout(t); };
  }, [mode, rev, model, direction, cells, ground]);
  // The movement: its report and track once a run, and the clock the view plays them from.
  const ran = useSim("motion", poll?.sims.motion, async (report: MotionReport) => ({ report, track: readTrack(await bin("motion"), report.track) }));
  const moves = ran && poll?.sims.motion.fits ? ran : null, names = model?.parts.map((p) => p.name).join("\n");
  const player = useMemo(() => (moves && names !== undefined ? new Player(moves.track, names.split("\n")) : null), [moves, names]);
  const motion: MotionState | null = poll ? { ...poll.sims.motion, report: ran?.report ?? null, track: ran?.track ?? null } : null;
  useEffect(() => {
    view.current?.setMover(mode === "motion" ? player : mode === "flow" && spinners.length && names !== undefined ? new Turning(spinners, names.split("\n")) : null);
    return () => { player?.pause(); view.current?.setMover(null); };
  }, [mode, player, spinners, names, rev]);
  // The jet engine: where it runs, what is known of it, and the last answer.
  const [engineAt, setEngineAt] = useState({ altitude_m: 0, mach: 0, throttle: 1 }), [engineSetup, setEngineSetup] = useState<EngineSetup>({ axis: "", technology: "", inputs: {} });
  const burnt = useSim("engine", poll?.sims.engine, (r: EngineAnswer) => r);
  const jet: EngineState | null = poll ? { ...(burnt ?? { report: null }), running: poll.sims.engine.running, error: poll.sims.engine.error } : null;
  const fire = () => sim("engine", engineAsk(engineAt, engineSetup));
  // What the design must do. The core measures the cheap ones at every new model; the others wait to be checked.
  const [goals, setGoals] = useState<Goal[] | null>(null), judged = poll?.goals.rev ?? 0;
  useEffect(() => {
    if (!rev) return;
    let off = false;
    void call<Goal[]>("goals", { material: prefs.material }).then((l) => { if (!off) setGoals(l); }, () => {});
    return () => { off = true; };
  }, [rev, judged, prefs.material]);
  const judge = () => attempt(async () => { await call("goals_run", { material: prefs.material }); await look(); });
  // Fast air shares the Airflow tab, and its view: one flow at a time is drawn there.
  const [swift, setSwift] = useState(false), [rush, setRush] = useState(FAST);
  const rushed = useSim("gas", poll?.sims.gas, (r: FastAnswer) => r), rushing = !!rushed && !!poll?.sims.gas.fits;
  const airOn = useCallback((on: boolean) => { live.current.swift = on; setSwift(on); }, []);
  useEffect(() => {
    if (!swift) return;
    const v = view.current, l = live.current;
    v?.setField(null); v?.setStreams(null);
    // The rake follows the wind tunnel's air, so it has no place here.
    if (flowStore.get().look.seed === "rake") flowStore.look({ seed: "around" });
    // Back to the tunnel, its own air is fetched again.
    const back = () => { l.field = 0; v?.setField(null); v?.setStreams(null); void look(); };
    if (!rushed?.report.converged || !rushing) return back;
    let off = false;
    void Promise.all([bin("gas"), bin("gas.lines")]).then(([f, lines]) => {
      if (off) return;
      const duct = rushed.way === "through";
      flowStore.look({ skin: !duct, ...(duct && flowStore.get().look.axis === rushed.direction[1] ? { axis: rushed.direction[1] === "y" ? "x" : "y" } : {}) });
      flowStore.wind({ speed: rushed.speed, fluid: "air", /* The scale runs past a vacuum at these speeds, so no pascals beside it. */ q: 0, duct });
      v?.setField(f, rushed.direction); v?.setStreams(lines);
      if (duct) setEyes({ cutting: true });
    }).catch(() => {});
    return () => { off = true; back(); };
  }, [swift, rushed, rushing, rev]); // eslint-disable-line react-hooks/exhaustive-deps
  // Heat, vibration and folding share the Stress tab; the view shows the one that is open.
  const same = <T,>(r: T) => r, warmth = useSim("heat", poll?.sims.heat, same<HeatReport>), rung = useSim("shake", poll?.sims.shake, same<Shaken>), bent = useSim("buckle", poll?.sims.buckle, same<Folded>);
  const { picking, test: looking } = useSyncExternalStore(stressStore.subscribe, stressStore.get), [ring, setRing] = useState(0);
  const sums = { heat: warmth, shake: rung, buckle: bent }, sum = looking === "load" ? null : sums[looking], about = looking !== "load" && !!poll?.sims[looking].fits;
  useEffect(() => { setRing(0); }, [rung]);
  useEffect(() => {
    const l = live.current, v = view.current;
    v?.setStress(null);
    l.strained = "";
    if (looking === "load") return void look();
    if (!sum || !about) return;
    let off = false;
    const w = "max_c" in sum ? sum : null, n = looking === "shake" ? Math.min(ring, sum && "most" in sum ? sum.most.length - 1 : 0) : 0, most = "most" in sum ? sum.most[n] : 0;
    const withheld = "max_c" in sum ? sum.withheld : "modes" in sum ? sum.modes.withheld : sum.buckling.withheld;
    void bin(looking === "shake" ? `shake.${n}` : looking).then((data) => {
      if (!off) v?.setStress(data, {
        parts: sum.parts, withheld, material: null,
        report: { max_move_mm: most, max_move_at: [0, 0, 0], max_stress_mpa: 1, max_stress_at: w?.max_at ?? [0, 0, 0] },
        as: w ? { heat: [w.min_c, w.max_c] } : { shape: looking === "shake" ? "Where it swings most when it rings this way." : "The way it would fold." },
      });
    }).catch(() => {});
    return () => { off = true; };
  }, [looking, sum, about, ring, rev]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (mode !== "stress") stressStore.pick(null); }, [mode]);
  useEffect(() => { view.current?.chooseFace(picking ? (s) => stressStore.take(s, view.current!.across) : null); }, [picking]);
  useEffect(() => {
    const m = boot?.machines.find((x) => x.name === prefs.machine);
    if (m) view.current?.setBed(m.bed);
  }, [prefs.machine, boot]);
  useEffect(() => {
    if (!rev) return;
    let on = true;
    const t = setTimeout(() => call<Check>("check", { machine: prefs.machine, material: prefs.material }).then((c) => on && setCheck(c)).catch(() => {}), 150);
    return () => { on = false; clearTimeout(t); };
  }, [rev, prefs.machine, prefs.material]);
  useEffect(() => {
    if (theme === "system") localStorage.removeItem("theme"); else localStorage.setItem("theme", theme);
    const m = matchMedia("(prefers-color-scheme: dark)"), set = () => setDark(theme === "system" ? m.matches : theme === "dark");
    set();
    m.addEventListener("change", set);
    return () => m.removeEventListener("change", set);
  }, [theme]);
  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    view.current?.setDark(dark);
    tone(dark);
  }, [dark]);

  // Views on the drawing follow the model, or say that they no longer show it.
  useEffect(() => { if (mode === "draft" && model) void refresh(engine).then((t) => { if (t) say(t); }).catch((e) => say(String(e), true)); }, [mode, model, engine, plan, say]);

  // ---- Watching the work ----

  const scribble = useCallback((t: string, whole: boolean) => {
    const s = sketch.current;
    if (s && t.startsWith(s.text)) { s.text = t; s.whole = whole; return; }
    if (s && s.text.startsWith(t)) { s.whole = whole; return; }
    const e = new Engine();
    e.load(engine.doc);
    e.modes = { ...e.modes, ortho: false, snap: false };
    sketch.current = { engine: e, text: t, at: 0, whole };
    setGhost({ engine: e, line: "" });
  }, [engine]);
  const sketching = !!ghost;
  useEffect(() => {
    if (!sketching) return;
    const t = setInterval(() => {
      const s = sketch.current;
      if (!s) return;
      const lines = s.text.split("\n"), ready = s.whole ? lines.length : lines.length - 1;
      let line = "";
      for (let n = Math.ceil((ready - s.at) / 25); n > 0; n--) { line = lines[s.at++].replace(/^\s*(#|\/\/).*$/, "").trim(); s.engine.script(line); }
      if (line) setGhost({ engine: s.engine, line: line.slice(0, 90) });
    }, 90);
    return () => clearInterval(t);
  }, [sketching]);

  const look = useCallback(async () => {
    const l = live.current;
    if (l.polling) return;
    l.polling = true;
    try {
      const p = await call<Poll>("poll", { chat: l.items, of: l.chat });
      l.chat = p.chat.id;
      setPoll(p);
      const c = p.chat;
      if (c.running) {
        // Go where the work is when it moves, and otherwise leave the person be.
        const busy = atWork(p.sims);
        const phase = p.goals.running ? "goals" : p.explore.running ? "explore" : p.flow.running ? "flow" : p.stress.running ? "stress" : busy ? SIMS[busy].tab : c.kind === "rhai" ? "design" : c.kind === "draft" ? "draft" : "";
        const at = `${phase}${busy ?? ""}`;
        if (phase && at !== l.phase) { l.phase = at; setMode(phase as Mode); if (phase === "flow") airOn(busy === "gas" && !p.flow.running); if (phase === "stress") stressStore.test(busy && busy !== "motion" && busy !== "engine" && busy !== "gas" ? busy : "load"); }
        if (c.live) setWork(c.live);
        if (c.live && c.live.rev && c.live.rev !== l.frame) {
          const v = view.current, data = await bin("live").catch(() => null);
          if (v && data) { l.frame = v.setLive(data); l.shown = true; l.line = c.live.line; v.setHand(l.name, c.live.line); setLayers(0); setError(null); setSelState([]); }
        } else if (c.live && l.shown && c.live.line !== l.line) { l.line = c.live.line; view.current?.setHand(l.name, c.live.line); }
        else if (!c.live && l.shown) view.current?.setHand(null);
        if (c.kind === "draft" && c.sketching) scribble(c.sketching, false);
      } else {
        l.phase = "";
        l.frame = 0;
        setWork(null);
        // Stopped half way: back to the last model that was whole.
        if (l.shown && c.rev === l.chatRev) { l.shown = false; build(l.script, { fit: true }); }
        if (sketch.current) { sketch.current = null; setGhost(null); }
      }
      if (p.chat.items.length || p.chat.from < l.items) {
        setItems((old) => [...old.slice(0, p.chat.from), ...p.chat.items]);
        // Ask again from the first step still running, so it updates.
        const run = p.chat.items.findIndex((i) => i.state === "running");
        l.items = p.chat.from + (run < 0 ? p.chat.items.length : run);
      }
      if (p.chat.rev !== l.chatRev) {
        l.chatRev = p.chat.rev;
        if (p.chat.script) load(p.chat.script, `${l.name}: ${l.asked || "a new version"}`);
      }
      // An agent draws with the same commands, here, and hears what happened.
      if (p.chat.draw && p.chat.draw.id !== l.drawn) {
        l.drawn = p.chat.draw.id;
        setMode("draft");
        // Let the last lines go down before the finished drawing takes over.
        scribble(p.chat.draw.script, true);
        for (let i = 0; i < 60 && sketch.current && sketch.current.at < sketch.current.text.split("\n").length; i++) await new Promise((done) => setTimeout(done, 100));
        sketch.current = null;
        setGhost(null);
        const r = await engine.batchLater(p.chat.draw.script);
        engine.shell.zoom?.("extents");
        await new Promise((done) => setTimeout(done, 250));
        await call("drawn", { id: l.drawn, ok: r.ok, text: r.ok ? `${r.said}\n${engine.describe()}` : r.said, picture: picture() });
      }
      if (p.flow.field !== l.flown) { l.flown = p.flow.field; setFlowRev(l.rev); }
      if (p.flow.field !== l.field && !l.swift) {
        l.field = p.flow.field;
        const f = await bin("field");
        view.current?.setField(f, p.flow.direction);
        view.current?.setStreams(await bin("streamlines"));
      }
      // Only on the very shape that was checked, and not while the next one is on its way here.
      const strained = `${p.stress.field}:${p.stress.model}`;
      if (p.stress.report && p.stress.fits && p.stress.model === l.rev && strained !== l.strained && stressStore.get().test === "load") {
        const data = await bin("stress");
        if (p.stress.model === l.rev && stressStore.get().test === "load") { l.strained = strained; view.current?.setStress(data, p.stress); }
      }
      if (p.flow.running && !l.flowing && !l.field && !l.swift) view.current?.setField(null);
      if (p.flow.running && !l.flowing) l.tested = l.version === "Where you left off" ? "As opened" : l.version;
      if (l.flowing && !p.flow.running && p.flow.report) {
        const r = p.flow.report, f = l.prefs.flow;
        // Without a drag to go by there is nothing to compare.
        if (!heldBack(r.withheld, "cd") && !p.flow.spinners.length) setRuns((o) => [...o, { cd: r.cd, drag: r.drag_n, lift: r.lift_n, what: `${f.fluid}, ${p.flow.direction}, ${f.speed} m/s`, at: Date.now(), label: l.tested || undefined, area: r.frontal_area_mm2 }].slice(-8));
      }
      l.flowing = p.flow.running;
      if (l.slicing && !p.slice.running) {
        l.slicing = false;
        if (p.slice.error) say(p.slice.error, p.slice.error !== "Stopped.");
        else if (p.slice.summary) {
          const n = view.current?.setPaths(await bin("toolpaths")) ?? 0;
          setEach((await call<[number, number][] | null>("layers")) ?? []);
          setLayers(n);
          setLayerState(n);
        }
      }
    } catch { /* the next look tries again */ } finally { l.polling = false; }
  }, [load, build, say, engine]);
  /** Another chat is on show: fetch it now, not at the next look. */
  const turned = useCallback(async () => { while (live.current.polling) await new Promise((r) => setTimeout(r, 20)); await look(); }, [look]);
  const active = !!(poll?.chat.running || poll?.flow.running || poll?.stress.running || poll?.goals.running || Object.values(poll?.sims ?? {}).some((s) => s.running) || poll?.slice.running || poll?.printer.busy || poll?.explore.running);
  useEffect(() => { void look(); }, [look]);
  useEffect(() => {
    const t = setInterval(look, poll?.chat.kind ? 110 : active ? 220 : 1500);
    return () => clearInterval(t);
  }, [look, active, poll?.chat.kind]);

  // ---- Doing things ----

  const attempt = async (f: () => Promise<unknown>) => { try { await f(); } catch (e) { say(text(e), true); } };
  const save = (kind: "script" | "rhai" | "step" | "stl" | "3mf" | "png" | "gcode", as = false) => attempt(async () => {
    if (kind === "script") return void (await proj.save({ as }));
    const to = await pickSave(`${plain(path) ?? (proj.name || "model")}.${kind}`);
    if (!to) return;
    await call("save", { path: to, kind: kind === "rhai" ? "script" : kind, script, ...(mode === "print" && { plan: bed.plan, machine: prefs.machine }) });
    if (kind === "rhai") return say(`Saved ${fileName(to)}. It holds the script and the CAD files it uses, nothing else.`, false, to);
    // The script is always saved whole; everything else holds what is on show.
    if (cut !== null && kind !== "png") return say(`Saved ${fileName(to)}, without the steps that are rolled back. Roll forward to save the whole model.`, true, to);
    say(`Saved ${fileName(to)}${kind === "step" ? `. ${curves(model).full}` : ""}`, false, to);
  });
  const toDesign = () => { if (live.current.mode === "draft") setMode("design"); };
  const queue = (l: Job[]) => setCads((o) => [...o, ...l]);
  const openDxf = (src: string, at: string | null) => {
    const { doc, skipped } = readDxf(src);
    engine.load(doc);
    setMode("draft");
    requestAnimationFrame(() => engine.shell.zoom?.("extents"));
    setPlan(at);
    if (skipped.length) say(`Opened. Left out what Tessel cannot draw: ${skipped.join(", ")}.`, true);
  };
  const forgetRecent = (p: string) => setRecent((o) => { const n = o.filter((x) => x !== p); keep("recent", n); return n; });
  const openAt = (p: string) => attempt(async () => {
    if (isCad(p) || isForeign(p)) return queue([{ path: p }]);
    if (!/\.dxf$/i.test(p)) { await proj.open(p); return toDesign(); }
    try { openDxf(await call<string>("open", { path: p }), p); remember(p); } catch (e) { forgetRecent(p); throw e; }
  });
  const openCad = () => attempt(async () => { const p = await pickOpen("cad"); if (p) await openAt(p); });
  const open = () => attempt(async () => { const p = await pickOpen(); if (p) await openAt(p); });
  // Handed over by the computer: a double click, or a file dropped on the icon.
  live.current.take = (l) => {
    if (!l.length) return;
    if (locked) return say("The agent is working. Open the file when it is done.", true);
    const own = l.filter((p) => !isCad(p) && !isForeign(p));
    if (own.length > 1) say("One model is open at a time, so only the first one opened.", true);
    if (own[0]) void openAt(own[0]);
    queue(l.filter((p) => isCad(p) || isForeign(p)).map((p, i) => ({ path: p, into: i > 0 || !!own[0] })));
  };
  /** A model or drawing dropped on the window. Its place on the disk is not told, so a copy opens. */
  const dropped = async (f: File) => {
    if (/\.dxf$/i.test(f.name)) return openDxf(await f.text(), null);
    const id = nextFeed();
    try {
      await proj.open(await feed(f, id), "copy");
      toDesign();
      say(`Opened a copy of ${f.name}. Save asks where to keep it.`);
    } finally { forget(id); }
  };
  const saveDrawing = (as = false) => attempt(async () => {
    const to = plan && !as ? plan : await pickSave(`${plain(plan) ?? "drawing"}.dxf`);
    if (!to) return;
    await call("save", { path: to, kind: "text", text: writeDxf(engine.doc) });
    setPlan(to);
    remember(to);
    say(`Saved ${fileName(to)}`, false, to);
  });
  const openDrawing = () => attempt(async () => { const p = await pickOpen("dxf"); if (p) await openAt(p); });
  const newDrawing = () => { engine.load(blank()); setPlan(null); engine.shell.zoom?.("extents"); say("New drawing. Undo brings the last one back."); };
  /** Another model's parts, brought into this one and set down beside it. */
  const insertAt = (p: string) => attempt(async () => {
    if (!isModel(p)) return queue([{ path: p, into: true }]);
    await insertScript(await call<string>("work_peek", { path: p }), plain(p) ?? "part");
  });
  const insertScript = async (other: string, name: string) => {
    const m = await call<ModelInfo>("try", { script: other }).catch((e) => { throw new Error(`That model does not build, so it was not inserted: ${text(e)}`); });
    const to = beside(model?.min ?? null, model?.max ?? null, m.max[1] - m.min[1]), move = [to[0] - (m.min[0] + m.max[0]) / 2, to[1] - (m.min[1] + m.max[1]) / 2, -m.min[2]].map((v) => Math.round(v)) as [number, number, number];
    const r = insert(shown, model?.parts.map((x) => x.name) ?? [], other, name, move);
    if ("why" in r) throw new Error(r.why);
    shape(r.src, `Inserted ${name}`, r.parts);
    if (r.left.length) say(`Inserted ${name}, without ${r.left.join(" and ")}.`);
  };
  const insertModel = () => (locked ? say("The agent is working on the model. Insert when it is done, or stop it first.", true) : void attempt(async () => { const p = await pickOpen(); if (p) await insertAt(p); }));
  const newPart = () => void attempt(async () => { await proj.create("New part", NEW); setMode("design"); });
  const example = (x: { name: string; script: string }) => void attempt(async () => { await proj.create(x.name, x.script); toDesign(); });
  const copy = (t: string, what: string) => void navigator.clipboard.writeText(t).then(() => say(`${what} copied`), () => say("Could not copy that.", true));
  const slice = () => attempt(async () => {
    await call("slice", bed.ask);
    live.current.slicing = true;
    bed.began();
    await look();
  });
  const flow = (over: Partial<Prefs["flow"]> = {}) => attempt(async () => { await call("flow", { settings: { ...prefs.flow, ...over }, spinners, device: fast ? "gpu" : "" }); await look(); });
  const strain = () => attempt(async () => { stressStore.pick(null); await call("stress", { settings: askOf(stressStore.get().setup), material: prefs.material }); await look(); });
  const sim = (kind: SimId, settings: object = {}) => attempt(async () => { await call("sim_run", { kind, settings, material: prefs.material }); await look(); });
  const more = (kind: "heat" | "shake" | "buckle") => {
    const s = stressStore.get(), p = where.find((x) => x.name === s.setup.part) ?? where[0];
    stressStore.pick(null);
    return sim(kind, kind === "heat" ? heatAsk(s.setup, s.heat) : kind === "shake" ? shakeAsk(s.setup, s.turns, p?.centre ?? [0, 0, 0]) : askOf({ ...s.setup, wind: false }));
  };
  const halt = (kind: SimId) => void call("sim_stop", { kind });
  const ask = (t: string, files: Attached[] = [], chat = live.current.chat, about = mode === "design" ? tools.tell() : null) => attempt(async () => {
    const drawing = mode === "draft" ? engine.describe() : null;
    Object.assign(live.current, { frame: 0, phase: "", asked: t.split("\n")[0].slice(0, 60) });
    const account = accounts?.find((a) => a.id === prefs.account);
    await call("ask", { chat, text: t, about, script, drawing, account, model: prefs.model, effort: prefs.effort, review: prefs.review, web: prefs.web, skillsOff: prefs.skillsOff, files, machine: prefs.machine, material: prefs.material });
    await look();
  });
  const locked = !!poll?.chat.running;
  proj.hands.current = {
    adopt, locked, material: prefs.material, remember, forget: forgetRecent,
    doc: () => live.current.doc,
    settings: () => live.current.settling ?? { plan: bed.plan, extras: extras(bed), machine: prefs.machine, material: prefs.material, slice: prefs.slice, flow: prefs.flow, stress: testSettings(stressStore.get()) },
  };
  // Finished tests are kept with the project.
  useEffect(() => { if (poll) proj.tested(active, JSON.stringify([poll.flow.field, poll.stress.field, poll.goals.rev, Object.values(poll.sims).map((x) => x.rev)])); }, [poll, active]); // eslint-disable-line
  const drafts = useDrafts(poll?.chat.id ?? "", draft, setDraft, files, setFiles);
  const account = accounts?.find((a) => a.id === prefs.account);
  live.current.name = account?.tool === "codex" ? "Codex" : "Claude";
  useEffect(() => { if (!locked && queued.length) { const [q, ...rest] = queued; setQueued(rest); void ask(q.text, q.files, q.chat, null); } }, [locked, queued]); // eslint-disable-line
  /** Stop means stop: what was waiting goes back in the box. */
  const stop = () => { queued.forEach(drafts.back); setQueued([]); void call("ask_stop"); };
  useEffect(() => { if (account) void call<Skill[]>("skills", { dir: account.dir }).then(setSkills, () => {}); }, [account?.id]); // eslint-disable-line
  /** Read files one after another; each shows as soon as it is in. */
  const gather = async (jobs: (() => Promise<Attached>)[]) => {
    const room = MOST - files.length - adding;
    if (jobs.length > room) { say(`Up to ${MOST} files go with a message.`, true); jobs = jobs.slice(0, Math.max(0, room)); }
    if (!jobs.length) return;
    setPanels({ showLeft: true });
    setAdding((n) => n + jobs.length);
    for (const j of jobs) {
      try { const f = await j(); setFiles((l) => [...l, f]); } catch (e) { say((e as Error).message, true); }
      setAdding((n) => n - 1);
    }
    document.getElementById("ask")?.focus();
  };
  const addFiles = (l: File[]) => void gather(l.map((f) => () => attach(f)));
  const shoot = () => void gather([() => attachPicture(flat ? "Drawing.png" : "View.png", flat ? document.querySelector<HTMLCanvasElement>(".draft-canvas")!.toDataURL() : view.current!.snap(720, 480), true)]);
  const fix = () => { if (error) void ask(`The script does not build. It says: ${error}\nFix it and keep the design as it is.`); };
  const flat = mode === "draft";
  /** The board with an undo of its own, when one is open. */
  const board = flat ? engine : (mode === "design" && sketchOn?.session?.engine) || null;

  // ---- Changing parts by hand ----

  const edited = useRef(false);
  const parts = useParts({ script: shown, model, sel, hidden, locked, view: view.current, unit, say, setSel, setHidden: (l) => setHidden(l), setHandle, start: (id) => live.current.tools?.start(id),
    change: (src, label, pick) => { edited.current = true; shape(src, label, pick); } });
  const tools = useTools({ script: shown, rest, model, rev, sel, hidden, locked, on: mode === "design", view: view.current, unit, snap, handle, change: shape, trial, restore, setSel, say, act: (id) => acts[id]?.(), apart: apart > 0, together: () => setApart(0) });
  live.current.tools = tools;
  const setSnap = (on: boolean) => setSnapState(on);
  // The handles stand on the chosen parts; a part turns and scales about where it was last moved to.
  useEffect(() => {
    const v = view.current;
    // A tool, a piece, or a face has handles of its own.
    if (!v || (mode === "design" && tools.owns)) return;
    const ok = mode === "design" && !locked && !apart && sel.length > 0 && sel.every((i) => !hidden.includes(i) && parts.target(i));
    if (!ok) return v.setHandles(null, null, snap);
    const kind: Handle = sel.length === 1 ? handle : "move", boxes = sel.map((i) => v.boxOf(i)!).filter(Boolean);
    const mid = [0, 1, 2].map((k) => (Math.min(...boxes.map((b) => b.lo[k])) + Math.max(...boxes.map((b) => b.hi[k]))) / 2) as [number, number, number];
    v.setHandles(kind, kind === "move" ? mid : pivot(parts.target(sel[0])!, mid), snap);
  }, [sel, handle, snap, mode, locked, rev, script, hidden, tick, tools.owns, apart]); // eslint-disable-line
  // While a cut waits for its face, the next flat one clicked is it.
  const face = tools.spots.findLast((s) => s.kind === "face" && s.flat);
  const cutAt = () => {
    if (!face) return;
    // A little into the part from a face, so that there is something to see.
    const off = face.part < 0 ? 0 : -Math.max(1, Math.round((view.current?.across ?? 40) / 8));
    setEyesState((o) => ({ ...o, cut: 0.5, cutting: true, by: { p: face.p, n: face.n, name: face.part < 0 ? face.key.slice(1) : "From the face", off, flip: false } }));
    tools.setAim("part");
  };
  useEffect(() => { if (!eyes.cutting || eyes.by !== "pick") return; if (face) cutAt(); else if (!tools.tool && tools.aim !== "face") tools.setAim("face"); }, [eyes.by, eyes.cutting, face]); // eslint-disable-line
  live.current.handle = (kind, v, done) => {
    setGrab(done ? null : v);
    if (tools.onHandle(kind, v, done) || !done) return;
    const still = kind === "scale" ? v.every((n) => Math.abs(n - 1) < 1e-4) : v.every((n) => Math.abs(n) < 1e-4);
    edited.current = false;
    if (!still) {
      if (kind === "move") parts.move(sel, v);
      else if (kind === "turn") parts.turn(sel[0], v);
      else parts.scale(sel[0], v);
    }
    // Nothing was written: the part goes back where it was.
    if (!edited.current) setTick((t) => t + 1);
  };
  const saveView = () => {
    const cam = view.current?.getCamera();
    if (cam) setNaming({ cam, at: null, name: `View ${(cams.length ? Math.max(...cams.map((c) => +(c.name.match(/^View (\d+)$/)?.[1] ?? 0))) : 0) + 1}` });
  };
  const nameView = () => {
    const v = naming, name = v?.name.trim();
    if (!v || !name) return;
    if (v.at === null && cams.length >= 9) say("There is room for nine views, so the oldest is gone.");
    const n = v.at === null ? [...cams, { name, cam: v.cam }].slice(-9) : cams.map((c, i) => (i === v.at ? { ...c, name } : c));
    setCams(n); keep("views", n); setNaming(null);
  };
  const viewItems = (): DropdownMenuItem[] => [
    ...([["back", "Back", "4"], ["left", "Left", "5"], ["bottom", "From below", "6"]] as const).map(([from, label, shortcut]) => ({ label, shortcut, onSelect: side(from) })),
    { label: "Save this view", icon: Icons.camera, divider: true, onSelect: saveView },
    ...cams.map((c, i) => ({ label: c.name, shortcut: `⌥${i + 1}`, divider: i === 0, onSelect: () => view.current?.goTo(c.cam) })),
    ...(cams.length ? [{ label: "Change saved views", divider: true, submenu: cams.flatMap((c, i) => [{ label: `Rename ${c.name}`, divider: i > 0, onSelect: () => setNaming({ ...c, at: i }) }, { label: `Forget ${c.name}`, onSelect: () => { const n = cams.filter((_, j) => j !== i); setCams(n); keep("views", n); } }]) }] : []),
  ];
  const spaceItems = (): DropdownMenuItem[] => [
    ...(mode === "design" ? [{ label: "Add a shape", icon: Icons.plus, disabled: locked || !model, submenu: parts.adds() }] : []),
    ...(mode === "design" && (model?.parts.length ?? 0) > 1 ? [{ label: "Choose all parts", shortcut: "⌘A", onSelect: () => setSel(model!.parts.map((_, i) => i).filter((i) => !hidden.includes(i))) }] : []),
    ...(hidden.length ? [{ label: "Show all parts", icon: Icons.eye, shortcut: "⇧H", onSelect: () => setHidden([]) }] : []),
    { label: "Fit in view", icon: Icons.home, shortcut: "F", divider: mode === "design", onSelect: () => view.current?.fit() },
    { label: "Views", icon: Icons.camera, submenu: viewItems() },
    { label: "Measure", icon: Icons.ruler, shortcut: "M", divider: true, onSelect: () => setEyes({ measure: true }) },
    { label: eyes.sizes ? "Hide overall sizes" : "Show overall sizes", icon: Icons.sizes, shortcut: "D", onSelect: () => setEyes({ sizes: !eyes.sizes }) },
    { label: eyes.cutting ? "Stop looking inside" : "Look inside", icon: Icons.cut, shortcut: "X", onSelect: () => setEyes({ cutting: !eyes.cutting }) },
  ];
  live.current.menu = (i, x, y) => {
    if (mode === "design" && tools.chosen) return setMenu({ x, y, items: tools.pieceItems(), label: "Piece" });
    if (i >= 0 && mode === "design") {
      const list = sel.includes(i) ? sel : [i];
      if (!sel.includes(i)) setSel([i]);
      setMenu({ x, y, items: parts.menu(list), label: list.length > 1 ? "Parts" : "Part" });
    } else setMenu({ x, y, items: spaceItems(), label: "View" });
  };
  const showAll = () => setSel(model?.parts.map((_, i) => i).filter((i) => !hidden.includes(i)) ?? []);
  const side = (from: From) => () => view.current?.view(from);
  const openSection = (id: string, none: string) => {
    if ((model?.parts.length ?? 0) < 2) return say(none, true);
    keep(`section:${id}`, true); setTab("sizes"); setPanels({ showRight: true });
    setTimeout(() => document.getElementById(`section-${id}`)?.scrollIntoView({ block: "center" }), 80);
  };
  /** What the commands that change nothing in the model do. */
  const acts: Record<string, () => void> = {
    UNDO: () => !locked && travel(-1), REDO: () => !locked && travel(1), ERASE: () => (tools.chosen ? tools.removePiece() : parts.remove(sel)),
    RENAME: () => (sel.length === 1 ? parts.setAsk({ kind: "rename", list: sel }) : say("Choose one part to rename.", true)), COLOR: () => (sel.length ? parts.setAsk({ kind: "colour", list: sel }) : say("Choose the parts to colour.", true)),
    ALL: showAll, HIDE: () => { setHidden([...new Set([...hidden, ...sel])]); setPart(-1); }, ISOLATE: () => sel.length && setHidden((model?.parts ?? []).map((_, i) => i).filter((i) => !sel.includes(i))), SHOW: () => setHidden([]),
    DIST: () => setEyes({ measure: true }), SECTION: () => setEyes({ cutting: !eyes.cutting }), SIZES: () => setEyes({ sizes: !eyes.sizes }),
    ZOOM: () => view.current?.fit(), TOP: side("top"), BOTTOM: side("bottom"), FRONT: side("front"), BACK: side("back"), LEFT: side("left"), RIGHT: side("right"), PERSPECTIVE: () => setEyes({ flat: !eyes.flat }),
    FACES: () => tools.setAim("face"), EDGES: () => tools.setAim("edge"), PIECES: () => tools.setAim("piece"), PARTS: () => tools.setAim("part"), CORNERS: () => tools.setAim("corner"),
    INSERT: insertModel, TABLE: () => setTable(true), KEYS: () => setKeys(true), CLEARANCE: () => openSection("assembly", "There is only one part here."), EXPLODE: () => ((model?.parts.length ?? 0) > 1 ? setApart(apart ? 0 : 0.5) : say("There is only one part, so there is nothing to pull apart.", true)),
    THICKNESS: () => setEyes({ paint: "thickness" }), DRAFTCHECK: () => setEyes({ paint: "draft" }), CURVATURE: () => setEyes({ paint: "curve" }),
    SAVE: () => void save("script"), OPEN: () => void open(), NEW: newPart, EXPORT: () => void save("3mf"), STL: () => void save("stl"), STEP: () => void save("step"), PRINT: () => setMode("print"),
    SKETCH: () => (locked ? say("The agent is working on the model. Sketch when it is done, or stop it first.", true) : setSketchOn({ session: null })),
  };
  const io = {
    new: () => (flat ? newDrawing() : newPart()), open: () => void (flat ? openDrawing() : open()), save: () => void (flat ? saveDrawing() : save("script")), saveas: () => void (flat ? saveDrawing(true) : save("script", true)),
    share: () => void attempt(() => proj.save({ share: true })), unsaved: () => proj.setAsk({ kind: "unsaved" }), revert: () => (path && proj.dirty ? proj.setAsk({ kind: "revert" }) : say(path ? "It is the same as the saved file." : "This model is in no file yet.")),
    report: () => proj.setAsk({ kind: "report" }), insert: insertModel, step: () => void save("step"), "3mf": () => void save("3mf"), stl: () => void save("stl"), png: () => void save("png"), rhai: () => void save("rhai"),
    undo: () => (board ? board.undo() : !locked && travel(-1)), redo: () => (board ? board.redo() : !locked && travel(1)),
    draft: () => setMode("draft"), design: () => setMode("design"), print: () => setMode("print"), sim: () => setMode(test), agent: () => setPanels({ showLeft: !panels.showLeft }), side: () => setPanels({ showRight: !panels.showRight }), only: () => focus(),
    search: () => setAsking(true), keys: () => setKeys(true), versions: () => { setMode("design"); setTab("versions"); setPanels({ showRight: true }); }, chat: () => write(),
  } as Record<string, () => void>;
  const chooseMenu = useRef((_id: string) => {});
  chooseMenu.current = (id) => {
    // The page has had the key already.
    if (Date.now() - live.current.keyed < 300) return;
    const el = document.activeElement as HTMLElement | null, writing = !!el && /TEXTAREA|INPUT/.test(el.tagName) && (el as HTMLInputElement).type !== "range";
    if (writing && (id === "undo" || id === "redo")) return void document.execCommand(id);
    if (document.querySelector("dialog[open]")) return;
    if (locked && ["new", "open", "insert", "revert"].includes(id)) return say("The agent is working. Try again when it is done, or stop it first.", true);
    io[id]?.();
  };
  useEffect(() => hear<string>("menu", (id) => chooseMenu.current(id)), []);
  // The window is about to close: the last word typed goes in too.
  useEffect(() => hear("closing", () => void proj.flush().then(bye, bye)), []); // eslint-disable-line

  // Next things to ask for: only what fits the workspace on screen.
  const ideas: Idea[] = error || (flat ? !engine.doc.ents.length : !model?.parts.length) ? [] : flat ? [
    { label: "Add the dimensions", ask: "Add the missing dimensions" }, { label: "Make it a solid", ask: "Make it a solid" },
  ] : mode === "print" ? [
    ...(check?.issues.filter((i, n, all) => (i.level === "stop" || i.level === "warn") && i.title !== "Rolled back" && all.findIndex((j) => j.title === i.title) === n).slice(0, 2).map((i) => ({ label: `Fix: ${i.title.toLowerCase()}`, ask: `Fix this for printing: ${i.title}. ${i.detail}` })) ?? []),
    { label: "Use less plastic", ask: "Use less plastic without making it weaker where it matters" },
  ] : mode === "stress" ? [
    { label: "Check that it holds", ask: "Check that this holds its load. Say what you held, what you pushed with, and the safety factor" },
  ] : mode === "goals" ? [
    { label: "Check the goals", ask: "Check all goals of this design. Change the design until each is met, and leave the goals as they are" },
  ] : mode === "engine" ? [
    { label: "More thrust", ask: "Estimate what this engine gives, say what limits its thrust, and improve it. Tell me which inputs are assumed" },
  ] : mode === "motion" ? [
    { label: "Check the movement", ask: "Run the movement. Say what each motor must give, and fix anything that collides" },
  ] : mode === "flow" ? [
    { label: "Lower the drag", ask: "Lower the drag of this shape, keep its size and purpose, and measure the result" },
  ] : [
    { label: "Make it lighter", ask: "Make it lighter but as strong" }, { label: "Round the edges", ask: "Round the sharp edges" },
    ...(model?.params.length ? [] : [{ label: "Add a size", ask: "Add a size I can adjust" }]),
  ];

  // A model or drawing dropped on the window opens; anything else, or anything dropped on the chat, goes to the agent.
  useEffect(() => {
    const over = (e: DragEvent) => { if (e.dataTransfer?.types.includes("Files")) { e.preventDefault(); setDropping(true); } };
    const leave = (e: DragEvent) => { if (!e.relatedTarget) setDropping(false); };
    const drop = (e: DragEvent) => {
      const l = [...(e.dataTransfer?.files ?? [])];
      if (!l.length) return;
      e.preventDefault();
      setDropping(false);
      if ((e.target as HTMLElement).closest?.(".chat")) return addFiles(l);
      const cad = l.filter((x) => isCad(x.name) || isForeign(x.name)), own = l.filter((x) => isModel(x.name) || /\.dxf$/i.test(x.name)), rest = l.filter((x) => !cad.includes(x) && !own.includes(x));
      if (rest.length) addFiles(rest);
      if (!cad.length && !own.length) return;
      if (locked) return say("The agent is working. Open the file when it is done.", true);
      if (own.length > 1) say("One model is open at a time, so only the first one opened.", true);
      void attempt(async () => { if (own[0]) await dropped(own[0]); queue(cad.map((file, i) => ({ file, into: i > 0 || !!own[0] }))); });
    };
    addEventListener("dragover", over); addEventListener("dragleave", leave); addEventListener("drop", drop);
    return () => { removeEventListener("dragover", over); removeEventListener("dragleave", leave); removeEventListener("drop", drop); };
  });

  // Development only: #print&slice or #flow&run opens a workspace at work.
  const jumped = useRef(false);
  useEffect(() => {
    if (!import.meta.env.DEV || !rev || jumped.current) return;
    jumped.current = true;
    const h = location.hash;
    if (h.includes("light")) setTheme("light");
    if (h.includes("dark")) setTheme("dark");
    if (h.includes("draft")) setMode("draft");
    if (h.includes("print")) setMode("print");
    if (h.includes("make")) { setMode("print"); setMaking(true); }
    if (h.includes("flow")) setMode("flow");
    if (h.includes("fast")) { setMode("flow"); airOn(true); }
    if (h.includes("stress")) setMode("stress");
    // #stress=heat&watts=20 or #stress=shake opens one of the others.
    const watts = +(h.match(/watts=(\d+)/)?.[1] ?? 0);
    if (watts) stressStore.warm({ watts });
    if (h.includes("motion")) setMode("motion");
    if (h.includes("engine")) setMode("engine");
    if (h.includes("explore")) setMode("explore");
    if (h.includes("goals")) setMode("goals");
    // #flow&spin=propeller,6000 turns a part about its thin way.
    const [, turns, rpm] = h.match(/spin=([^,&]+),(-?\d+)/) ?? [];
    if (turns) setChosen([{ name: turns, axis: [0, 0, 1], centre_mm: [0, 0, 0], rpm: +rpm, inertia_kg_m2: null }]);
    // #do=versions,unsaved runs what the File menu does; #import=/a/file&and=/another opens files; #compare holds the first version against the last.
    const list = V.rows(proj.tree);
    for (const id of h.match(/do=([\w,]+)/)?.[1].split(",") ?? []) io[id]?.();
    const given = [...h.matchAll(/(?:import|and)=([^&]+)/g)].map((m) => ({ path: decodeURIComponent(m[1]) }));
    if (given.length) queue(given);
    if (h.includes("compare") && list.length > 1) proj.setAsk({ kind: "compare", a: list.at(-1)!.id, b: list[0].id });
    if (h.includes("versus") && list.length > 1) setTimeout(() => void call<V.Compared>("work_compare", { a: { script: list.at(-1)!.script }, b: { script: list[0].script } }).then(showVersus), 1200);
    if (h.includes("slice")) void slice();
    if (h.includes("run")) void (h.includes("fast") ? sim("gas", fastAsk(h.includes("past") ? { ...FAST, way: "past" } : FAST)) : h.includes("stress=") ? more(stressStore.get().test as "heat") : h.includes("stress") ? strain() : h.includes("motion") ? sim("motion") : h.includes("engine") ? fire() : h.includes("goals") ? judge() : flow());
  });

  const focus = () => { const both = panels.showLeft || panels.showRight; setPanels({ showLeft: !both, showRight: !both }); };
  const write = () => { setPanels({ showLeft: true }); requestAnimationFrame(() => document.getElementById("ask")?.focus()); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement, typing = /TEXTAREA|INPUT|SELECT/.test(el.tagName) && (el as HTMLInputElement).type !== "range";
      const k = e.key.toLowerCase(), box = document.querySelector("dialog[open], .ui-dm__panel");
      const go = (f: () => void) => { e.preventDefault(); f(); };
      if (e.metaKey || e.ctrlKey) {
        live.current.keyed = Date.now();
        const spaces = ["draft", "design", "print", test] as const;
        if (k === "k") return go(() => setAsking((o) => !o));
        if (box) return;
        if (spaces[+k - 1]) return go(() => setMode(spaces[+k - 1]));
        if (e.code === "KeyB") return go(() => setPanels(e.altKey ? { showRight: !panels.showRight } : { showLeft: !panels.showLeft }));
        if (k === ".") return go(focus);
        if (k === "j") return go(write);
        if (k === "n" && !e.shiftKey && !flat && !locked) return go(newPart);
        if (board) return; // the drawing and the sketch have their own keys
        if (mode === "design" && !typing && model) {
          if (k === "d" && sel.length) return go(() => parts.copies(sel, "copy"));
          if (k === "a") return go(() => setSel(model.parts.map((_, i) => i).filter((i) => !hidden.includes(i))));
        }
        if (k === "s") go(() => void save("script", e.shiftKey));
        else if (k === "o") go(() => void open());
        // With a tool in hand, undo puts the tool away before it takes back a change.
        else if (k === "z" && !typing && !locked) go(() => (mode === "design" && tools.tool ? tools.close() : travel(e.shiftKey ? 1 : -1)));
        return;
      }
      // ⌥1 to ⌥9: back to a saved view.
      const n = e.altKey && !box && !typing && !board ? +(e.code.match(/^Digit([1-9])$/)?.[1] ?? 0) : 0;
      if (n && cams[n - 1]) return go(() => view.current?.goTo(cams[n - 1].cam));
      if (box || typing || board) return;
      // From here on single keys, which a person may have given other keys.
      const own = k.length === 1 && !e.altKey ? heard(k) : k;
      if (mode === "design" && k === "/") return go(() => document.getElementById("command3d")?.focus());
      if (mode === "design" && !e.altKey && !locked && !(el.closest?.("button, a, [role=menu]") && k === "enter")) {
        const t: Record<string, () => void> = {
          enter: () => (tools.tool ? tools.apply() : tools.repeat()), p: () => tools.start("PRESSPULL"), c: () => tools.setAim("piece"), e: () => tools.setAim("edge"), a: () => tools.setAim("face"), k: () => tools.setAim("corner"), j: () => tools.start("MATE"), v: tools.cycle,
          ...(tools.chosen && { backspace: tools.removePiece, delete: tools.removePiece, g: () => setHandle("move"), r: () => setHandle("turn"), s: () => setHandle("scale") }),
        };
        if (t[own]) return go(t[own]);
      }
      if (mode === "design" && sel.length && !e.altKey && !tools.tool) {
        const d: Record<string, [number, number, number]> = { arrowleft: [-1, 0, 0], arrowright: [1, 0, 0], arrowup: [0, 1, 0], arrowdown: [0, -1, 0], pageup: [0, 0, 1], pagedown: [0, 0, -1] };
        const step = (snap ? 1 : 0.1) * (e.shiftKey ? 10 : 1);
        if (d[k]) return go(() => parts.nudge(sel, d[k].map((x) => x * step) as [number, number, number]));
        if (k === "backspace" || k === "delete") return go(() => parts.remove(sel));
        if ((k === "contextmenu" || (k === "f10" && e.shiftKey))) {
          const r = host.current!.getBoundingClientRect();
          return go(() => live.current.menu(part, r.left + space.left + (r.width - space.left - space.right) / 2, r.top + r.height / 2));
        }
        const h = ({ g: "move", r: "turn", s: "scale" } as Record<string, Handle>)[own];
        if (h && !e.metaKey) return go(() => { if (locked) say("The agent is working on the model. Change it when it is done, or stop it first.", true); else setHandle(h); });
      }
      if (e.altKey) return;
      if (k === "?") return go(() => setKeys(true));
      if (k === "escape") { if (picking) stressStore.pick(null); else if (eyes.measure) setEyes({ measure: false }); else if (eyes.by === "pick") setEyes({ by: null }); else if (mode !== "design" || !tools.escape()) setPart(-1); return; }
      const v = view.current, solo: Record<string, () => void> = {
        f: () => v?.fit(mode === "design" ? part : -1), 1: () => v?.view("front"), 2: () => v?.view("right"), 3: () => v?.view("top"), 4: () => v?.view("back"), 5: () => v?.view("left"), 6: () => v?.view("bottom"),
        m: () => setEyes({ measure: !eyes.measure }), d: () => setEyes({ sizes: !eyes.sizes }), x: () => setEyes({ cutting: !eyes.cutting }), o: () => setEyes({ flat: !eyes.flat }),
        h: () => { if (e.shiftKey) setHidden([]); else if (sel.length) { setHidden([...new Set([...hidden, ...sel])]); setPart(-1); } },
      };
      if (solo[own]) go(solo[own]);
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  });

  const actions = useMemo<Action[]>(() => !asking ? [] : [
    { group: "Do", label: "Ask the agent", icon: Icons.spark, keys: "⌘J", words: "chat claude codex", run: write },
    { group: "Do", label: "New chat", icon: Icons.plus, words: "agent conversation", run: () => void attempt(async () => { await call("chat_new"); await turned(); write(); }) },
    { group: "Do", label: "Past chats", icon: Icons.search, words: "agent conversation history find", run: () => { setPanels({ showLeft: true }); setTimeout(() => document.getElementById("past-chats")?.click(), 80); } },
    { group: "Do", label: "Slice for printing", icon: Icons.layers, off: !model || locked, run: () => { setMode("print"); void slice(); } },
    { group: "Do", label: "Run the wind tunnel", icon: Icons.wind, words: "airflow cfd drag", off: !model || locked, run: () => { setMode("flow"); void flow(); } },
    { group: "Do", label: "Run the movement", icon: Icons.play, words: "motion simulate joints hinge motor kinematics torque collision", off: !model || locked || model.joints === null, run: () => { setMode("motion"); void sim("motion"); } },
    { group: "Do", label: "Run fast air or a duct", icon: Icons.wind, words: "supersonic mach nozzle shock compressible gas", off: !model || locked, run: () => { setMode("flow"); airOn(true); setPanels({ showRight: true }); } },
    { group: "Do", label: "Check all goals", icon: Icons.check, words: "requirements limits pass fail must spec", off: !model || locked || !goals?.length, run: () => { setMode("goals"); setPanels({ showRight: true }); void judge(); } },
    { group: "Do", label: "Run the engine", icon: Icons.around, words: "jet turbine thrust fuel ducted fan turbojet", off: !model || locked, run: () => { setMode("engine"); void fire(); } },
    ...([["heat", "Work out the heat", Icons.sun, "warm hot temperature cooling thermal"], ["shake", "Find how it shakes", Icons.pulse, "vibration frequency resonance modes ring"], ["buckle", "Check if it folds", Icons.fold, "buckling column thin"]] as const).map(([k, label, icon, words]) => ({ group: "Do", label, icon, words, off: !model || locked, run: () => { setMode("stress"); stressStore.test(k); setPanels({ showRight: true }); } })),
    { group: "Do", label: "Check the stress", icon: Icons.bed, words: "strength fea load safety bend", off: !model || locked, run: () => { setMode("stress"); stressStore.test("load"); setPanels({ showRight: true }); if (!missing(stressStore.get().setup)) void strain(); } },
    { group: "Do", label: "Measure", icon: Icons.ruler, keys: "M", words: "distance", off: mode === "draft", run: () => setEyes({ measure: true }) },
    { group: "Do", label: "Sketch", icon: Icons.pen, words: "draw plane face constraint rules dimension profile", off: !model || locked, run: () => { setMode("design"); setTimeout(() => acts.SKETCH()); } },
    { group: "Do", label: "Look inside", icon: Icons.cut, keys: "X", words: "section cut", off: mode === "draft", run: () => setEyes({ cutting: !eyes.cutting }) },
    ...TOOLS.map((t) => ({ group: "Design tools", label: t.label, about: t.id, icon: Icons[t.icon as "cube"], words: `${t.about} ${t.short.join(" ")} shape part`, off: !model || locked, run: () => { setMode("design"); setTimeout(() => live.current.tools?.start(t.id)); } })),
    ...([["face", "Choose faces"], ["edge", "Choose edges"], ["corner", "Choose corners"], ["piece", "Choose the pieces a part is made of"]] as const).map(([a, label]) => ({ group: "Design tools", label, icon: Icons[a === "piece" ? "pieces" : a], off: !model || locked, run: () => { setMode("design"); tools.setAim(a); } })),
    ...(sel.length && mode === "design" ? [
      { group: "Chosen part", label: "Duplicate", icon: Icons.copy, keys: "⌘D", off: locked, run: () => parts.copies(sel, "copy") },
      { group: "Chosen part", label: "Rename", icon: Icons.pen, off: locked || sel.length > 1, run: () => parts.setAsk({ kind: "rename", list: sel }) },
      { group: "Chosen part", label: "Pattern", icon: Icons.pattern, off: locked || sel.length > 1, run: () => parts.setAsk({ kind: "pattern", list: sel }) },
      { group: "Chosen part", label: "Join the chosen parts", icon: Icons.join, words: "union combine", off: locked || sel.length < 2, run: () => parts.combine(sel, "join") },
      { group: "Chosen part", label: "Cut the others from the first", icon: Icons.subtract, words: "subtract difference combine", off: locked || sel.length < 2, run: () => parts.combine(sel, "cut") },
      { group: "Chosen part", label: "Keep only the overlap", icon: Icons.overlap, words: "intersect combine", off: locked || sel.length < 2, run: () => parts.combine(sel, "overlap") },
      { group: "Chosen part", label: "Delete", icon: Icons.trash, keys: "⌫", off: locked, run: () => parts.remove(sel) },
    ] : []),
    { group: "Design tools", label: "Insert a model", icon: Icons.insert, words: "import part assembly place file", off: !model || locked, run: () => { setMode("design"); insertModel(); } },
    { group: "Design tools", label: "Pull the parts apart", icon: Icons.explode, words: "explode exploded view assembly", off: (model?.parts.length ?? 0) < 2, run: () => { setMode("design"); setApart(apart ? 0 : 0.5); } },
    { group: "Design tools", label: "Check clearance", icon: Icons.mate, words: "interference collision clash gap", off: (model?.parts.length ?? 0) < 2, run: () => { setMode("design"); acts.CLEARANCE(); } },
    { group: "Design tools", label: "Configurations", icon: Icons.table, words: "table variants sets sizes equations family", off: !model || locked, run: () => { setMode("design"); setTable(true); } },
    ...PAINTS.map(([p, label]) => ({ group: "View", label: `Colour by: ${label.toLowerCase()}`, icon: Icons.drop, words: "analysis check mould radius wall thin", off: !model, run: () => { setMode("design"); setEyes({ paint: p }); } })),
    { group: "View", label: "Save this view", icon: Icons.camera, words: "camera bookmark", off: mode === "draft", run: saveView },
    ...cams.map((c, i) => ({ group: "View", label: `Go to ${c.name}`, icon: Icons.camera, keys: `⌥${i + 1}`, run: () => view.current?.goTo(c.cam) })),
    { group: "View", label: unit === "mm" ? "Show sizes in inches" : "Show sizes in millimetres", icon: Icons.sizes, words: "units imperial metric", run: () => setUnitState(unit === "mm" ? "in" : "mm") },
    { group: "Go to", label: "Draft", icon: Icons.pen, keys: "⌘1", words: "drawing 2d", run: () => setMode("draft") },
    { group: "Go to", label: "Design", icon: Icons.cube, keys: "⌘2", words: "model 3d", run: () => setMode("design") },
    { group: "Go to", label: "Print", icon: Icons.layers, keys: "⌘3", words: "bambu slicer", run: () => { setMode("print"); setMaking(false); } },
    { group: "Go to", label: "Can a shop make it?", icon: Icons.test, words: "machine mill lathe turn sheet metal bend cnc laser plate manufacture", off: !model, run: () => { setMode("print"); setMaking(true); setPanels({ showRight: true }); } },
    ...TESTS.map((t) => ({ group: "Go to", label: t.label, about: "Simulate", icon: t.id === "flow" ? Icons.wind : t.id === "motion" ? Icons.turn : t.id === "engine" ? Icons.around : t.id === "goals" ? Icons.check : t.id === "explore" ? Icons.test : Icons.bed, keys: t.id === test ? "⌘4" : undefined, words: `simulate ${t.about} cfd fea strength`, run: () => setMode(t.id) })),
    ...([["script", "Script"], ["versions", "Versions"], ["help", "Help with the script language"]] as const).map(([t, label]) => ({ group: "Go to", label, icon: Icons.file, run: () => { setMode("design"); setTab(t); setPanels({ showRight: true }); } })),
    ...(model?.params ?? []).map((p) => ({ group: "Sizes", label: cap(p.name), about: String(+p.value.toFixed(3)), icon: Icons.sizes, words: "size parameter", off: locked, run: () => { setMode("design"); setTab("sizes"); setPanels({ showRight: true }); keep("section:sizes", true); setTimeout(() => document.getElementById(`size-${p.name}`)?.focus(), 80); } })),
    ...(mode === "draft" ? Object.entries(COMMANDS).map(([n, c]) => ({ group: "Drawing commands", label: c[0], about: n, icon: Icons.pen, run: () => engine.start(n) })) : []),
    { group: "File", label: "New part", icon: Icons.cube, off: locked, run: newPart },
    { group: "File", label: "New drawing", icon: Icons.pen, off: locked, run: () => { setMode("draft"); newDrawing(); } },
    { group: "File", label: "Open a model", icon: Icons.open, off: locked, run: () => void open() },
    { group: "File", label: "Open a file from another program", icon: Icons.open, words: "step stl 3mf obj svg import cad solidworks fusion mesh file stp", off: locked, run: () => { setMode("design"); void openCad(); } },
    { group: "File", label: "Open a DXF drawing", icon: Icons.open, off: locked, run: () => void openDrawing() },
    { group: "File", label: "Save the model", icon: Icons.save, run: () => void save("script") },
    { group: "File", label: "Save a copy to share", icon: Icons.save, words: "project send without chats", off: !model, run: io.share },
    { group: "File", label: "Unsaved work", icon: Icons.file, words: "recover lost autosave backup crash", run: io.unsaved },
    { group: "File", label: "Go back to the saved file", icon: Icons.undo, words: "revert discard", off: locked || !path || !proj.dirty, run: io.revert },
    { group: "File", label: "Export the script", icon: Icons.save, words: "rhai text code", off: !script, run: io.rhai },
    { group: "File", label: "Export STEP", icon: Icons.save, off: !model, run: () => void save("step") },
    { group: "File", label: "Export 3MF", icon: Icons.save, off: !model, run: () => void save("3mf") },
    { group: "File", label: "Export STL", icon: Icons.save, off: !model, run: () => void save("stl") },
    { group: "File", label: "Export picture", icon: Icons.save, words: "png image", off: !model, run: () => void save("png") },
    ...recent.map((p) => ({ group: "Recent", label: plain(p)!, about: p.split(/[/\\]/).slice(-2, -1)[0], icon: Icons.file, off: locked, run: () => void openAt(p) })),
    ...(boot?.examples ?? []).map((x) => ({ group: "Examples", label: x.name, icon: Icons.cube, off: locked, run: () => { example(x); setMode("design"); } })),
    ...LOOKS.map(([look, label]) => ({ group: "View", label, icon: Icons.look, words: "style", off: mode === "draft", run: () => setEyes({ look }) })),
    { group: "View", label: eyes.flat ? "Turn perspective on" : "Turn perspective off", icon: Icons.look, keys: "O", words: "orthographic parallel", run: () => setEyes({ flat: !eyes.flat }) },
    { group: "View", label: "Show only the model", icon: Icons.eye, keys: "⌘.", words: "hide panels focus", run: focus },
    { group: "View", label: "Light theme", icon: Icons.sun, run: () => setTheme("light") },
    { group: "View", label: "Dark theme", icon: Icons.moon, run: () => setTheme("dark") },
    { group: "View", label: `Match the ${COMPUTER}'s theme`, icon: Icons.sun, words: "system auto", run: () => setTheme("system") },
    { group: "Tessel", label: "Accounts and sign-in", icon: Icons.person, run: () => setShowAccounts(true) },
    { group: "Tessel", label: "Problem report", icon: Icons.warn, words: "bug crash error log support", run: io.report },
    { group: "Tessel", label: "Keyboard shortcuts", icon: Icons.keys, keys: "?", run: () => setKeys(true) },
  ], [asking]); // eslint-disable-line

  const drag = useRef(0);
  const examples = useMemo(() => boot?.examples.map((x) => ({ label: x.name, onSelect: () => example(x) })) ?? [], [boot, load]);
  const mainAccount = accounts?.find((a) => a.id === "claude:");

  return (
    <div className="app" data-mac={(inApp && isMac) || undefined} data-sizing={sizing || undefined} data-left={panels.showLeft || undefined} data-right={panels.showRight || undefined} data-sketch={(mode === "design" && !!sketchOn?.session) || undefined}
      style={{ "--left": `${space.left}px`, "--right": `${space.right}px`, "--chat": `${left}px`, "--side": `${right}px` } as React.CSSProperties}>
      <div className="stage" ref={host} style={flat ? { visibility: "hidden" } : undefined} />
      {flat && (
        <DraftView engine={engine} ghost={ghost && { ...ghost, name: live.current.name }} dark={dark} inset={space} say={say} onSave={() => void saveDrawing()} onOpen={() => void openDrawing()} onNew={newDrawing}
          onPdf={(pdf) => void attempt(async () => { const to = await pickSave(`${plain(plan) ?? "drawing"}.pdf`); if (!to) return; await call("save", { path: to, kind: "bytes", text: pdf }); say(`Saved ${fileName(to)}`, false, to); })}
          onSolid={(kind, ents, value, axis) => { const src = toSolid(kind, ents, value, axis); load(src, "Made from a drawing"); setMode("design"); return "Made a solid. It is in Design."; }}
          onViews={() => void attempt(async () => {
            if (!model) throw new Error("There is no model yet. Make one in Design.");
            const data = await bin("mesh"), n = new Uint32Array(data), f = new Float32Array(data), edges: number[] = [];
            for (let p = 0, at = 1; p < n[0]; p++) { const c = n[at], e = n[at + 1]; at += 2 + c * 6; for (let i = 0; i < e * 6; i++) edges.push(f[at + i]); at += e * 7 + c / 3; }
            engine.change(() => views(new Float32Array(edges), model.min, model.max, engine.doc.units.unit).forEach((v) => engine.add(v)));
            engine.shell.zoom?.("extents");
            say("Added front, top and right views. Edges behind the part show too.");
          })} />
      )}
      {mode === "design" && sketchOn && model && <Sketching session={sketchOn.session} setSession={(session) => setSketchOn({ session })} script={shown} names={model.parts.map((p) => p.name)} reach={Math.hypot(...[0, 1, 2].map((k) => Math.max(Math.abs(model.min[k]), Math.abs(model.max[k])) * 2))}
        face={tools.spots.findLast((s) => s.kind === "face" && s.flat) ?? null} locked={locked} dark={dark} inset={space} say={say} onDraw={(n) => sketched(-1 - n)} onClose={() => setSketchOn(null)} onChange={(src, label, pick) => { setSketchOn(null); tools.setAim("part"); shape(src, label, pick); }} />}
      <div className="drag" data-tauri-drag-region />
      <nav className="top" data-tauri-drag-region="deep">
        <div className="top-start">
        {!panels.showLeft && <Tooltip content="Show the agent" shortcut="⌘B"><IconButton icon={Icons.left} label="Show the agent" size="sm" onClick={() => setPanels({ showLeft: true })} /></Tooltip>}
        <DropdownMenu aria-label="File" width={230}
          trigger={({ toggle, triggerProps }) => <Button variant="secondary" size="sm" icon={Icons.file} title="New, open, save and export" {...triggerProps} onClick={toggle}><span className="file-name">{flat ? plain(plan) ?? "Untitled" : plain(path) ?? (proj.name || "Untitled")}</span>{!flat && proj.dirty && <i className="unsaved" title={path ? "Changed since you saved it" : "In no file yet. Tessel keeps it for you"} />}</Button>}
          items={flat ? [
            { label: "New drawing", icon: Icons.file, disabled: locked, onSelect: newDrawing },
            { label: "Open DXF", icon: Icons.open, shortcut: "⌘O", disabled: locked, onSelect: openDrawing },
            ...(recent.length ? [{ label: "Open recent", disabled: locked, submenu: recent.map((p) => ({ label: plain(p)!, onSelect: () => void openAt(p) })) }] : []),
            { label: "Save", icon: Icons.save, shortcut: "⌘S", divider: true, onSelect: () => saveDrawing() },
            { label: "Save as", onSelect: () => saveDrawing(true) },
            { label: "Print to PDF", icon: Icons.printer, shortcut: "⌘P", divider: true, onSelect: () => engine.start("PLOT") },
          ] : [
            { label: "New part", icon: Icons.cube, shortcut: "⌘N", disabled: locked, onSelect: newPart },
            { label: "Open", icon: Icons.open, shortcut: "⌘O", disabled: locked, onSelect: open },
            ...(recent.length ? [{ label: "Open recent", disabled: locked, submenu: recent.map((p) => ({ label: plain(p)!, onSelect: () => void openAt(p) })) }] : []),
            { label: "Examples", icon: Icons.layers, submenu: examples, disabled: locked },
            { label: "Unsaved work", description: "Models with changes that are in no file", onSelect: io.unsaved },
            { label: "Open from another program", icon: Icons.open, description: "STEP, STL, 3MF, OBJ, SVG and more", disabled: locked, onSelect: openCad },
            { label: "Insert a model", icon: Icons.insert, description: "Its parts beside the ones here", disabled: locked || !model, onSelect: insertModel },
            { label: "Save", icon: Icons.save, shortcut: "⌘S", divider: true, onSelect: () => save("script") },
            { label: "Save as", shortcut: "⇧⌘S", onSelect: () => save("script", true) },
            { label: "Save a copy to share", description: "Without your chats and versions", disabled: !model, onSelect: io.share },
            ...(path && proj.dirty ? [{ label: "Go back to the saved file", disabled: locked, onSelect: io.revert }] : []),
            { label: "Export", icon: Icons.layers, divider: true, disabled: !script, submenu: [
              { label: "STEP", description: `For other CAD programs: ${curves(model).short}`, disabled: !model, onSelect: () => save("step") },
              { label: "3MF", description: "For slicers, keeps parts and colours", disabled: !model, onSelect: () => save("3mf") },
              { label: "STL", disabled: !model, onSelect: () => save("stl") },
              { label: "Picture", disabled: !model, onSelect: () => save("png") },
              { label: "Script", description: "Plain text, without versions and tests", onSelect: () => save("rhai") },
            ] },
          ]} />
        </div>
        <SegmentedControl aria-label="Workspace" value={isTest(mode) ? "sim" : mode} onChange={(m) => setMode(m === "sim" ? test : m)}
          options={[{ value: "draft", label: "Draft", ariaLabel: "Draft", hint: "Draft", shortcut: "⌘1", icon: Icons.pen }, { value: "design", label: "Design", ariaLabel: "Design", hint: "Design", shortcut: "⌘2", icon: Icons.cube }, { value: "print", label: "Print", ariaLabel: "Print", hint: "Print", shortcut: "⌘3", icon: Icons.layers }, { value: "sim", label: "Simulate", ariaLabel: "Simulate", hint: "Simulate", shortcut: "⌘4", icon: Icons.test }]} />
        <div className="top-end">
          <Tooltip content="Undo" shortcut="⌘Z"><IconButton icon={Icons.undo} label="Undo" size="sm" disabled={locked || (board ? !board.canUndo : !proj.undo)} onClick={() => (board ? board.undo() : travel(-1))} /></Tooltip>
          <Tooltip content="Redo" shortcut="⇧⌘Z"><IconButton icon={Icons.redo} label="Redo" size="sm" disabled={locked || (board ? !board.canRedo : !proj.redo)} onClick={() => (board ? board.redo() : travel(1))} /></Tooltip>
          <Tooltip content="Search everything" shortcut="⌘K"><IconButton icon={Icons.search} label="Search everything" size="sm" onClick={() => setAsking(true)} /></Tooltip>
          <DropdownMenu aria-label="Settings" align="end" width={220} trigger={({ toggle, triggerProps }) => <Tooltip content="Settings"><IconButton icon={Icons.gear} label="Settings" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>}
            items={[
              ...([["system", `Match the ${COMPUTER}`], ["light", "Light"], ["dark", "Dark"]] as const).map(([v, label]) => ({ label, type: "radio" as const, checked: theme === v, onSelect: () => setTheme(v) })),
              { label: "Grid on the bed", type: "checkbox", checked: grid, divider: true, onSelect: () => setGrid(!grid) },
              { label: "Sizes in", submenu: ([["mm", "Millimetres"], ["in", "Inches"]] as const).map(([v, label]) => ({ label, type: "radio" as const, checked: unit === v, onSelect: () => setUnitState(v) })) },
              { label: "Usual panel widths", onSelect: () => setPanels(PANELS) },
              { label: "Keyboard shortcuts", icon: Icons.keys, shortcut: "?", divider: true, onSelect: () => setKeys(true) },
              { label: "Accounts and sign-in", icon: Icons.person, onSelect: () => setShowAccounts(true) },
              { label: "Problem report", icon: Icons.warn, onSelect: io.report },
            ]} />
          <Tooltip content={panels.showRight ? "Hide the side panel" : "Show the side panel"} shortcut="⌥⌘B"><IconButton icon={Icons.rightSide} label="Side panel" size="sm" pressed={panels.showRight} onClick={() => setPanels({ showRight: !panels.showRight })} /></Tooltip>
        </div>
      </nav>

      {panels.showLeft && <><Chat items={items} chat={poll?.chat ?? null} accounts={accounts} prefs={prefs} setPrefs={setPrefs} flat={flat} draft={draft} setDraft={setDraft}
        onAsk={ask} files={files} setFiles={setFiles} adding={adding} about={mode === "design" && !locked ? tools.label : null} onForget={() => { tools.close(); tools.setAim("part"); setPart(-1); }} onAttach={addFiles} onShot={shoot} skills={skills} onStop={stop} onAccounts={() => setShowAccounts(true)} queued={queued} setQueued={setQueued} script={script} onTurn={turned} say={say} onModel={(src, title) => { load(src, `From the chat "${title}"`); setMode("design"); say("The model from that chat is back. Undo returns to the one you had."); }} ideas={ideas} onCopy={(t) => copy(t, "Message")} onHide={() => setPanels({ showLeft: false })} />
        <Edge side="left" width={left} min={290} max={Math.min(560, vw - space.right - 460)} usual={PANELS.left} onWidth={(left, done) => { setSizing(!done); setPanels({ left }, done); }} /></>}
      {panels.showRight && <Edge side="right" width={right} min={wide ? 340 : 298} max={Math.min(760, vw - space.left - 460)} usual={wide ? PANELS.wide : PANELS.right} onWidth={(w, done) => { setSizing(!done); setPanels(wide ? { wide: w } : { right: w }, done); }} />}

      {panels.showRight && mode === "design" && (model || error) && (
        <DesignPanel tab={tab} setTab={setTab} model={model} check={check} material={prefs.material} density={boot?.materials.find((m) => m.name === prefs.material)?.density ?? 1.24} script={script} shown={shown} cut={cut} onRoll={roll} onHistory={change} onShape={(src, label) => shape(src, label)} apart={apart} setApart={setApart} onInsert={insertModel} onChoose={(l) => { tools.setAim("part"); setSel(l); }} onTable={() => setTable(true)}
          onUse={(set) => { const t = C.read(script); if (t.ok && t.table) change(C.write(script, { ...t.table, active: set }), `Configuration: ${set}`); else if (!t.ok) say(t.why, true); }} say={say} error={error} locked={locked} language={boot?.language ?? ""} base={base}
          sel={sel} hidden={hidden} onPick={(i, add) => setSelState((l) => (!(add || tools.tool?.need === "parts") ? (l.length === 1 && l[0] === i ? [] : [i]) : l.includes(i) ? l.filter((j) => j !== i) : [...l, i]))} onHidden={setHidden} onHover={(i) => view.current?.light(i)}
          partMenu={(list) => parts.menu(list)} onRename={(i) => parts.setAsk({ kind: "rename", list: [i] })} adds={parts.adds()} onRowMenu={(i, x, y) => live.current.menu(i, x, y)} unit={unit}
          proj={proj} onVersion={goTo} live={locked ? poll?.chat.live ?? null : null} work={work} agent={live.current.name} tools={tools} row={row} onRow={(n) => { setRow(n); setTab("script"); }}
          onReset={() => void attempt(reset)} onFix={fix} onCopy={copy} onScript={edit} onCommit={commit}
          onLive={(p, v) => { cancelAnimationFrame(drag.current); drag.current = requestAnimationFrame(() => build(script, { set: { [p.name]: v }, cut })); }} />
      )}
      {panels.showRight && mode === "print" && making && <MakePanel head={<MakeHead making onMaking={setMaking} />} rev={rev} view={view.current} locked={locked} say={say} onAsk={(t) => { setDraft(t); write(); }} />}
      {panels.showRight && mode === "print" && !making && boot && (
        <PrintPanel head={<MakeHead making={false} onMaking={setMaking} />} bed={bed} prefs={prefs} setPrefs={setPrefs} machines={boot.machines} materials={boot.materials} poll={poll} printer={poll?.printer ?? boot.printer}
          slicer={boot.slicer} layers={layers} locked={locked} light={(l) => view.current?.plate.light(l)} onSlice={slice} onStop={() => void call("slice_stop")} onExport={save} say={say}
          onAsk={(t) => { setDraft(t); write(); }} onOpenInSlicer={() => attempt(() => call("handoff", bed.ask))} />
      )}
      {panels.showRight && mode === "flow" && swift && (
        <FastPanel head={<TestHead at="flow" onTest={setMode} />} choice={<AirChoice fast onFast={airOn} />} setup={rush} onSetup={setRush} sim={poll?.sims.gas ?? null} answer={rushed} parts={model?.parts.map((p) => p.name) ?? []} busy={locked || !model}
          onRun={() => void sim("gas", fastAsk(rush))} onStop={() => halt("gas")} />
      )}
      {panels.showRight && mode === "flow" && !swift && (
        <FlowPanel choice={<AirChoice fast={false} onFast={airOn} />} head={<TestHead at="flow" onTest={setMode} />} runs={runs} onForget={() => setRuns([])} prefs={prefs} setPrefs={setPrefs} flow={poll?.flow ?? null} stale={flowRev >= 0 && flowRev !== rev} busy={locked || !model} flags={flags} plane={plane}
          setFlags={(f) => { setFlagsState(f); view.current?.setFlags(f); }} setPlane={(k) => { setPlaneState(k); view.current?.setPlane(k); }}
          onRun={flow} onStop={() => void call("flow_stop")} parts={where} spinners={spinners} onSpin={setChosen} fast={fast} onFast={setFast} gaps={gaps}
          onImprove={() => {
            const f = prefs.flow;
            setDraft(`Lower the drag of this shape with ${f.fluid} going ${f.direction} at ${f.speed} m/s${f.ground ? " over moving ground" : ""}. It is ${poll?.flow.report?.cd.toFixed(2)} Cd now. Keep its size and purpose, and measure the result.`);
          }} />
      )}
      {panels.showRight && mode === "motion" && (
        <MotionPanel head={<TestHead at="motion" onTest={setMode} />} motion={motion} joints={model?.joints ?? null} player={player} stale={!!ran && !poll?.sims.motion.fits} busy={locked || !model}
          onRun={() => void sim("motion")} onStop={() => halt("motion")}
          onAsk={() => setDraft("Add the joints and motors that make this move as it should, then run the movement and check that nothing collides.")}
          onStress={(part, at) => { stressStore.set({ part, moment: +at.toFixed(3), holds: [], pushes: [], floor: false, wind: false, heat: false }); stressStore.test("load"); setMode("stress"); }} />
      )}
      {panels.showRight && mode === "goals" && (
        <GoalsPanel head={<TestHead at="goals" onTest={setMode} />} goals={goals} check={poll?.goals ?? null} busy={locked || !model} onRun={() => void judge()} onStop={() => void call("goals_stop")} onAsk={(t) => { setDraft(t); write(); }} />
      )}
      {panels.showRight && mode === "engine" && (
        <EnginePanel head={<TestHead at="engine" onTest={setMode} />} engine={jet} at={engineAt} setup={engineSetup} stale={!!burnt && !poll?.sims.engine.fits} busy={locked || !model}
          onAt={setEngineAt} onSetup={setEngineSetup} onRun={() => void fire()} onStop={() => halt("engine")} />
      )}
      {panels.showRight && mode === "stress" && (
        <StressPanel sims={poll?.sims ?? null} sums={sums} ring={ring} onRing={setRing} onMore={(k) => void more(k)} onHalt={halt} moving={moves && { end: moves.track.times.at(-1) ?? 0, parts: [...new Set(moves.report.parts.map((p) => p.name))] }} head={<TestHead at="stress" onTest={setMode} />} model={model} material={prefs.material} stress={poll?.stress ?? null} stale={!!poll?.stress.report && !poll.stress.fits} busy={locked || !model} windy={flowRev === rev && !!poll?.flow.report && !poll.flow.spinners.length && !poll.flow.running}
          onRun={strain} onStop={() => void call("stress_stop")}
          onStrengthen={(why) => {
            const { setup } = stressStore.get(), a = poll?.stress.settings ?? askOf(setup), strong = (poll?.stress.report?.safety ?? 0) >= 3 && !poll?.stress.withheld.length;
            setDraft(`${strong ? "Make this lighter, and keep a safety factor of 2 or more" : "Make this stronger, so that it holds with a safety factor of 2 or more"}. In the last check ${why}, with ${JSON.stringify({ part: a.part, holds: a.holds, loads: a.loads, ...(a.moment === undefined ? {} : { moment: a.moment }), ...(a.heat ? { heat: true } : {}) })}. Keep its size and purpose, and check the stress of the result.`);
          }} />
      )}

      {panels.showRight && mode === "explore" && (
        <ExplorePanel head={<TestHead at="explore" onTest={setMode} />} script={script} model={model} poll={poll?.explore ?? null} material={prefs.material} busy={locked || !model || cut !== null} look={look}
          onStress={() => { stressStore.test("load"); setMode("stress"); }} onShow={(src, done) => (src === null ? restore() : trial(src, done))} onTake={change} />
      )}

      {mode === "design" && <Ribbon t={tools} locked={locked || !model} />}
      <div className="tools" data-flat={flat || undefined}>
        <WorkBar work={proj} say={say} onSave={() => void attempt(() => proj.save({ as: true }))} />
        {versus && <CompareKey c={versus} unit={unit} onClose={endVersus} />}
        {cut !== null && !locked && <div className="float rolled" role="status"><i>{Icons.undo}</i><p><b>Rolled back.</b> {model?.extra.rolled ? `${model.extra.rolled.replace(/^Rolled back: t/, "T").replace(/ out of this model$/, " out")}${mode === "design" ? "" : ", here too"}.` : "The steps below the bar are left out."}</p><Button size="sm" variant="secondary" onClick={() => roll(null)}>Roll forward</Button></div>}
        {locked && poll && <LiveBar poll={poll} name={live.current.name} items={poll.chat.work?.id === poll.chat.id ? items : []} onStop={stop} />}
        {mode === "print" && !making && layers > 0 && !locked && <LayerBar pieces={bed.solid} setPieces={bed.setSolid} layers={layers} layer={layer} height={poll?.slice.summary?.height ?? prefs.slice.layer} each={each[layer - 1]} setLayer={(n) => { setLayerState(n); view.current?.setLayer(n); }} />}
        {mode === "design" && !locked && model && (tools.tool ? <ToolBar key={tools.tool.id} t={tools} unit={unit} /> : (tools.chosen || tools.spots.length > 0) && <ChosenBar t={tools} unit={unit} handle={handle} setHandle={setHandle} drag={grab} onAsk={write} view={view.current} onCut={cutAt} />)}
        {mode === "design" && sel.length > 0 && !tools.owns && !locked && model && <PartBar parts={parts} sel={sel} handle={handle} setHandle={setHandle} snap={snap} setSnap={setSnap} unit={unit} drag={grab} view={view.current} locked={locked} color={sel.length === 1 ? model.parts[sel[0]]?.color ?? null : null} />}
        {!flat && <ViewBar eyes={eyes} set={setEyes} onView={(v) => view.current?.view(v, false, v === "iso" && mode === "design" && sel.length === 1 ? sel[0] : -1)} views={viewItems()} adds={null} refs={model?.extra.refs ?? []} across={view.current?.across ?? 100} unit={unit} design={mode === "design"} frame={mode === "design" ? (bar) => <CommandLine t={tools} locked={locked || !model}>{bar}</CommandLine> : undefined} />}
      </div>

      {mode === "design" && eyes.paint !== "none" && model && !locked && <PaintKey paint={eyes.paint} range={range[eyes.paint]} setRange={(r) => setRange((o) => ({ ...o, [eyes.paint]: r }))} thinnest={thin?.rev === rev && Number.isFinite(thin.least) ? thin.least : null} unit={unit} onClose={() => setEyes({ paint: "none" })} />}
      {down ? (
        <div className="starting"><EmptyState bare icon={Icons.warn} title="Tessel did not start" text={down} action={<Button variant="secondary" icon={Icons.refresh} onClick={() => location.reload()}>Try again</Button>} /></div>
      ) : !model && !error && !flat && <div className="starting" role="status"><Spinner size={18} /><p>{boot ? "Building the model" : "Starting"}</p></div>}

      {error && !locked && !flat && <div className="toast toast-bad" role="alert"><span>{Icons.warn}</span><p><strong>The script does not build yet.</strong> {error}</p><span className="row"><Button size="sm" variant="ghost" onClick={() => { setTab("script"); setMode("design"); setPanels({ showRight: true }); }}>Show</Button>{account?.ready && <Button size="sm" variant="secondary" icon={Icons.spark} onClick={fix}>Fix it</Button>}</span></div>}
      {toast && !(error && !locked && !flat) && (
        <div className={`toast ${toast.bad ? "toast-bad" : ""}`} role="status" key={toast.id}>
          <span>{toast.bad ? Icons.warn : Icons.check}</span><p>{toast.text}</p>
          {toast.path && <button className="link" onClick={() => void reveal(toast.path!)}>Show</button>}
        </div>
      )}

      {dropping && <div className="dropping"><p>Drop to give it to the agent<small>Models, drawings and files of other CAD programs open, unless you drop them on the chat</small></p></div>}
      <Palette open={asking} onClose={() => setAsking(false)} actions={actions} />
      <MenuAt at={menu} items={menu?.items ?? []} label={menu?.label ?? ""} onClose={() => setMenu(null)} />
      <PartDialogs parts={parts} />
      <Import job={cads[0] ?? null} more={cads.length - 1} unit={unit} model={!!model?.parts.length && !error} onClose={() => setCads((l) => l.slice(1))} onAdd={insertScript} onNew={async (src, name, at) => { await proj.create(name, src, `Opened ${name}`); toDesign(); if (at) remember(at); }} />
      <WorkDialogs work={proj} locked={locked} say={say} />
      <Compare work={proj} unit={unit} onShow={showVersus} />
      <Configs open={table} onClose={() => setTable(false)} model={model} script={script} onChange={change} say={say} />
      <Dialog open={!!naming} onOpenChange={(o) => !o && setNaming(null)} title={naming?.at === null ? "Save this view" : "Rename the view"} size="sm" footer={<><Button variant="secondary" onClick={() => setNaming(null)}>Cancel</Button><Button disabled={!naming?.name.trim()} onClick={nameView}>Save</Button></>}>
        <form className="form" onSubmit={(e) => { e.preventDefault(); nameView(); }}><TextField label="Name" autoFocus value={naming?.name ?? ""} onFocus={(e) => e.target.select()} onChange={(e) => setNaming((o) => o && { ...o, name: e.target.value })} hint={naming?.at === null ? `It goes under Views. ⌥${Math.min(9, cams.length + 1)} goes back to it` : undefined} /></form>
      </Dialog>
      <Shortcuts open={keys} onOpenChange={setKeys} />

      <Dialog open={showAccounts} onOpenChange={setShowAccounts} title="Work with your own agent" size="md"
        description={`Tessel uses the Claude Code or Codex sign-in on this ${COMPUTER}, so agents run on the plan you already pay for. Tessel never sees your password.`}
        footer={<Button onClick={() => setShowAccounts(false)}>Done</Button>}>
        {!accounts && <p className="looking" role="status"><Spinner />Looking for your accounts</p>}
        <ul className="accounts">
          {(accounts ?? []).map((a) => (
            <li key={a.id}>
              <span className="dot" data-on={a.ready || undefined} />
              <div><strong>{a.label}</strong><span>{a.detail}</span></div>
              {a.ready
                ? a.id === prefs.account ? <span className="using">In use</span> : <Button size="sm" variant="secondary" onClick={() => setPrefs({ account: a.id, model: "" })}>Use</Button>
                : <Button size="sm" onClick={() => attempt(() => call("sign_in", { tool: a.tool, dir: a.dir }))}>Sign in</Button>}
            </li>
          ))}
        </ul>
        <div className="row">
          <Button size="sm" variant="ghost" icon={Icons.refresh} onClick={() => { setAccounts(null); void findAccounts(); }}>Check again</Button>
          {mainAccount && !mainAccount.ready && mainAccount.detail.includes("not installed") && <Button size="sm" variant="ghost" onClick={() => openUrl("https://claude.com/claude-code")}>Get Claude Code</Button>}
        </div>
      </Dialog>
    </div>
  );
}
