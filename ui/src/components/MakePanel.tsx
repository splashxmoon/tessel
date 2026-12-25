import { useEffect, useMemo, useState } from "react";
import { keep, recall } from "@/lib/api";
import type { Unit } from "@/lib/viewport";
import { CutListView, FlatPattern, Num } from "./SheetPanel";
import { Badge, type BadgeTone } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { call, openUrl } from "@/lib/api";
import * as M from "@/lib/making";
import type { Viewport } from "@/lib/viewport";
import { cap } from "./DesignPanel";
import { Icons } from "./icons";
import { Section } from "./Section";

/** Printing it here, or having a shop make it. */
export const MakeHead = ({ making, onMaking }: { making: boolean; onMaking: (on: boolean) => void }) => (
  <header className="panel-head" data-tauri-drag-region="deep">
    <SegmentedControl aria-label="How to make it" size="sm" fullWidth value={making ? "shop" : "print"} onChange={(v) => onMaking(v === "shop")}
      options={[{ value: "print", label: "3D print" }, { value: "shop", label: "Machine or bend" }]} />
  </header>
);

const TONES: Record<M.Verdict, BadgeTone> = { suits: "success", extra: "warning", changes: "danger", no: "neutral", unknown: "neutral" };

type Props = {
  head: React.ReactNode; rev: number; unit: Unit; /** The part to begin with. */ first?: number; view: Viewport | null;
  /** The agent is changing the model. */
  locked: boolean;
  say: (text: string, bad?: boolean, at?: string) => void; onAsk: (text: string) => void;
};

