import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { call, pickSave, recall } from "./api";
import * as V from "./versions";
import type { Viewport } from "./viewport";

/** What the core tells of the work that is open. */
export type Told = {
  id: string; name: string; path: string | null; script: string; cut: number | null; at: string;
  drawing: unknown; /** The circuit as text, as it was kept, and its versions. */ board?: { text: string; at: string; versions: V.Version[] }; settings: Record<string, unknown> | null; versions: V.Version[]; changed: number; dirty: boolean;
  recovered?: boolean; trouble?: string; notes?: string[]; unsaved?: number; busy?: boolean; same?: boolean; again?: boolean;
};
/** Something only the person can decide, or a list they asked for. */
export type Ask =
  | { kind: "conflict"; path: string } | { kind: "busy"; path: string; name: string } | { kind: "same"; path: string }
  | { kind: "revert" } | { kind: "unsaved" } | { kind: "compare"; a: string; b: string } | { kind: "report" };
type Hands = {
  /** Puts work on the screen: its script, drawing and settings. `label` names the version, if it needs one. */
  adopt: (w: Told, label: string) => void;
  settings: () => Record<string, unknown>; doc: () => unknown; /** Keeps the circuit, before anything is saved or opened. */ board: () => Promise<void>; locked: boolean; material: string; remember: (path: string) => void; forget: (path: string) => void;
};
const text = (e: unknown) => (e instanceof Error ? e.message : String(e));
const file = (p: string) => p.split(/[/\\]/).pop() ?? p;
const GENTLE = 400;

