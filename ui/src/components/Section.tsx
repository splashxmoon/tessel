import { useState, type ReactNode } from "react";
import { keep, recall } from "@/lib/api";
import { Icons } from "./icons";

/** A part of a panel that folds away, and stays how it was left. */
export function Section({ id, title, extra, children, closed }: { id: string; title: string; extra?: ReactNode; children: ReactNode; closed?: boolean }) {
  const [open, setOpen] = useState(() => recall(`section:${id}`, !closed));
  return (
    <section className="section" data-open={open || undefined}>
      <header>
        <button aria-expanded={open} aria-controls={`section-${id}`} onClick={() => { setOpen(!open); keep(`section:${id}`, !open); }}>
          <i>{Icons.down}</i><h3>{title}</h3>
        </button>
        {extra}
      </header>
      {open && <div id={`section-${id}`} className="section-body">{children}</div>}
    </section>
  );
}
