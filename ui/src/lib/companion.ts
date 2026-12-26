/** The agent's version beside the person's: which suggestion is open, what of it is chosen, and how it looks on the model. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { bin, call, keep as store, recall, type Poll } from "./api";
import type { Compared } from "./differ";
import { arrives, belongs, chosen, follow, kept, NOTHING, read, same, taking, type Offer, type Picked, type Reading } from "./suggest";
import { meet } from "./living";
import type { Viewport } from "./viewport";

/** Yours alone, yours with the changes drawn on it, or as it would be. */
export type Sight = "yours" | "both" | "theirs";
export type Hint = { key: string; kind: string; title: string; why: string; place: { part: number | null; name: string; at: [number, number, number]; lo: [number, number, number]; hi: [number, number, number] } | null };

type Host = {
  poll: Poll | null; script: string; doc: string; rev: number; material: string; machine: string;
  /** The model itself is on screen, so that changes can be drawn on it. */
  design: boolean;
  /** Rolled back, the script does not build, or the parts are pulled apart. */
  cut: number | null; error: string | null; apart: boolean;
  /** Nobody is typing, dragging or holding a tool just now. */
  idle: () => boolean;
  view: Viewport | null; name: string;
  put: (src: string, label: string, fresh: boolean, done?: (ok: boolean) => void) => void;
  trial: (src: string, done: (error: string | null) => void) => void; restore: () => void;
  say: (t: string, bad?: boolean) => void;
};
type Open = Offer & { chat: string };