/** The project that is open: kept as it changes, saved, opened, and every version of it. */
export function useWork({ script, cut, say, view }: { script: string; cut: number | null; say: (t: string, bad?: boolean, at?: string) => void; view: RefObject<Viewport | null> }) {
  const [work, setWork] = useState<{ id: string; name: string; path: string | null }>({ id: "", name: "", path: null });
  const [dirty, setDirty] = useState(false);
  const [tree, setTree] = useState<V.Tree>(V.EMPTY);
  /** Why changes are not being kept, when they are not. */
  const [stuck, setStuck] = useState<string | null>(null);
  const [outside, setOutside] = useState<"changed" | "gone" | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const hands = useRef<Hands>({ adopt: () => {}, settings: () => ({}), doc: () => null, board: async () => {}, locked: false, material: "", remember: () => {}, forget: () => {} });
  // Always the latest, for what runs later than the render it was made in.
  const live = useRef({ id: "", path: null as string | null, name: "", script: "", cut: null as number | null, tree: V.EMPTY, dirty: false, sent: "", at: 0, timer: 0, tests: "", testing: 0, putting: Promise.resolve(), waved: false });
  const l = live.current;
  l.script = script;
  l.cut = cut;

  const shape = (t: V.Tree) => { l.tree = t; setTree(t); };
  const isDirty = (d: boolean) => { l.dirty = d; setDirty(d); };
  const what = () => ({ id: l.id, script: l.script, cut: l.cut, at: l.tree.at, settings: hands.current.settings() });

  /** Keeps things as they are now. One at a time, so that an older state never lands on a newer one. */
  const put = useCallback(() => {
    clearTimeout(l.timer);
    l.timer = 0;
    const run = async () => {
      if (!l.id) return;
      const a = what(), mark = JSON.stringify(a);
      if (mark === l.sent) return;
      l.at = Date.now();
      try {
        const r = await call<{ dirty: boolean } | null>("work_keep", a);
        if (a.id !== l.id) return;
        l.sent = mark;
        if (r) isDirty(r.dirty);
        setStuck(null);
      } catch (e) {
        setStuck(text(e));
        // There may be room again soon.
        clearTimeout(l.timer);
        l.timer = window.setTimeout(put, 5000);
      }
    };
    return (l.putting = l.putting.then(run, run));
  }, []); // eslint-disable-line
  /** Something could not be written. It is all written again soon, whatever it was. */
  const failed = (e: unknown) => { setStuck(text(e)); l.sent = ""; clearTimeout(l.timer); l.timer = window.setTimeout(put, 5000); };
  /** At once when nothing was kept lately, and within half a second while things keep changing. */
  const touch = useCallback(() => {
    if (!l.id || l.timer) return;
    const wait = l.at + GENTLE - Date.now();
    if (wait <= 0) void put(); else l.timer = window.setTimeout(put, wait);
  }, [put]); // eslint-disable-line
  useEffect(touch, [script, cut, tree.at, touch]);
  useEffect(() => {
    // Settings live in many places, so they are looked at instead of told.
    const t = setInterval(touch, 2000), away = () => { void hands.current.board(); void put(); };
    addEventListener("pagehide", away); addEventListener("blur", away);
    return () => { clearInterval(t); removeEventListener("pagehide", away); removeEventListener("blur", away); };
  }, [touch, put]);

  /** Everything into the core before something else is opened. */
  const flush = async () => {
    if (!l.id) return;
    const doc = hands.current.doc();
    if (doc) await call("keep_drawing", { doc }).catch(() => {});
    await hands.current.board();
    await put();
    await call("work_tests", { material: hands.current.material }).catch(() => {});
  };
  const take = (w: Told, label: string) => {
    clearTimeout(l.timer);
    Object.assign(l, { id: w.id, path: w.path, name: w.name, script: w.script, cut: w.cut, timer: 0, tests: "" });
    setWork({ id: w.id, name: w.name, path: w.path });
    shape({ list: w.versions, at: w.versions.some((v) => v.id === w.at) ? w.at : w.versions.at(-1)?.id ?? "", next: {} });
    isDirty(w.dirty);
    setOutside(null);
    setAsk(null);
    if (w.path) hands.current.remember(w.path);
    hands.current.adopt(w, label);
    if (w.notes?.length) say(w.notes.join(" "), true);
    else if (w.unsaved) say(`Opened with the changes you had not saved, from ${V.when(w.unsaved)}. "Go back to the saved file" in the File menu leaves them out.`);
  };

  const begin = async () => {
    const w = await call<Told>("work_start");
    take(w, w.versions.length ? "Where you left off" : w.name);
    if (w.trouble) say(w.trouble, true);
    else if (w.recovered) say("Tessel did not close properly last time. Your work is as you left it.");
  };
  const create = async (name: string, src: string, label = name) => {
    const old = l.id && l.dirty ? l.name : "";
    await flush();
    take(await call<Told>("work_new", { name, script: src }), label);
    if (old) say(`"${old}" is kept in File, Unsaved work.`);
  };
  const open = async (path: string, how: "" | "saved" | "copy" = "") => {
    const old = l.id && l.dirty && l.path !== path ? l.name : "";
    await flush();
    let w: Told;
    try { w = await call<Told>("work_open", { path, how }); } catch (e) { hands.current.forget(path); throw e; }
    if (w.busy) return setAsk({ kind: "busy", path, name: w.name });
    if (w.same) return setAsk({ kind: "same", path });
    take(w, `Opened ${w.name}`);
    if (old && !w.notes?.length && !w.unsaved) say(`Opened ${w.name}. The changes to "${old}" are kept in File, Unsaved work.`);
  };
  const resume = async (id: string) => { await flush(); take(await call<Told>("work_resume", { id }), "Where you left off"); };

  /** Saves where it was saved before, or asks. False when the person gave up on it. */
  const save = async (o: { as?: boolean; share?: boolean; to?: string; over?: boolean } = {}): Promise<boolean> => {
    const to = o.to ?? (l.path && !o.as && !o.share ? l.path : await pickSave(`${l.path ? file(l.path).replace(/\.\w+$/, "") : l.name || "model"}.tessel`));
    if (!to) return false;
    const doc = hands.current.doc();
    if (doc) await call("keep_drawing", { doc }).catch(() => {});
    await hands.current.board();
    const r = await call<{ conflict?: boolean; path: string; notes: string[] }>("work_save", { ...what(), path: to, share: o.share, over: o.over, material: hands.current.material });
    if (r.conflict) { setAsk({ kind: "conflict", path: to }); return false; }
    if (!o.share) {
      Object.assign(l, { path: r.path, name: file(r.path).replace(/\.\w+$/, "") });
      setWork({ id: l.id, name: l.name, path: r.path });
      setOutside(null);
      setAsk(null);
      hands.current.remember(r.path);
      await look();
    }
    const plain = /\.rhai$/i.test(r.path) && l.tree.list.some((v) => v.name || v.note) ? " This kind of file holds the script only. \"Save as\" makes a project, which keeps versions, tests and drawings too." : "";
    const done = o.share ? `Saved ${file(r.path)}, without your chats and versions.` : `Saved ${file(r.path)}.${plain}`;
    say([done, ...r.notes].join(" "), r.notes.length > 0, r.path);
    return true;
  };

  /** Whether the file is still what was read from it. */
  const look = useCallback(async () => {
    if (!l.id || !l.path || document.hidden) return;
    // The core decides by what it was last told.
    await hands.current.board();
    await put();
    const before = l.script;
    const r = await call<{ id: string; dirty: boolean; outside: "changed" | "gone" | null }>("work_watch").catch(() => null);
    if (!r || r.id !== l.id) return;
    isDirty(r.dirty);
    if (r.outside === "changed" && !r.dirty && !hands.current.locked) {
      const w = await call<Told>("work_open", { path: l.path, how: "saved" }).catch(() => null);
      if (w && w.id === l.id) {
        // Typed while the file was read: it goes with the versions, as the file takes its place.
        const typed = l.script !== before && l.script.trim() ? V.add(l.tree, l.script, "Unfinished script", null).made : null;
        if (typed) {
          void call("work_version", { id: l.id, version: typed }).catch(failed);
          w.at ||= w.versions.at(-1)?.id ?? "";
          w.versions.push(typed);
          (w.notes ??= []).push(`${file(l.path)} was changed outside Tessel, and is loaded again. What you typed just then is kept in Versions.`);
        }
        take(w, "Changed outside Tessel");
        if (!w.notes?.length) say(`${file(l.path)} was changed outside Tessel, and is loaded again.`);
      }
      return;
    }
    if (r.outside !== "gone") l.waved = false;
    setOutside(r.outside === "gone" && l.waved ? null : r.outside);
  }, []); // eslint-disable-line
  useEffect(() => {
    const t = setInterval(look, 3000), back = () => void look();
    addEventListener("focus", back);
    return () => { clearInterval(t); removeEventListener("focus", back); };
  }, [look]);
  /** The person goes on with what is here. */
  const goOn = async () => { if (outside === "gone") l.waved = true; else await call("work_watch", { seen: true }).catch(() => {}); setOutside(null); await look(); };

  // ---- Versions ----

  const shot = (id: string) => {
    const v = view.current, me = l.id;
    if (!v) return;
    const data = v.snap(), body = data.slice(data.indexOf(",") + 1);
    void call("work_show", { id: me, version: id, data: body }).then(() => { if (me === l.id) shape(V.change(l.tree, id, { picture: true })); }, () => {});
  };
  /** Keeps what was just built. Gives the id of the version that wants a picture. */
  const add = useCallback((src: string, label: string, at: number | null) => {
    if (!l.id) return null;
    const r = V.add(l.tree, src, label, at);
    // One that came without a picture gets it now.
    if (!r.made) return V.now(l.tree)?.picture === false ? l.tree.at : null;
    shape(r.tree);
    void call("work_version", { id: l.id, version: r.made }).catch(failed);
    return r.made.id;
  }, []); // eslint-disable-line
  /** A script that was not built yet, or does not build, becomes a version before another takes its place. */
  const hold = () => { const v = V.now(l.tree); if (v && l.script.trim() && v.script !== l.script && !l.tree.list.some((x) => x.script === l.script)) add(l.script, "Unfinished script", null); };
  const go = (id: string) => { const v = V.find(l.tree, id); if (!v || id === l.tree.at) return null; shape(V.goTo(l.tree, id)); return v; };
  const rename = async (id: string, name: string, note: string) => { await call("work_name", { id: l.id, version: id, name, note }); shape(V.change(l.tree, id, { name: name.trim(), note: note.trim() })); void look(); };
  const lose = async (id: string) => { await call("work_lose", { id: l.id, version: id }); shape(V.lose(l.tree, id)); };

  /** Finished tests go into the project a moment after they end. */
  const tested = (running: boolean, mark: string) => {
    if (running || mark === l.tests) return;
    l.tests = mark;
    clearTimeout(l.testing);
    l.testing = window.setTimeout(() => void call("work_tests", { material: hands.current.material }).then(look, () => {}), 700);
  };

  return {
    ...work, dirty, tree, stuck, outside, ask, setAsk, hands, begin, create, open, flush, resume, save, goOn, add, shot, hold, has: (id: string) => id !== l.tree.at && !!V.find(l.tree, id), go, rename, lose, tested, touch, failed, kept: isDirty,
    /** Work before it is loaded shows nothing, and is not kept. */
    ready: !!work.id, undo: V.back(tree), redo: V.forward(tree), recent: () => recall<string[]>("recent", []),
  };
}
export type Work = ReturnType<typeof useWork>;