/** Can a shop make it? Each part, each way to make it, and what is in the way. */
export function MakePanel({ head, first = 0, unit, rev, view, locked, say, onAsk }: Props) {
  const [got, setGot] = useState<{ rev: number; making: M.Making } | null>(null), [error, setError] = useState<string | null>(null);
  const [part, setPart] = useState(first), [chosen, setChosen] = useState<M.Process | null>(null), [held, setHeld] = useState<string | null>(null);
  useEffect(() => {
    if (!rev || locked) return;
    let on = true;
    setHeld(null);
    const t = setTimeout(() => call<M.Making>("making").then((making) => { if (on) { setGot({ rev, making }); setError(null); } }).catch((e) => { if (on) { setGot(null); setError((e as Error).message); } }), 150);
    return () => { on = false; clearTimeout(t); };
  }, [rev, locked]);

  const pieces = got?.making.pieces ?? [], piece = pieces.find((p) => p.part === part) ?? pieces[0], way = piece && M.shown(piece, chosen), stale = !!got && got.rev !== rev;
  const key = (f: M.Finding) => `${piece?.part}:${way?.process}:${f.level}:${f.kind}:${f.title}`;
  const spots = useMemo(() => new Map((way?.findings ?? []).map((f) => [key(f), M.lit(f, piece!.part, key(f))])), [way, piece]); // eslint-disable-line
  const light = (k: string | null) => view?.showSpots(stale || !k ? [] : spots.get(k) ?? []);
  useEffect(() => light(held), [held, spots, view, stale]); // eslint-disable-line
  useEffect(() => () => view?.showSpots([]), [view]);
  const hold = (f: M.Finding) => {
    const k = key(f), on = held === k;
    setHeld(on ? null : k);
    if (on || !view) return;
    const c = view.getCamera(), at = M.stand(c.at, c.to, M.facing(f));
    if (at) view.goTo({ ...c, at });
  };
  const problem = (f: M.Finding) => {
    const k = key(f), on = held === k, shows = !!spots.get(k)?.length, sum = M.figures(f);
    return (
      <li key={k} data-level={f.level === "look" ? undefined : f.level} onMouseEnter={() => shows && light(k)} onMouseLeave={() => shows && light(held)}>
        <span className="issue-icon">{Icons.warn}</span>
        <div>
          <strong>{f.title}{f.count > 1 && `, ${f.count} places`}</strong>
          <p className="make-level">{M.LEVELS[f.level]}{sum && `: ${sum}`}</p>
          <p>{f.detail}</p>
          <p className="make-fix">{f.fix}</p>
          <div className="row">
            {shows && <button className="link quiet show" aria-pressed={on} onClick={() => hold(f)}>{on ? "Hide" : "Show where"}</button>}
            {way!.process !== "print" && <button className="link quiet show" disabled={locked} onClick={() => onAsk(M.request(piece!, way!, [f]))}>Ask for this change</button>}
            {f.source && <button className="link quiet show" title={f.source} onClick={() => void openUrl(f.source)}>{M.sourceName(f.source)}</button>}
          </div>
        </div>
      </li>
    );
  };

  return (
    <section className="panel side print make" aria-label="Can a shop make it?" aria-busy={stale || undefined}>
      {head}
      <div className="panel-body">
        {error ? <p className="note bad" role="alert">{error}</p> : !got ? <p className="looking" role="status"><Spinner />Looking at the shape</p> : !piece ? <p className="note">There is no part here to make. Bought parts and stand-ins are left out.</p> : way && <>
          <Section id="make-ways" title="Ways to make it" summary={`${M.NAMES[way.process]}: ${M.VERDICTS[way.verdict].toLowerCase()}`}>
            {pieces.length > 1 && <Select aria-label="Part" value={String(piece.part)} onChange={(v) => { setPart(Number(v)); setChosen(null); setHeld(null); }} options={pieces.map((p) => ({ value: String(p.part), label: cap(p.name), description: p.best ? `Best ${M.NAMES[p.best].toLowerCase()}` : "No way takes it as drawn" }))} />}
            <ul className="make-ways">{M.ordered(piece).map((w) => (
              <li key={w.process}><button aria-pressed={w === way} onClick={() => { setChosen(w.process); setHeld(null); }}>
                <span><b>{M.NAMES[w.process]}</b>{w.process === piece.best && <small>best match</small>}<Badge size="sm" tone={TONES[w.verdict]}>{M.VERDICTS[w.verdict]}</Badge></span>
                <small>{w.why}</small>
              </button></li>
            ))}</ul>
            {!piece.best && <p className="note">No way takes this part as it is drawn. Pick one to see what is in the way.</p>}
          </Section>

          {way.verdict !== "no" && <Section id="make-findings" title={`${M.NAMES[way.process]}: what a shop would say`} summary={way.findings.length ? `${way.findings.length} to look at` : "Nothing found"}>
            {way.findings.length ? <ul className="issues">{way.findings.map(problem)}</ul>
              : <p className="well"><span className="issue-icon">{way.verdict === "unknown" ? Icons.warn : Icons.check}</span><span>{way.verdict === "unknown" ? way.why : <><strong>Nothing found.</strong> See below for what was not checked.</>}</span></p>}
            {way.findings.length > 1 && way.process !== "print" && <Button size="sm" variant="secondary" disabled={locked} onClick={() => onAsk(M.request(piece, way, way.findings))}>Ask the agent to fix them all</Button>}
          </Section>}

          {way.basis && <Cost key={`${piece.part}${way.process}`} basis={way.basis} rev={got.rev} />}
          {way.process === "frame" && <Section id="make-cuts" title="Cut list"><CutListView part={piece.part} name={piece.name} rev={got.rev} unit={unit} say={say} /></Section>}

          {way.facts.length > 0 && <Section id="make-facts" title="Measured">
            <dl className="facts make-facts">{way.facts.map(([a, b]) => <div key={a}><dt>{a}</dt><dd>{b}</dd></div>)}</dl>
          </Section>}
          {way.flat && <Section id="make-flat" title="Flat pattern"><FlatPattern part={piece.part} name={piece.name} rev={got.rev} unit={unit} say={say} /></Section>}

          <Section id="make-unknown" title="Not checked">
            <ul className="make-unknown">{way.unknown.map((t) => <li key={t}>{t}</li>)}
              <li>Limits are the general advice of published guides. Ask your shop for its own.</li>
              {got.making.skipped.length > 0 && <li>Left out as bought or only there to check a fit: {got.making.skipped.join(", ")}.</li>}
            </ul>
          </Section>
        </>}
      </div>
    </section>
  );
}

