import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { NumberInput } from "@/components/ui/number-input";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Icons } from "@/components/icons";
import { Section } from "@/components/Section";
import { Notice } from "@/components/SimParts";
import { cssRamp, SPEED } from "@/lib/flowmath";
import { ask, type Finding, type PageProps } from "../types";
import { BoardView, range, type Seen, type Warm } from "./boardview";
import { degrees, heatOf, watts, withHeat } from "./says";
import "./physical.css";

type Fit = { placed: boolean; findings: Finding[]; rooms: { part: number; name: string; room: number | null; under: string }[]; notes: string[] };
type Got<T> = { v: T | null; wrong: string; busy: boolean };
const NONE = { v: null, wrong: "", busy: false };

/** Asks again when `key` changes, a moment after the last change. Old answers stay until the new one is there. */
function useAsk<T>(on: boolean, key: unknown[], get: () => Promise<T>): Got<T> {
  const [got, setGot] = useState<Got<T>>(NONE);
  useEffect(() => {
    if (!on) return;
    let live = true, t = 0;
    setGot((g) => ({ ...g, busy: true }));
    const go = () => get().then((v) => live && setGot({ v, wrong: "", busy: false }), (e: Error) => {
      if (!live) return;
      // The agent asked for the same at that moment, which stops this one.
      if (e.message === "Stopped.") t = window.setTimeout(go, 700);
      else setGot({ v: null, wrong: e.message, busy: false });
    });
    t = window.setTimeout(go, 200);
    return () => { live = false; clearTimeout(t); };
  }, [on, ...key]); // eslint-disable-line
  return got;
}

