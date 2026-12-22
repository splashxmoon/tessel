import { useState, type ReactNode } from "react";
import { keep, recall } from "@/lib/api";
import { Icons } from "./icons";

type Props = {
  id: string; title: string; extra?: ReactNode; children: ReactNode; closed?: boolean;
  /** One line on what is inside, shown while it is folded. */
  summary?: ReactNode;
  /** Folded from outside, with onOpen; otherwise it stays how it was left. */
  open?: boolean; onOpen?: (open: boolean) => void;
};

/** A part of a panel that folds away. */
export function Section({ id, title, extra, children, closed, summary, open: told, onOpen }: Props) {
  const [own, setOwn] = useState(() => recall(`section:${id}`, !closed));
  const open = told ?? own;
  const turn = () => { if (told === undefined) { setOwn(!open); keep(`section:${id}`, !open); } onOpen?.(!open); };
  return (
    <section className="section" data-open={open || undefined}>
      <header>
        <button aria-expanded={open} aria-controls={open ? `section-${id}` : undefined} onClick={turn}>
          <i>{Icons.down}</i><h3>{title}</h3>
        </button>
        {extra}
      </header>
      {open ? <div id={`section-${id}`} className="section-body">{children}</div> : summary && <p className="section-sum">{summary}</p>}
    </section>
  );
}
