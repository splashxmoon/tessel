import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Tooltip } from "@/components/ui/tooltip";
import { Chat } from "@/components/Chat";
import { DesignPanel } from "@/components/DesignPanel";
import { FlowPanel, type Flags } from "@/components/FlowPanel";
import { Icons } from "@/components/icons";
import { PrintPanel } from "@/components/PrintPanel";
import { Slider } from "@/components/Slider";
import { bin, call, DEFAULTS, inApp, openUrl, pickOpen, pickSave, reveal, type Account, type ChatItem, type Check, type ModelInfo, type Param, type Poll, type Prefs, type Start } from "@/lib/api";
import { Viewport, type Mode } from "@/lib/viewport";
import { blank, Engine, type Doc } from "@/draft/commands.ts";
import { DraftView } from "@/draft/DraftView";
import { readDxf, toSolid, views, writeDxf } from "@/draft/files.ts";

const NEW = `// A new part. Sizes in millimetres.
let width = param("width", 40.0, 10.0, 120.0);
let depth = param("depth", 30.0, 10.0, 120.0);
let height = param("height", 12.0, 2.0, 80.0);
let hole = param("hole", 6.0, 0.0, 20.0);

let body = rounded_box(width, depth, height, 4);
if hole > 0.0 { body -= cylinder(hole / 2, height + 2).move(0, 0, -1); }
body
`;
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
  const [boot, setBoot] = useState<Start | null>(null);
  const [mode, setMode] = useState<Mode>("design");
  const [script, setScript] = useState("");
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
  const [cut, setCut] = useState(1);
  const [cutting, setCutting] = useState(false);
  const [flowRev, setFlowRev] = useState(-1);
  const [dark, setDark] = useState(document.documentElement.classList.contains("dark"));
  const [path, setPath] = useState<string | null>(null);
  const [past, setPast] = useState<{ list: string[]; at: number }>({ list: [], at: -1 });
  const [engine] = useState(() => new Engine());
  const [, sketched] = useState(0);
  const [plan, setPlan] = useState<string | null>(null);
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<Viewport | null>(null);
  const live = useRef({ script: "", prefs: DEFAULTS, rev: 0, items: 0, chatRev: 0, field: 0, flowing: false, slicing: false, polling: false, drawn: 0 });
  live.current.script = script;
  live.current.prefs = prefs;

  const say = useCallback((t: string, bad = false, at?: string) => setToast({ text: t, bad, path: at, id: Date.now() }), []);
  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.bad ? 9000 : 4500);
    return () => clearTimeout(t);
  }, [toast]);

  // ---- Building ----

  const building = useRef<{ busy: boolean; next: (() => void) | null }>({ busy: false, next: null });
  /** One build at a time; only the latest request waits its turn. */
  const build = useCallback((src: string, opts: { set?: Record<string, number>; fit?: boolean; keep?: boolean } = {}) => {
    const run = async () => {
      building.current.busy = true;
      try {
        const r = await call<{ rev: number; model: ModelInfo }>("build", { script: src, set: opts.set ?? {} });
        const data = await bin("mesh");
        view.current?.setModel(data, r.model.parts.map((p) => p.color), r.model.min, r.model.max, !!opts.fit);
        live.current.rev = r.rev;
        // A drag in progress must not reset the slider under the pointer.
        if (!opts.set) setModel(r.model);
        setRev(r.rev);
        setError(null);
        setLayers(0);
        view.current?.setPaths(null);
        if (opts.keep) setPast((p) => p.list[p.at] === src ? p : { list: [...p.list.slice(0, p.at + 1), src].slice(-100), at: Math.min(p.at + 1, 99) });
      } catch (e) {
        if (text(e) !== "superseded") setError(text(e));
      } finally {
        building.current.busy = false;
        const n = building.current.next;
        building.current.next = null;
        n?.();
      }
    };
    if (building.current.busy) building.current.next = run;
    else void run();
  }, []);
  const load = useCallback((src: string, fit = true) => {
    setScript(src);
    build(src, { fit, keep: true });
  }, [build]);
  const typing = useRef(0);
  const edit = (src: string) => {
    setScript(src);
    clearTimeout(typing.current);
    typing.current = window.setTimeout(() => build(src, { keep: true }), 450);
  };
  const commit = async (p: Param, value: number) => {
    const baked = await call<string | null>("bake", { script, name: p.name, value, whole: p.whole });
    if (baked === null) return say(`"${p.name}" is worked out in the script, so change it there.`, true);
    setScript(baked);
    build(baked, { keep: true });
  };
  const travel = (d: number) => {
    const at = past.at + d;
    if (past.list[at] === undefined) return;
    setPast({ ...past, at });
    setScript(past.list[at]);
    build(past.list[at]);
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
    v.setInset(372, 332);
    void call<Start>("start").then((s) => {
      setBoot(s);
      const kept = s.drawing as Doc | null;
      if (kept && Array.isArray(kept.ents) && Array.isArray(kept.layers)) engine.load({ ...blank(), ...kept });
      let doc = engine.doc, wait = 0;
      engine.listen(() => {
        sketched(engine.version);
        if (engine.doc === doc) return;
        doc = engine.doc;
        clearTimeout(wait);
        wait = window.setTimeout(() => void call("keep_drawing", { doc }).catch(() => {}), 800);
      });
      if (s.prefs) setPrefsState({ ...DEFAULTS, ...s.prefs, slice: { ...DEFAULTS.slice, ...s.prefs.slice }, flow: { ...DEFAULTS.flow, ...s.prefs.flow } });
      load(s.script ?? s.examples[0].script);
      void findAccounts();
      if (s.printer.printer?.has_code) void call("printer_connect", { printer: null }).catch(() => {});
    }).catch((e) => say(text(e), true));
    return () => { v.dispose(); view.current = null; };
  }, []); // eslint-disable-line

  useEffect(() => { view.current?.setMode(mode); }, [mode]);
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
    document.documentElement.classList.toggle("dark", dark);
    view.current?.setDark(dark);
  }, [dark]);

  // ---- Watching the work ----

  const look = useCallback(async () => {
    const l = live.current;
    if (l.polling) return;
    l.polling = true;
    try {
      const p = await call<Poll>("poll", { chat: l.items });
      setPoll(p);
      if (p.chat.items.length || p.chat.from < l.items) {
        setItems((old) => [...old.slice(0, p.chat.from), ...p.chat.items]);
        // Ask again from the first step still running, so it updates.
        const run = p.chat.items.findIndex((i) => i.state === "running");
        l.items = p.chat.from + (run < 0 ? p.chat.items.length : run);
      }
      if (p.chat.rev !== l.chatRev) {
        l.chatRev = p.chat.rev;
        if (p.chat.script) load(p.chat.script);
      }
      // An agent draws with the same commands, here, and hears what happened.
      if (p.chat.draw && p.chat.draw.id !== l.drawn) {
        l.drawn = p.chat.draw.id;
        setMode("draft");
        const r = engine.batch(p.chat.draw.script);
        engine.shell.zoom?.("extents");
        await new Promise((done) => setTimeout(done, 250));
        await call("drawn", { id: l.drawn, ok: r.ok, text: r.ok ? `${r.said}\n${engine.describe()}` : r.said, picture: picture() });
      }
      if (p.flow.field !== l.field) {
        l.field = p.flow.field;
        const f = await bin("field");
        view.current?.setField(f, p.flow.direction);
        view.current?.setStreams(await bin("streamlines"));
        setFlowRev(l.rev);
      }
      if (p.flow.running && !l.flowing && !l.field) view.current?.setField(null);
      l.flowing = p.flow.running;
      if (l.slicing && !p.slice.running) {
        l.slicing = false;
        if (p.slice.error) say(p.slice.error, true);
        else if (p.slice.summary) {
          const n = view.current?.setPaths(await bin("toolpaths")) ?? 0;
          setLayers(n);
          setLayerState(n);
        }
      }
    } catch { /* the next look tries again */ } finally { l.polling = false; }
  }, [load, say, engine]);
  const active = !!(poll?.chat.running || poll?.flow.running || poll?.slice.running || poll?.printer.busy);
  useEffect(() => {
    const t = setInterval(look, active ? 220 : 1500);
    return () => clearInterval(t);
  }, [look, active]);

  // ---- Doing things ----

  const attempt = async (f: () => Promise<unknown>) => { try { await f(); } catch (e) { say(text(e), true); } };
  const save = (kind: "script" | "stl" | "3mf" | "png" | "gcode", as = false) => attempt(async () => {
    const ext = { script: "rhai", stl: "stl", "3mf": "3mf", png: "png", gcode: "gcode" }[kind];
    const name = path?.split("/").pop()?.replace(/\.\w+$/, "") ?? "model";
    const to = kind === "script" && path && !as ? path : await pickSave(`${name}.${ext}`);
    if (!to) return;
    await call("save", { path: to, kind, script });
    if (kind === "script") setPath(to);
    say(`Saved ${to.split("/").pop()}`, false, to);
  });
  const open = () => attempt(async () => {
    const p = await pickOpen();
    if (!p) return;
    load(await call<string>("open", { path: p }));
    setPath(p);
  });
  const saveDrawing = (as = false) => attempt(async () => {
    const to = plan && !as ? plan : await pickSave(`${plan?.split("/").pop()?.replace(/\.\w+$/, "") ?? "drawing"}.dxf`);
    if (!to) return;
    await call("save", { path: to, kind: "text", text: writeDxf(engine.doc) });
    setPlan(to);
    say(`Saved ${to.split("/").pop()}`, false, to);
  });
  const openDrawing = () => attempt(async () => {
    const p = await pickOpen("dxf");
    if (!p) return;
    const { doc, skipped } = readDxf(await call<string>("open", { path: p }));
    engine.load(doc);
    engine.shell.zoom?.("extents");
    setPlan(p);
    if (skipped.length) say(`Opened. Left out what Tessel cannot draw: ${skipped.join(", ")}.`, true);
  });
  const newDrawing = () => { engine.load(blank()); setPlan(null); engine.shell.zoom?.("extents"); say("New drawing. Undo brings the last one back."); };
  const slice = () => attempt(async () => {
    live.current.slicing = true;
    await call("slice", { settings: prefs.slice, machine: prefs.machine, material: prefs.material });
    await look();
  });
  const flow = () => attempt(async () => { await call("flow", { settings: prefs.flow }); await look(); });
  const ask = (t: string) => attempt(async () => {
    const drawing = mode === "draft" ? engine.describe() : null;
    const account = accounts?.find((a) => a.id === prefs.account);
    await call("ask", { text: t, script, drawing, account, model: prefs.model, review: prefs.review, machine: prefs.machine, material: prefs.material });
    await look();
  });
  const locked = !!poll?.chat.running;

  // Development only: #print&slice or #flow&run opens a workspace at work.
  const jumped = useRef(false);
  useEffect(() => {
    if (!import.meta.env.DEV || !rev || jumped.current) return;
    jumped.current = true;
    const h = location.hash;
    if (h.includes("draft")) setMode("draft");
    if (h.includes("print")) setMode("print");
    if (h.includes("flow")) setMode("flow");
    if (h.includes("slice")) void slice();
    if (h.includes("run")) void flow();
  });

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      const typing = /TEXTAREA|INPUT/.test((e.target as HTMLElement).tagName) && (e.target as HTMLInputElement).type !== "range";
      const k = e.key.toLowerCase();
      const spaces = ["draft", "design", "print", "flow"] as const;
      if (spaces[+k - 1]) { e.preventDefault(); setMode(spaces[+k - 1]); }
      else if (mode === "draft") return; // the drawing has its own keys
      else if (k === "s") { e.preventDefault(); void save("script", e.shiftKey); }
      else if (k === "o") { e.preventDefault(); void open(); }
      else if (k === "z" && !typing && !locked) { e.preventDefault(); travel(e.shiftKey ? 1 : -1); }
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  });

  const drag = useRef(0);
  const examples = useMemo(() => boot?.examples.map((x) => ({ label: x.name, onSelect: () => { setPath(null); load(x.script); } })) ?? [], [boot, load]);
  const flat = mode === "draft";
  const mainAccount = accounts?.find((a) => a.id === "claude:");

  return (
    <div className="app" data-mac={inApp || undefined}>
      <div className="stage" ref={host} style={flat ? { visibility: "hidden" } : undefined} />
      {flat && (
        <DraftView engine={engine} dark={dark} inset={{ left: 372, right: 332 }} say={say} onSave={() => void saveDrawing()} onOpen={() => void openDrawing()} onNew={newDrawing}
          onPdf={(pdf) => void attempt(async () => { const to = await pickSave(`${plan?.split("/").pop()?.replace(/\.\w+$/, "") ?? "drawing"}.pdf`); if (!to) return; await call("save", { path: to, kind: "bytes", text: pdf }); say(`Saved ${to.split("/").pop()}`, false, to); })}
          onSolid={(kind, ents, value, axis) => { const src = toSolid(kind, ents, value, axis); setPath(null); load(src); setMode("design"); return "Made a solid. It is in Design."; }}
          onViews={() => void attempt(async () => {
            if (!model) throw new Error("There is no model yet. Make one in Design.");
            const data = await bin("mesh"), n = new Uint32Array(data), f = new Float32Array(data), edges: number[] = [];
            for (let p = 0, at = 1; p < n[0]; p++) { const c = n[at], e = n[at + 1]; at += 2 + c * 6; for (let i = 0; i < e * 6; i++) edges.push(f[at + i]); at += e * 6; }
            engine.change(() => views(new Float32Array(edges), model.min, model.max).forEach((v) => engine.add(v)));
            engine.shell.zoom?.("extents");
            say("Added front, top and right views. Edges behind the part show too.");
          })} />
      )}
      <div className="drag" data-tauri-drag-region />
      <nav className="top" data-tauri-drag-region="deep">
        <DropdownMenu aria-label="File" width={230}
          trigger={({ toggle, triggerProps }) => <Button variant="secondary" size="sm" icon={Icons.file} {...triggerProps} onClick={toggle}>{(flat ? plan : path)?.split("/").pop()?.replace(/\.(rhai|dxf)$/, "") ?? "Untitled"}</Button>}
          items={flat ? [
            { label: "New drawing", icon: Icons.file, disabled: locked, onSelect: newDrawing },
            { label: "Open DXF", icon: Icons.open, shortcut: "⌘O", disabled: locked, onSelect: openDrawing },
            { label: "Save", icon: Icons.save, shortcut: "⌘S", divider: true, onSelect: () => saveDrawing() },
            { label: "Save as", onSelect: () => saveDrawing(true) },
            { label: "Print to PDF", icon: Icons.printer, shortcut: "⌘P", divider: true, onSelect: () => engine.start("PLOT") },
          ] : [
            { label: "New part", icon: Icons.cube, disabled: locked, onSelect: () => { setPath(null); load(NEW); } },
            { label: "Open", icon: Icons.open, shortcut: "⌘O", disabled: locked, onSelect: open },
            { label: "Examples", icon: Icons.layers, submenu: examples, disabled: locked },
            { label: "Save", icon: Icons.save, shortcut: "⌘S", divider: true, onSelect: () => save("script") },
            { label: "Save as", shortcut: "⇧⌘S", onSelect: () => save("script", true) },
            { label: "Export 3MF", description: "For slicers, keeps parts and colours", divider: true, disabled: !model, onSelect: () => save("3mf") },
            { label: "Export STL", disabled: !model, onSelect: () => save("stl") },
            { label: "Export picture", disabled: !model, onSelect: () => save("png") },
          ]} />
        <SegmentedControl aria-label="Workspace" value={mode} onChange={setMode}
          options={[{ value: "draft", label: "Draft", icon: Icons.pen }, { value: "design", label: "Design", icon: Icons.cube }, { value: "print", label: "Print", icon: Icons.layers }, { value: "flow", label: "Airflow", icon: Icons.wind }]} />
        <div className="top-end">
          <Tooltip content="Undo" shortcut="⌘Z"><IconButton icon={Icons.undo} label="Undo" size="sm" disabled={locked || (flat ? !engine.canUndo : past.at < 1)} onClick={() => (flat ? engine.undo() : travel(-1))} /></Tooltip>
          <Tooltip content="Redo" shortcut="⇧⌘Z"><IconButton icon={Icons.redo} label="Redo" size="sm" disabled={locked || (flat ? !engine.canRedo : past.at >= past.list.length - 1)} onClick={() => (flat ? engine.redo() : travel(1))} /></Tooltip>
          <Tooltip content={dark ? "Light" : "Dark"}><IconButton icon={dark ? Icons.sun : Icons.moon} label="Switch between light and dark" size="sm" onClick={() => { localStorage.setItem("theme", dark ? "light" : "dark"); setDark(!dark); }} /></Tooltip>
        </div>
      </nav>

      <Chat items={items} chat={poll?.chat ?? null} accounts={accounts} prefs={prefs} setPrefs={setPrefs} flat={flat} draft={draft} setDraft={setDraft}
        onAsk={ask} onStop={() => void call("ask_stop")} onAccounts={() => setShowAccounts(true)}
        onClear={() => void call("chat_clear").then(() => { live.current.items = 0; setItems([]); })} />

      {mode === "design" && (
        <DesignPanel model={model} script={script} error={error} locked={locked} language={boot?.language ?? ""} onScript={edit} onCommit={commit}
          onLive={(p, v) => { cancelAnimationFrame(drag.current); drag.current = requestAnimationFrame(() => build(script, { set: { [p.name]: v } })); }} />
      )}
      {mode === "print" && boot && (
        <PrintPanel check={check} prefs={prefs} setPrefs={setPrefs} machines={boot.machines} materials={boot.materials} poll={poll} printer={poll?.printer ?? boot.printer}
          slicer={boot.slicer} layers={layers} layer={layer} setLayer={(n) => { setLayerState(n); view.current?.setLayer(n); }} onSlice={slice} onExport={save} say={say}
          onOpenInSlicer={() => attempt(() => call("handoff"))} />
      )}
      {mode === "flow" && (
        <FlowPanel prefs={prefs} setPrefs={setPrefs} flow={poll?.flow ?? null} stale={flowRev >= 0 && flowRev !== rev} busy={locked || !model} flags={flags} plane={plane}
          setFlags={(f) => { setFlagsState(f); view.current?.setFlags(f); }} setPlane={(k) => { setPlaneState(k); view.current?.setPlane(k); }}
          onRun={flow} onStop={() => void call("flow_stop")}
          onImprove={() => {
            const f = prefs.flow;
            setDraft(`Lower the drag of this shape with ${f.fluid} going ${f.direction} at ${f.speed} m/s${f.ground ? " over moving ground" : ""}. It is ${poll?.flow.report?.cd.toFixed(2)} Cd now. Keep its size and purpose, and measure the result.`);
          }} />
      )}

      {!flat && <div className="tools">
        {cutting && <div className="cutter"><Slider label="Cut into the model" unit="%" value={Math.round((1 - cut) * 100)} min={0} max={95} step={1} onLive={(v) => { setCut(1 - v / 100); view.current?.setSection(1 - v / 100); }} onCommit={(v) => { setCut(1 - v / 100); view.current?.setSection(1 - v / 100); }} /></div>}
        <div className="tools-row" role="toolbar" aria-label="View">
          {([["iso", "Whole model", Icons.home], ["front", "Front", Icons.front], ["right", "Right", Icons.right], ["top", "Top", Icons.top]] as const).map(([v, l, i]) => (
            <Tooltip key={v} content={l}><IconButton icon={i} label={l} size="sm" onClick={() => view.current?.view(v)} /></Tooltip>
          ))}
          <Tooltip content="Look inside"><IconButton icon={Icons.cut} label="Look inside" size="sm" pressed={cutting} onClick={() => { const on = !cutting; setCutting(on); const k = on ? 0.5 : 1; setCut(k); view.current?.setSection(k); }} /></Tooltip>
        </div>
      </div>}
      {mode === "flow" && !!poll?.flow.field && (
        <div className="scale">
          <div><i className="ramp" /><span>0</span><b>Air speed</b><span>1.4 × wind</span></div>
          {flags.pressure && <div><i className="ramp ramp-p" /><span>Suction</span><b>Surface</b><span>Pressure</span></div>}
        </div>
      )}

      {error && !locked && !flat && <div className="toast toast-bad" role="alert"><span>{Icons.warn}</span><p><strong>The script does not build yet.</strong> {error}</p></div>}
      {toast && !(error && !locked && !flat) && (
        <div className={`toast ${toast.bad ? "toast-bad" : ""}`} role="status" key={toast.id}>
          <span>{toast.bad ? Icons.warn : Icons.check}</span><p>{toast.text}</p>
          {toast.path && <button className="link" onClick={() => void reveal(toast.path!)}>Show</button>}
        </div>
      )}

      <Dialog open={showAccounts} onOpenChange={setShowAccounts} title="Work with your own agent" size="md"
        description="Tessel uses the Claude Code or Codex sign-in on this Mac, so agents run on the plan you already pay for. Tessel never sees your password."
        footer={<Button onClick={() => setShowAccounts(false)}>Done</Button>}>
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
