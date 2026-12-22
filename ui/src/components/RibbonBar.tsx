import { useEffect, useRef, type ReactNode } from "react";
import { Icons } from "./icons";

/** The tools above the canvas. Its buttons size to the room between the panels; what still does not fit is one click away. */
export function RibbonBar({ label, counts, children }: { label: string; /** How many buttons each group has, to size them. */ counts: number[]; children: ReactNode }) {
  const bar = useRef<HTMLDivElement>(null), row = useRef<HTMLDivElement>(null);
  const edges = () => { const r = row.current, b = bar.current; if (!r || !b) return; b.dataset.left = String(r.scrollLeft > 4); b.dataset.right = String(r.scrollLeft + r.clientWidth < r.scrollWidth - 4); };
  useEffect(() => { edges(); const o = new ResizeObserver(edges); if (row.current) o.observe(row.current); return () => o.disconnect(); }, []);
  const go = (way: number) => { const r = row.current; r?.scrollBy({ left: way * r.clientWidth * 0.7, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }); };
  return (
    <div className="ribbon" ref={bar} style={{ "--cols": counts.reduce((n, c) => n + Math.max(2, Math.ceil(c / 2)), 0) /* a name is about two buttons wide */, "--groups": counts.length } as React.CSSProperties}>
      <div className="ribbon-row" role="toolbar" aria-label={label} ref={row} onScroll={edges}
        onWheel={(e) => { const r = e.currentTarget; if (r.scrollWidth > r.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) r.scrollLeft += e.deltaY; }}>
        {children}
      </div>
      {/* Keys reach every tool as it is, so these are for the pointer. */}
      <button className="ribbon-go" data-way="left" tabIndex={-1} aria-hidden="true" title="Earlier tools" onClick={() => go(-1)}>{Icons.down}</button>
      <button className="ribbon-go" data-way="right" tabIndex={-1} aria-hidden="true" title="More tools" onClick={() => go(1)}>{Icons.down}</button>
    </div>
  );
}