/** Roughly what it costs and how long it takes: always a range, with every number it leans on open to change. */
function Cost({ basis, rev }: { basis: M.Basis; rev: number }) {
  const [quantity, setQuantity] = useState(() => recall("cost:quantity", 1)), [own, setOwnState] = useState<M.Own>(() => recall("cost:own", {})), [open, setOpen] = useState(false);
  const [got, setGot] = useState<M.Estimate | null>(null), [error, setError] = useState<string | null>(null);
  const set = M.setFor(own, basis, M.KEYS), asked = JSON.stringify([basis, quantity, set, rev]);
  useEffect(() => {
    let on = true;
    call<M.Estimate>("making_cost", { basis, quantity, set }).then((e) => { if (on) { setGot(e); setError(null); } }).catch((e) => { if (on) { setGot(null); setError((e as Error).message); } });
    return () => { on = false; };
  }, [asked]); // eslint-disable-line
  const setOwn = (to: M.Own) => { setOwnState(to); keep("cost:own", to); }, put = (a: M.Assume, to: M.Range | null) => setOwn(M.withOwn(own, basis, a.key, to));
  const time = (h: M.Range) => M.time([h[0] * 60, h[1] * 60]);
  return (
    <Section id="make-cost" title="Rough cost" summary={got ? `${M.money(got.each)} each` : undefined}>
      <dl className="facts"><div><dt>How many</dt><dd><Num label="How many parts" value={quantity} min={1} max={1e6} onKeep={(v) => { const n = Math.round(v); setQuantity(n); keep("cost:quantity", n); }} /></dd></div></dl>
      {error ? <p className="note" data-bad role="alert">{error}</p> : !got ? <p className="looking" role="status"><Spinner />Adding it up</p> : <>
        <p className="cost-sum" role="status">{M.money(got.each)}{got.quantity > 1 ? " each" : ""}</p>
        <p className="note">A guess in US dollars, not a quote. Ask a shop for a price.</p>
        <dl className="facts">
          {got.quantity > 1 && <div><dt>All {got.quantity.toLocaleString("en-US")}</dt><dd>{M.money(got.total)}</dd></div>}
          <div><dt>Work in the shop</dt><dd>{time(got.hours)}</dd></div>
          {got.lines.map((l) => <div key={l.label}><dt>{l.label}</dt><dd title={l.minutes ? M.time(l.minutes) : undefined}>{M.money(l.money)}</dd></div>)}
        </dl>
        <button className="link quiet cost-more" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Hide what this assumes" : `What this assumes (${got.assumes.length})`}</button>
        {open && <>
          <ul className="assumes">{got.assumes.map((a) => (
            <li key={a.key}><span>{a.label}</span>
              <span className="num-with"><Num label={`${a.label}, lowest`} value={a.lo} onKeep={(v) => put(a, [v, Math.max(v, a.hi)])} /><i>to</i><Num label={`${a.label}, highest`} value={a.hi} onKeep={(v) => put(a, [Math.min(v, a.lo), v])} /></span>
              <small><span>{a.key === "rate" || a.key === "price" ? "US dollars " : ""}{a.unit}</span>{a.own ? <button className="link quiet" onClick={() => put(a, null)}>Yours. Undo</button> : a.source ? <button className="link quiet" title={a.source} onClick={() => void openUrl(a.source)}>{M.sourceName(a.source)}</button> : <span>our guess</span>}</small></li>
          ))}</ul>
          <p className="note">Put in the numbers of your own shop. They are kept for next time.</p>
        </>}
        <p className="note">Left out: {got.left_out.map((t) => t.charAt(0).toLowerCase() + t.slice(1)).join("; ")}.</p>
      </>}
    </Section>
  );
}
