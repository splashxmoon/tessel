import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { blank, fresh, read } from "@/board/design";
import { changes, merge } from "@/board/merge";
import type { Design, Pick } from "@/board/types";
import { call, type Poll } from "./api";
import type { Level, Offer } from "./suggest";
import type { Told, Work } from "./useWork";
import * as V from "./versions";

const text = (e: unknown) => (e instanceof Error ? e.message : String(e));
const NONE: Pick = { parts: [], nets: [] }, GENTLE = 400;
type Sent = Offer & { of: string };

/**
 * The circuit of the project that is open: kept as it changes, with an undo
 * and versions of its own, and what an agent suggests for it. A text that
 * cannot be read stays as it is until the person starts another circuit.
 */
export function useBoard({ proj, chat, level, say, onChange }: { proj: Work; chat: Poll["chat"] | null; level: Level; say: (t: string, bad?: boolean) => void; /** The circuit is another one, and the core has it. */ onChange: () => void }) {
  const [now, setNow] = useState<{ design: Design; why: string | null }>(() => ({ design: fresh(), why: null }));
  const [tree, setTree] = useState<V.Tree>(V.EMPTY), [pick, setPick] = useState<Pick>(NONE);
  const [offer, setOffer] = useState<Sent | null>(null), [skip, setSkip] = useState<string[]>([]), [seeing, setSeeing] = useState(true);
  const live = useRef({ id: "", text: "", sent: "", at: "", tree: V.EMPTY, design: now.design, why: null as string | null, timer: 0, putting: Promise.resolve(), rev: 0, /** What went in last while the agent works, so the next version is held against that. */ last: null as { base: string; design: Design } | null, run: false });
  const l = live.current, told = useRef(onChange);
  told.current = onChange;

  const shape = (t: V.Tree) => { l.tree = t; setTree(t); };
  const show = (t: string) => {
    const r = read(t);
    Object.assign(l, { text: t, design: r.design ?? fresh(), why: r.why });
    setNow({ design: l.design, why: l.why });
  };
  /** Into the core, one at a time. The project keeps it with everything else. */
  const put = useCallback((): Promise<void> => {
    clearTimeout(l.timer);
    l.timer = 0;
    const run = async () => {
      const id = l.id, body = l.text, at = l.tree.at;
      if (!id || (body === l.sent && at === l.at)) return;
      try {
        const r = await call<{ dirty: boolean }>("work_board", { id, text: body, at });
        if (id !== l.id) return;
        const other = body !== l.sent;
        Object.assign(l, { sent: body, at });
        proj.kept(r.dirty);
        if (other) told.current();
      } catch (e) {
        if (id !== l.id) return;
        proj.failed(e);
        clearTimeout(l.timer);
        l.timer = window.setTimeout(put, 5000);
      }
    };
    return (l.putting = l.putting.then(run, run));
  }, []); // eslint-disable-line
  const soon = () => { if (!l.timer) l.timer = window.setTimeout(put, GENTLE); };
  proj.hands.current.board = put;

  const version = (t: string, label: string) => {
    const r = V.add(l.tree, t, label, null);
    if (!r.made) return;
    shape(r.tree);
    void call("work_version", { id: l.id, version: r.made, board: true }).catch(proj.failed);
  };
  /** One step that undo takes back. */
  const change = useCallback((next: Design, label: string) => {
    if (!l.id) return;
    const t = JSON.stringify(next);
    if (t === l.text) return;
    // What was there first, so that undo leads back to it, readable or not.
    if (!V.now(l.tree) || V.now(l.tree)!.script !== l.text) version(l.text, l.text ? (l.why ? "Could not be read" : "As it was opened") : "No circuit");
    Object.assign(l, { text: t, design: next, why: null });
    setNow({ design: next, why: null });
    version(t, label);
    soon();
  }, []); // eslint-disable-line
  const go = (id: string) => {
    const v = V.find(l.tree, id);
    if (!v || id === l.tree.at) return;
    shape(V.goTo(l.tree, id));
    show(v.script);
    soon();
  };
  const travel = (d: number) => { const v = d < 0 ? V.back(l.tree) : V.forward(l.tree); if (v) go(v.id); };
  const rename = async (id: string, name: string) => { await call("work_name", { id: l.id, version: id, name, note: V.find(l.tree, id)?.note ?? "", board: true }); shape(V.change(l.tree, id, { name: name.trim() })); };

  /** Another project is on the screen, or the same one read again. */
  const adopt = (w: Told) => {
    clearTimeout(l.timer);
    const b = w.board ?? { text: "", at: "", versions: [] };
    Object.assign(l, { id: w.id, sent: b.text, at: b.at, timer: 0, last: null });
    shape({ list: b.versions, at: b.versions.some((v) => v.id === b.at) ? b.at : b.versions.at(-1)?.id ?? "", next: {} });
    show(b.text);
    // An older version is on show than the last one kept: that one is where undo starts.
    setPick(NONE);
  };

  // ---- What an agent suggests ----

  const settle = (o: Sent, state: "kept" | "dropped", note: string) => call("offer_set", { id: o.of, board: true, rev: o.rev, state, note, script: null, skip: null }).catch(() => {});
  const seen = chat?.circuit ?? null, rev = seen?.state === "open" ? seen.rev : 0, running = !!chat?.running;
  if (!running && l.run) l.last = null;
  l.run = running;
  useEffect(() => {
    if (!rev || !chat) { setOffer(null); return; }
    let off = false;
    const of = chat.id;
    void call<Offer | null>("offer", { id: of, board: true }).then((o) => {
      if (off || !o || o.rev !== rev || o.state !== "open") return;
      const sent = { ...o, of };
      if (o.level !== "do" || o.doc !== l.id) { setSkip(o.skip ?? []); setSeeing(true); setOffer(sent); return; }
      const to = read(o.script).design, from = l.last?.base === o.base ? l.last.design : read(o.base).design;
      if (!to || !from) return;
      const r = merge(from, l.design, to);
      l.last = { base: o.base, design: to };
      change(r.design, `The agent: ${o.asked || "changed the circuit"}`.slice(0, 80));
      if (r.kept) say("Where you and the agent changed the same thing, yours stays.");
      void settle(sent, "kept", "");
    }, () => {});
    return () => { off = true; };
  }, [rev, chat?.id, proj.id]); // eslint-disable-line
  const here = !!offer && offer.doc === proj.id;
  const sides = useMemo(() => { if (!offer) return null; const base = read(offer.base).design, to = read(offer.script).design; return base && to ? { base, to, list: changes(base, to) } : null; }, [offer]);
  const made = useMemo(() => (sides && here ? merge(sides.base, now.design, sides.to, skip) : null), [sides, here, now.design, skip]);
  const active = !!offer && !!sides && here && !running && !now.why && sides.list.length > 0;
  const keep = () => {
    if (!offer || !made || !sides) return;
    const left = sides.list.filter((c) => skip.includes(c.id)).map((c) => c.title);
    change(made.design, `Suggested: ${offer.asked || "a circuit"}`.slice(0, 80));
    void settle(offer, "kept", left.length ? `Kept the circuit, but not: ${left.slice(0, 12).join("; ")}.` : "Kept the circuit.");
    setOffer(null);
  };
  const drop = () => { if (offer) void settle(offer, "dropped", "Did not keep the circuit."); setOffer(null); };

  const looking = active && seeing && !!made;
  return {
    /** What is on the screen: the person's, or theirs with the suggestion in it. */
    design: looking ? made.design : now.design, own: now.design, text: l.text, why: now.why, empty: blank(looking ? made.design : now.design),
    tree, undo: V.back(tree), redo: V.forward(tree), travel, go, rename, change, adopt, pick, setPick,
    offer, here, active, looking, seeing, setSeeing, list: sides?.list ?? [], whole: !!offer && (offer.whole || !!seen?.whole), kept: made?.kept ?? 0, skip,
    flip: (id: string) => { const s = skip.includes(id) ? skip.filter((x) => x !== id) : [...skip, id]; setSkip(s); if (offer) void call("offer_set", { id: offer.of, board: true, rev: offer.rev, state: null, note: null, script: null, skip: s }).catch(() => {}); },
    keep, drop, level,
  };
}
export type BoardWork = ReturnType<typeof useBoard>;
