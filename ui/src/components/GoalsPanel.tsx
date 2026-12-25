import { useRef, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { doing, mark, repair, summary, type Goal, type GoalsPoll } from "@/lib/goals";
import { Icons } from "./icons";
import { Notice, Running } from "./SimParts";

type Props = {
  head: ReactNode;
  /** Null until they have come in. */
  goals: Goal[] | null;
  check: GoalsPoll | null;
  busy: boolean;
  onRun: () => void; onStop: () => void;
  /** Put a request in the chat, for the person to send. */
  onAsk: (text: string) => void;
  /** All of it as pages to send. */
  onReport: () => void;
};

const WRITE = "Write goals for this design: what it must hold, how far it may bend, its weight, and the size it must fit in. Use the numbers I gave, ask me for the ones that are missing, then check them.";

export function GoalsPanel({ head, goals, check, busy, onRun, onStop, onAsk, onReport }: Props) {
  const run = !!check?.running, began = useRef(0), all = goals ?? [], sum = summary(all), fix = repair(all), slow = all.some((g) => g.test);
  if (run && !began.current) began.current = Date.now();
  if (!run) began.current = 0;
  return (
    <section className="panel side" aria-label="Goals">
      {head}
      <div className="panel-body">
        {goals && !all.length && <p className="note">Nothing is said yet about what this design must do. Tell the agent, such as "holds 50 kg here, bends under 1 mm, weighs under 200 g", and each becomes a goal that passes or fails.</p>}
        {goals && !all.length && <p className="note">To write one yourself, add a line such as <code>goal("weight &lt; 200 g");</code> under Script in Design.</p>}
        {all.length > 0 && <div className="goals-sum" role="status"><b data-level={sum.level}>{sum.word}</b>{sum.about && <p>{sum.about}</p>}</div>}
        {run && <Running title={doing(check!.doing)} progress={check!.progress} since={began.current} />}
        {all.length > 0 && <ul className="goals">{all.map((g) => <Item key={g.n} g={g} />)}</ul>}
      </div>
      <footer className="panel-foot">
        {check?.error && !run && <Notice level="bad">{check.error}</Notice>}
        {run ? <Button variant="secondary" icon={Icons.stop} onClick={onStop}>Stop</Button>
          : goals && !all.length ? <Button icon={Icons.spark} disabled={busy} onClick={() => onAsk(WRITE)}>Ask the agent to write goals</Button>
          : <>
            {fix && <Button variant="secondary" icon={Icons.spark} disabled={busy} onClick={() => onAsk(fix)}>Ask the agent to meet them</Button>}
            {slow && <Button disabled={busy} onClick={onRun}>Check all goals</Button>}
            {all.length > 0 && <Button variant="secondary" icon={Icons.file} disabled={busy} onClick={onReport}>Make a report</Button>}
          </>}
      </footer>
    </section>
  );
}

function Item({ g }: { g: Goal }) {
  const m = mark(g), old = g.state === "stale" || g.state === "unchecked";
  // The person's own words come first, then what is held against them.
  const limit = g.title.startsWith(g.limit) ? null : g.limit;
  return (
    <li data-level={m.level}>
      <header><b>{g.title}</b><span className="goal-mark" data-level={m.level}>{m.level === "good" ? Icons.check : m.level === "none" ? null : Icons.warn}{m.word}</span></header>
      {limit && <p>{limit}{g.part && `, ${g.part}`}</p>}
      {g.figure && !old && <p className="goal-figure">{g.figure}</p>}
      {g.state !== "unchecked" && <p>{g.why}</p>}
      {g.notes.length > 0 && <details><summary>About this check</summary><ul>{g.notes.map((n) => <li key={n}>{n}</li>)}</ul></details>}
    </li>
  );
}