/** The board as a thing: its parts, how it sits in the model, and how warm it gets. `watts` by part is what a run of the circuit gave. */
export function Physical({ design, change, pick, setPick, inset, side, locked, say, add, watts: ran }: PageProps & { watts?: Record<number, number> }) {
  const box = useRef<HTMLDivElement>(null), view = useRef<BoardView | null>(null);
  const [tab, setTab] = useState<"fit" | "heat">("fit"), [back, setBack] = useState(false);
  const [air, setAir] = useState(25), [upright, setUpright] = useState(false), [again, setAgain] = useState(0);
  const seen = useAsk(true, [design], () => ask<Seen>("physical", "view", design));
  const fit = useAsk(tab === "fit" && !!seen.v, [design, again, !!seen.v], () => ask<Fit>("physical", "fit", design));
  const warm = useAsk(tab === "heat" && !!seen.v, [design, air, upright, ran, !!seen.v], () => ask<Warm>("physical", "warm", design, { air, upright, watts: ran ?? {} }, true));

  const picks = useRef({ pick, setPick });
  picks.current = { pick, setPick };
  useEffect(() => {
    const v = (view.current = new BoardView(box.current!));
    v.onPick = (id, more) => {
      const { pick: p, setPick: set } = picks.current;
      v.point(null);
      if (id === null) return more ? undefined : set({ parts: [], nets: [] });
      set({ parts: more ? (p.parts.includes(id) ? p.parts.filter((q) => q !== id) : [...p.parts, id]) : [id], nets: [] });
    };
    return () => { view.current = null; v.close(); };
  }, []);
  useEffect(() => view.current?.setInset(inset.left, inset.right), [inset.left, inset.right]);
  useEffect(() => { view.current?.set(seen.v); view.current?.pick(picks.current.pick.parts); }, [seen.v]);
  useEffect(() => view.current?.setWarm(tab === "heat" ? warm.v : null), [tab, warm.v, seen.v]);
  useEffect(() => view.current?.pick(pick.parts), [pick.parts, seen.v]);

  // The model follows the board a moment later: ask again until it has.
  const tries = useRef(0);
  useEffect(() => { tries.current = 0; }, [design]);
  useEffect(() => {
    if (!fit.wrong || tries.current >= 5) return;
    const t = setTimeout(() => { tries.current++; setAgain((n) => n + 1); }, 1500);
    return () => clearTimeout(t);
  }, [fit]);

  const last = design.board.layers - 1;
  const show = useCallback((f: Finding) => {
    setPick({ parts: f.parts, nets: f.nets });
    const under = f.layer !== null && f.layer === last && last > 0;
    if (under !== back) { setBack(under); view.current?.look(under); }
    view.current?.point(f.at, under);
  }, [setPick, last, back]);
  const start = async () => {
    try {
      const { script } = await ask<{ script: string }>("physical", "case", design);
      if (add) return add(script, "Started a case");
      await navigator.clipboard.writeText(script);
      say("The lines for the case are copied. Paste them into the script.");
    } catch (e) { say((e as Error).message, true); }
  };

  const chosen = pick.parts.length === 1 ? design.parts.find((p) => p.id === pick.parts[0] && p.place) : undefined;
  const found = tab === "fit" ? fit.v?.findings : warm.v?.findings;
  const got = tab === "fit" ? fit : warm;
  const tight = useMemo(() => (fit.v?.rooms ?? []).filter((r) => r.room !== null).slice(0, 6), [fit.v]);
  const ends = warm.v && range(warm.v);
  return (
    <>
      <div className="board3d" ref={box} role="img" aria-label={seen.v ? `The board with ${seen.v.comps.length} parts, in three dimensions` : "The board"} />
      {seen.wrong && <div className="starting"><p className="note">{seen.wrong}</p></div>}
      {seen.v && <div className="board3d-look">
        <SegmentedControl aria-label="Side of the board" size="sm" value={back ? "back" : "front"} options={[{ value: "front", label: "Front" }, { value: "back", label: "Back" }]}
          onChange={(v) => { setBack(v === "back"); view.current?.look(v === "back"); }} />
      </div>}
      {tab === "heat" && warm.v && ends && <div className="board3d-scale" aria-hidden="true">
        <b>Warmth</b><i style={{ background: cssRamp(SPEED) }} /><span>{degrees(ends[0])}</span><span>{degrees(ends[1])}</span>
      </div>}
      {side && <aside className="panel side" data-tall aria-label="The board in 3D">
        <div className="panel-head">
          <SegmentedControl aria-label="What to check" size="sm" fullWidth value={tab} onChange={(v) => { setTab(v); view.current?.point(null); }} options={[{ value: "fit", label: "Fit" }, { value: "heat", label: "Heat" }]} />
        </div>
        <div className="panel-body" aria-busy={got.busy}>
          {tab === "fit" && fit.v && !fit.v.placed && <>
            <p className="note">Build a case round this board. It gets walls, posts at the screw holes, an opening at each connector and a lid, and it follows the board when that changes.</p>
            <Button size="sm" disabled={locked} onClick={start}>Start a case</Button>
          </>}
          {tab === "heat" && <>
            <NumberInput label="Air round the board" unit="°C" size="sm" min={-60} max={150} value={air} onValueChange={(v) => v !== null && setAir(v)} hint="In a closed case this is the air inside it" />
            <SegmentedControl aria-label="How the board stands" size="sm" fullWidth value={upright ? "up" : "flat"} onChange={(v) => setUpright(v === "up")} options={[{ value: "flat", label: "Lying" }, { value: "up", label: "Upright" }]} />
            {chosen
              ? <NumberInput key={chosen.id} label={`Heat ${chosen.name || "of this part"} gives off`} unit="W" size="sm" min={0} max={1000} step={0.1} disabled={locked || ran?.[chosen.id] !== undefined} value={ran?.[chosen.id] ?? heatOf(chosen)} optional
                  hint={ran?.[chosen.id] !== undefined ? "From the last run of the circuit" : undefined}
                  onValueChange={(v) => { if (v !== heatOf(chosen)) change(withHeat(design, chosen.id, v), `Heat of ${chosen.name}`); }} />
              : <p className="note">Click a part to say how much heat it gives off.</p>}
          </>}
          {got.wrong && <Notice level="warn" action={tab === "fit" ? <Button size="sm" variant="secondary" onClick={() => setAgain((n) => n + 1)}>Check again</Button> : undefined}>{got.wrong}</Notice>}
          {tab === "heat" && warm.v && warm.v.watts > 0 && <Section id="board-warm" title="How warm" extra={<Badge>{watts(warm.v.watts)}</Badge>}>
            <dl className="facts">
              <div><dt>Hottest place on the board</dt><dd>{degrees(warm.v.hottest)}</dd></div>
              {warm.v.parts.filter((p) => p.watts > 0).slice(0, 12).map((p) => <div key={p.part}>
                <dt><button className="board3d-name" onClick={() => setPick({ parts: [p.part], nets: [] })}>{p.name}</button><small>{watts(p.watts)}</small></dt>
                <dd title={p.inside === null ? "The board at its pads" : `Inside the part, ${p.how}`} data-warn={(p.limit !== null && (p.inside ?? p.board) > p.limit) || undefined}>{degrees(p.inside ?? p.board)}{p.inside === null && <small> at its pads</small>}</dd>
              </div>)}
            </dl>
          </Section>}
          {found && (found.length > 0 || (tab === "fit" ? fit.v?.placed : warm.v!.watts > 0)) && <Section id={`board-${tab}`} title="Found" extra={found.length > 0 && <Badge>{found.length}</Badge>}>
            {found.length ? <ul className="issues">{found.map((f, i) => <li key={i} data-level={f.bad ? "stop" : "warn"}>
              <span className="issue-icon">{Icons.warn}</span><button className="board3d-find" onClick={() => show(f)}>{f.says}</button>
            </li>)}</ul> : <p className="note">{tab === "fit" ? "Nothing runs into the board, and every connector gets its plug." : "Every part stays under the limits it is known to have."}</p>}
          </Section>}
          {tab === "fit" && tight.length > 0 && <Section id="board-room" title="Room above" summary={`Least over ${tight[0].name}`}>
            <dl className="facts">{tight.map((r) => <div key={r.part}><dt>{r.name}</dt><dd>{r.room!.toFixed(1)} mm</dd></div>)}</dl>
          </Section>}
          {got.v && got.v.notes.length > 0 && <Section id="board-notes" title="What this leaves out" closed>
            {got.v.notes.map((n) => <p className="note small" key={n}>{n}</p>)}
          </Section>}
        </div>
      </aside>}
    </>
  );
}
