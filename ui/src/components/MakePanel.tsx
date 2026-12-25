import { useEffect, useMemo, useState } from "react";
import { Badge, type BadgeTone } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { call, openUrl, pickSave } from "@/lib/api";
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
  head: React.ReactNode; rev: number; view: Viewport | null;
  /** The agent is changing the model. */
  locked: boolean;
  say: (text: string, bad?: boolean, at?: string) => void; onAsk: (text: string) => void;
};

/** Can a shop make it? Each part, each way to make it, and what is in the way. */
export function MakePanel({ head, rev, view, locked, say, onAsk }: Props) {
  const [got, setGot] = useState<{ rev: number; making: M.Making } | null>(null), [error, setError] = useState<string | null>(null);
  const [part, setPart] = useState(0), [chosen, setChosen] = useState<M.Process | null>(null), [held, setHeld] = useState<string | null>(null);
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
  const flat = async () => {
    try {
      const to = await pickSave(`${piece!.name} flat.dxf`);
      if (!to) return;
      await call("save", { path: to, kind: "text", text: await call<string>("flat_pattern", { part: piece!.part }) });
      say("Saved the flat pattern.", false, to);
    } catch (e) { say((e as Error).message, true); }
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

          {(way.facts.length > 0 || way.flat) && <Section id="make-facts" title="Measured">
            <dl className="facts make-facts">{way.facts.map(([a, b]) => <div key={a}><dt>{a}</dt><dd>{b}</dd></div>)}</dl>
            {way.flat && <Button size="sm" variant="secondary" onClick={() => void flat()}>Save the flat pattern (DXF)</Button>}
          </Section>}

          <Section id="make-unknown" title="Not checked">
            <ul className="make-unknown">{way.unknown.map((t) => <li key={t}>{t}</li>)}
              <li>Limits are the general advice of published guides. Ask your shop for its own. There are no prices here.</li>
              {got.making.skipped.length > 0 && <li>Left out as bought or only there to check a fit: {got.making.skipped.join(", ")}.</li>}
            </ul>
          </Section>
        </>}
      </div>
    </section>
  );
}