export function useCompanion(h: Host) {
  const c = h.poll?.chat ?? null, host = useRef(h);
  host.current = h;
  const [offer, setOffer] = useState<Open | null>(null), [picked, setPicked] = useState<Picked>(NOTHING), [sight, setSight] = useState<Sight>("both");
  const [diff, setDiff] = useState<{ src: string; rev: number; data: ArrayBuffer; c: Compared } | null>(null), [problem, setProblem] = useState<string | null>(null);
  /** Watching the agent's model grow, in place of one's own. */
  const [watch, setWatch] = useState<boolean | null>(null), watching = !!c?.running && (watch ?? c.level === "do");

  // The suggestion of the chat on show, whenever it or what became of it changes.
  const id = c?.id ?? "", stamp = c?.offer ? `${id}:${c.offer.rev}:${c.offer.state}:${c.offer.whole}` : "";
  useEffect(() => {
    if (!stamp) return setOffer(null);
    let on = true;
    void call<Offer | null>("offer", { id }).then((o) => {
      if (!on) return;
      setOffer((was) => {
        if (o && was?.rev !== o.rev) { setPicked({ ...NOTHING, skip: o.skip }); setSight("both"); setProblem(null); }
        return o && { ...o, chat: id };
      });
    }, () => {});
    return () => { on = false; };
  }, [stamp]); // eslint-disable-line

  const settle = useCallback((o: Open, done: { state: Offer["state"]; skip?: string[]; script?: string; note?: string }) => {
    setOffer((now) => (now?.rev === o.rev ? { ...now, state: done.state, skip: done.skip ?? now.skip } : now));
    void call("offer_set", { id: o.chat, rev: o.rev, ...done }).catch((e) => host.current.say((e as Error).message, true));
  }, []);

  // ---- Do it: each version goes in as it comes ----

  /** This turn: the version that went in last, and whether something of the person's stood in the way. */
  const turn = useRef<{ last: string | null; clashed: boolean; next: Open | null; done: number}>({ last: null, clashed: false, next: null, done: 0 });
  /** The model as it was when the agent was asked, with what the agent has put in since: anything else in it is the person's own. */
  const [began, setBegan] = useState<{ doc: string; script: string } | null>(null);
  const running = !!c?.running, came = c?.rev ?? 0, seen = useRef(0);
  const begin = () => { turn.current = { last: null, clashed: false, next: null, done: 0 }; setWatch(null); setBegan({ doc: host.current.doc, script: host.current.script }); };
  useEffect(() => {
    if (!came || !c || c.level !== "do" || came === seen.current) return;
    seen.current = came;
    // It may be working in a chat that is not on show.
    void call<Offer | null>("offer", { id: c.scriptOf }).then((o) => { if (o?.state === "open" && o.level === "do" && o.doc && o.doc === host.current.doc) turn.current.next = { ...o, chat: c.scriptOf }; }, () => {});
  }, [came]); // eslint-disable-line
  const [holding, setHolding] = useState(false);
  useEffect(() => {
    const t = turn.current, o = t.next;
    if (!o) {
      // All of it is in: there is nothing left to ask.
      if (!running && t.done && host.current.idle() && offer?.rev === t.done && offer.state === "open" && !t.clashed) { settle(offer, { state: "kept" }); t.done = 0; }
      return setHolding(false);
    }
    const now = host.current;
    // Into the very document it was made for, not one that merely starts out the same.
    if (o.doc !== now.doc || (!running && (now.cut !== null || now.error))) { t.next = null; return setHolding(false); }
    if (now.cut !== null || now.error || !now.idle()) return setHolding(true);
    const r = follow(o, t.last, now.script);
    t.clashed ||= r.left.length > 0;
    const before = t.last;
    t.last = o.script; t.next = null; t.done = o.rev;
    setHolding(false);
    if (same(r.src, now.script)) return;
    // It takes the place of the person's model under their eyes, so it says what is new in it.
    now.view?.announce();
    now.put(r.src, `${now.name}: ${o.asked || "a new version"}`, read(o.base, now.script, o.script).fresh, (ok) => {
      // It did not build on what the person has: it is offered instead, and the next version brings all of it again.
      if (!ok) { t.clashed = true; t.last = before; } else setBegan((b) => b && { ...b, script: b.script === now.script ? r.src : o.script });
    });
  }); // Looked at with every poll, so that it goes in as soon as the person's hands are free.

  // ---- Suggest: what is open, held against the script as it is now ----

  // While its agent is still at it, a suggestion may change again.
  const working = running && c?.work?.id === id, here = !!offer && belongs(offer, h.doc, h.script);
  const reading = useMemo<Reading | null>(() => (offer && here && !working ? read(offer.base, h.script, offer.script) : null), [offer, here, working, h.script]);
  const left = reading?.changes.filter((x) => x.state !== "there") ?? [];
  const active = !!offer && offer.state === "open" && left.length > 0 && !holding && !turn.current.next;
  const src = useMemo(() => (active && offer && reading ? chosen(offer, h.script, reading, picked) : h.script), [active, offer, reading, picked, h.script]);
  const { taken, bad, keeping } = taking(reading, picked);
  // For a value that cannot be used there is no shape to draw and no figure to give.
  const some = active && !bad && src !== h.script, ready = some && !!diff && diff.src === src && diff.rev === h.rev;

  useEffect(() => {
    if (!some || h.cut !== null) { setDiff(null); setProblem(null); return; }
    let on = true;
    const t = setTimeout(async () => {
      try {
        const c = await call<Compared>("compare", { script: src, material: h.material }), data = await bin("compare");
        if (on) { setDiff({ src, rev: h.rev, data, c }); setProblem(null); }
      } catch (e) { if (on && (e as Error).message !== "superseded") { setDiff(null); setProblem((e as Error).message); } }
    }, 180);
    return () => { on = false; clearTimeout(t); };
  }, [some, src, h.rev, h.cut, h.material]);
  // Something altogether new is looked at by itself: drawn over the old one, neither can be made out.
  const fresh = !!reading?.fresh, fits = !!offer && same(offer.base, h.script), key = offer ? `${offer.doc}|${offer.rev}` : null;
  // It comes on show once, when the person's hands are free, and then stays: a click must land on the model it was aimed at.
  const come = useRef<string | null>(null);
  come.current = arrives(come.current, key, fresh && fits, h.idle);
  const shown: Sight = fresh && sight === "both" ? (fits && come.current !== null ? "theirs" : "yours") : sight;
  const drawn = shown === "both" && ready && h.design && !h.apart && h.cut === null;
  useEffect(() => { h.view?.showDiff(drawn ? diff!.data : null, drawn ? diff!.c : null); }, [drawn, diff, h.view]);
  const peeking = some && shown === "theirs" && h.design && h.cut === null && !problem;
  useEffect(() => {
    if (!peeking) return;
    host.current.trial(src, (e) => { if (e) setProblem(e); else if (host.current.view) host.current.view.looking = true; });
    return () => host.current.restore();
  }, [peeking, src, h.rev]);

  const keep = () => {
    if (!offer || !reading || !ready || bad) return;
    const note = kept(reading, picked);
    h.view?.showDiff(null, null);
    h.view?.announce();
    h.put(src, `${h.name}: ${offer.asked || "a suggestion"}`, fresh);
    settle(offer, { state: "kept", skip: picked.skip, script: src, note });
  };
  const drop = () => { if (offer) settle(offer, { state: "dropped", note: "Dropped the suggestion." }); };
  const again = () => { if (offer) { setPicked(NOTHING); setSight("both"); settle(offer, { state: "open", skip: [] }); } };
  /** Opened as a model of its own: it is decided on. */
  const opened = () => { if (offer) settle(offer, { state: "kept", script: offer.script, note: "Opened the suggestion as its own model." }); };
  const pick = (p: Partial<Picked>) => setPicked((o) => ({ ...o, ...p }));

  const level = c?.level ?? "", meeting = useMemo(() => (running ? meet(began, { doc: h.doc, script: h.script }, level, h.name, offer) : null), [running, began, h.doc, h.script, level, h.name, offer]);

  // ---- Hints: what the checks see by themselves ----

  const [hints, setHints] = useState<Hint[]>([]), [off, setOff] = useState<string[]>(() => recall("hints-off", []));
  useEffect(() => {
    setHints([]);
    if (!h.rev || h.cut !== null || h.error) return;
    let on = true;
    // Only once the person rests: a slider in motion asks for nothing.
    const t = setTimeout(() => void call<{ hints: Hint[] }>("hints", { machine: h.machine, material: h.material }).then((r) => { if (on) setHints(r.hints); }, () => {}), 1200);
    return () => { on = false; clearTimeout(t); };
  }, [h.rev, h.cut, h.error, h.machine, h.material, h.poll?.goals.rev]);
  const quiet = (l: string[]) => { const n = l.slice(-300); setOff(n); store("hints-off", n); };
  const open = hints.filter((x) => !off.includes(`${h.doc}|${x.key}`) && !off.includes(`kind:${x.kind}`));

  return {
    offer, reading, picked, pick, active, here, ready: ready && !bad, problem, bad, taken, keeping, holding, working, fresh, some,
    diff: ready ? diff!.c : null, sight: shown, setSight, peeking,
    /** Kept or dropped before, and not all of it is in the model. What went in by itself went in whole: what differs since is the person's own doing. */
    aside: !!offer && offer.state !== "open" && here && left.length > 0 && !(offer.level === "do" && offer.state === "kept" && !offer.skip.length),
    keep, drop, again, opened, begin,
    watching, setWatch,
    /** Both are at work on the model: how the two will come together. */
    meeting,
    hints: open.slice(0, 3), hidden: off.length,
    mute: (x: Hint, kind: boolean) => quiet([...off, kind ? `kind:${x.kind}` : `${h.doc}|${x.key}`]), unmute: () => quiet([]),
  };
}
export type Companion = ReturnType<typeof useCompanion>;
