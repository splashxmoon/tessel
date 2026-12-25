import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { call } from "@/lib/api";
import { goalRows, rows, untested, type Column, type ComparePoll, type Given } from "@/lib/compare";
import { mark } from "@/lib/goals";
import "../results.css";
import { Icons } from "./icons";
import { Notice, Running } from "./SimParts";

type Props = {
  open: boolean; onClose: () => void;
  /** What there is to choose from, newest first; and the ones chosen already, if any. */
  from: (Given & { about?: string })[]; start: number[] | null;
  material: string; inches: boolean; locked: boolean;
  onTake: (g: Given) => void;
};
const text = (e: unknown) => (e instanceof Error ? e.message : String(e)), MOST = 4;

/** Two to four versions side by side. */
export function ComparePanel({ open, onClose, from, start, material, inches, locked, onTake }: Props) {
  const [picked, setPicked] = useState<number[]>([]), [given, setGiven] = useState<Given[] | null>(null);
  const [poll, setPoll] = useState<ComparePoll | null>(null), [all, setAll] = useState<Column[]>([]), [error, setError] = useState<string | null>(null), [began, setBegan] = useState(0);
  const go = async (g: Given[], test: boolean) => {
    setError(null); setGiven(g); setBegan(Date.now());
    if (!test) setAll([]);
    try { await call("compare_start", { versions: g, material, test }); setPoll({ running: true, doing: "", progress: 0, error: null, rev: -1 }); } catch (e) { setError(text(e)); }
  };
  useEffect(() => {
    if (!open) return;
    setPoll(null); setAll([]); setError(null); setGiven(null);
    setPicked(start ?? from.map((_, i) => i).slice(0, 2));
    if (start && start.length > 1) void go(start.map((i) => from[i]), false);
    // Nothing goes on at work behind a closed window.
    return () => void call("compare_stop").catch(() => {});
  }, [open]); // eslint-disable-line react-hooks/exhaustive-deps
  const run = !!poll?.running;
  useEffect(() => {
    if (!open || !run) return;
    let off = false, rev = -1, t = 0;
    const look = async () => {
      try { const p = await call<ComparePoll>("compare_poll", { rev }); if (off) return; rev = p.rev; if (p.all) setAll(p.all); setPoll(p); if (!p.running) return; } catch (e) { if (!off) setError(text(e)); return; }
      t = window.setTimeout(look, 250);
    };
    void look();
    return () => { off = true; clearTimeout(t); };
  }, [open, run, given, began]);
  const turn = (i: number, on: boolean) => setPicked((l) => (on ? [...l, i].slice(0, MOST) : l.filter((k) => k !== i)));
  const goals = goalRows(all), changed = all.some((c) => c.gone.length || c.new.length || c.eased.length);
  // The oldest comes first, so that the others are told by what was changed since.
  const order = [...picked].sort((a, b) => b - a);
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Compare versions" width={given ? 980 : 520}
      description={given ? "The pictures are to one scale. Each is held against the first." : "Choose two to four. The oldest is what the others are held against."}
      footer={given ? <><Button variant="secondary" onClick={() => { void call("compare_stop"); setGiven(null); setPoll(null); setAll([]); }}>Choose others</Button>
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={() => void call("compare_stop")}>Stop</Button> : untested(all) && <Button onClick={() => void go(given, true)}>Test the goals</Button>}</>
        : <Button disabled={picked.length < 2} onClick={() => void go(order.map((i) => from[i]), false)}>Compare</Button>}>
      <div className="compare">
        {(error ?? poll?.error) && <Notice level="bad">{error ?? poll?.error}</Notice>}
        {!given ? (from.length < 2 ? <p className="note">There is only one version so far. Every change to the design makes another, and so does a search under Explore.</p>
          : <div className="compare-pick">{from.map((v, i) => <Switch key={i} size="sm" placement="end" label={v.name} description={v.about} checked={picked.includes(i)} disabled={!picked.includes(i) && picked.length >= MOST} onChange={(e) => turn(i, e.target.checked)} />)}</div>)
        : <>
          {run && (all.length ? <Running title={poll!.doing || "Testing"} progress={poll!.progress} since={began} /> : <p className="looking" role="status"><Spinner />{poll!.doing || "Building them"}</p>)}
          {all.length > 0 && <div className="compare-scroll"><table>
            <thead>
              <tr><td />{all.map((c, i) => <th key={i} scope="col">{c.name}</th>)}</tr>
              <tr><td />{all.map((c, i) => <td key={i}>{c.error ? <Notice level="bad">It does not build: {c.error}</Notice> : <img src={c.picture} alt={`${c.name}, from the front left above`} />}</td>)}</tr>
            </thead>
            <tbody>
              {rows(all, inches).map((r) => <tr key={r.name}><th scope="row">{r.name}</th>{r.cells.map((c, i) => <td key={i} data-differs={c.differs || undefined}>{c.text}{c.than && <small>{c.than}</small>}</td>)}</tr>)}
              {goals.map((r) => <tr key={r.name}><th scope="row">{r.name}</th>{r.cells.map((g, i) => {
                if (all[i].error) return <td key={i} />;
                if (!g) return <td key={i}>Not a goal here</td>;
                const m = mark(g);
                return <td key={i}><span className="goal-mark" data-level={m.level}>{m.word}</span>{g.state !== "unchecked" && <small>{g.figure}{g.figure && g.state === "unknown" ? " " : ""}{g.state === "unknown" && g.why}</small>}</td>;
              })}</tr>)}
              {changed && <tr><th scope="row">Changed since the first</th>{all.map((c, i) => <td key={i}>{c.eased.map((e) => <small key={e}>Goal {e}</small>)}{(c.gone.length > 0 || c.new.length > 0) && <p className="compare-lines">{c.gone.map((l, k) => <del key={`-${k}`}>− {l}</del>)}{c.new.map((l, k) => <ins key={`+${k}`}>+ {l}</ins>)}</p>}{c.more > 0 && <small>And {c.more} more lines.</small>}</td>)}</tr>}
              <tr><td />{all.map((c, i) => <td key={i}>{!c.error && <Button size="sm" variant="secondary" disabled={locked} onClick={() => { onTake(given[i]); onClose(); }}>Use this one</Button>}</td>)}</tr>
            </tbody>
          </table></div>}
        </>}
      </div>
    </Dialog>
  );
}
