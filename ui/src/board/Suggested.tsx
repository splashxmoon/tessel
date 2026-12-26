import { useId, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Icons } from "@/components/icons";
import type { BoardWork } from "@/lib/useBoard";

const SIGN = { add: "+", remove: "−", change: "~" }, HOW = { add: "Added", remove: "Taken away", change: "Changed" };
const kept = (b: BoardWork) => (b.skip.length ? `Keep ${b.list.length - b.skip.length} of ${b.list.length}` : "Keep");

/** A circuit an agent suggests, change by change, over the message box. */
export function BoardCard({ b, shown, onShow }: { b: BoardWork; /** The circuit is on screen. */ shown: boolean; onShow: () => void }) {
  const [folded, setFolded] = useState(false), title = useId(), o = b.offer;
  if (o && !b.here) return (
    <section className="sug" aria-label="A circuit for another project">
      <header><b>A circuit for {o.name || "another project"}</b></header>
      <p className="sug-note">You have another project open, so nothing here was touched. Open that one to keep it.</p>
      <footer><Button size="sm" variant="ghost" onClick={b.drop}>Drop</Button></footer>
    </section>
  );
  if (!b.active) return null;
  return (
    <section className="sug" aria-labelledby={title}>
      <header>
        <b id={title}>{`Suggested circuit: ${b.list.length} ${b.list.length === 1 ? "change" : "changes"}`}</b>
        {!shown && <button className="link" onClick={onShow}>See it</button>}
        <IconButton icon={folded ? Icons.up : Icons.down} label={folded ? "Show the changes" : "Fold this away"} size="sm" onClick={() => setFolded(!folded)} />
      </header>
      {!folded && <div className="sug-in">
        {!b.whole && <p className="sug-note">The agent did not finish. This is its last version.</p>}
        <ul>{b.list.map((c) => { const on = !b.skip.includes(c.id); return (
          <li key={c.id} data-off={!on || undefined}>
            <label className="sug-row">{b.list.length > 1 && <input type="checkbox" checked={on} onChange={() => b.flip(c.id)} />}<i data-how={c.how} role="img" aria-label={HOW[c.how]}>{SIGN[c.how]}</i><span>{c.title}</span></label>
            {c.lines.length > 0 && <ul className="sug-lines">{c.lines.map((l) => <li key={l}>{l}</li>)}</ul>}
          </li>); })}</ul>
        {b.kept > 0 && <p className="sug-note">You changed some of this too, so yours stays there.</p>}
      </div>}
      <footer><Button size="sm" disabled={b.skip.length >= b.list.length} onClick={b.keep}>{kept(b)}</Button><Button size="sm" variant="ghost" onClick={b.drop}>Drop</Button></footer>
    </section>
  );
}
/** Over the circuit: whose version is looked at. */
export function BoardBar({ b }: { b: BoardWork }) {
  if (!b.active) return null;
  return (
    <div className="float sug-bar" role="group" aria-label="Suggested circuit">
      <SegmentedControl aria-label="What to look at" size="sm" value={b.seeing ? "theirs" : "yours"} onChange={(v) => b.setSeeing(v === "theirs")} options={[{ value: "yours", label: "Yours" }, { value: "theirs", label: "Suggested" }]} />
      {b.seeing && <small>Go to Yours to change something.</small>}
      <span className="sug-do"><Button size="sm" disabled={b.skip.length >= b.list.length} onClick={b.keep}>{kept(b)}</Button><Button size="sm" variant="ghost" onClick={b.drop}>Drop</Button></span>
    </div>
  );
}
