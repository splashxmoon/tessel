import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { IconButton } from "@/components/ui/icon-button";
import { Icons } from "@/components/icons";
import { lessonOf, next, over, watch, type LessonId, type Seen } from "./lessons.ts";
import { guide, useGuide } from "./store.ts";

/** The first of these that is on screen, unless it is most of the window: a ring round all of it points at nothing. */
function target(at: string[] = []): DOMRect | null {
  for (const s of at) for (const el of document.querySelectorAll(s)) {
    const r = el.getBoundingClientRect();
    if (r.width > 4 && r.height > 4 && r.bottom > 0 && r.top < innerHeight && r.width * r.height < innerWidth * innerHeight * 0.45) return r;
  }
  return null;
}

/** The card of a lesson: small, beside the model, and never in the way of doing something else. */
export function LessonCard({ look, onStart, onLeave }: { look: () => Seen; onStart: (id: LessonId, over?: boolean) => void; onLeave: () => void }) {
  const g = useGuide(), r = g.running, live = useRef(look), [ring, setRing] = useState<DOMRect | null>(null), [why, setWhy] = useState(false);
  live.current = look;
  const lesson = lessonOf(r?.id), end = !!r && over(r), step = r && !end ? lesson!.steps[r.step] : null;
  useEffect(() => {
    if (!r) return;
    const t = setInterval(() => {
      const now = guide.get().running;
      if (!now || over(now)) return setRing(null);
      const then = watch(now, live.current());
      if (then !== now) guide.set({ running: then, progress: { ...guide.get().progress, [then.id]: over(then) ? "done" : then.step } });
      const box = guide.get().folded || document.querySelector("dialog[open]") ? null : target(lessonOf(then.id)!.steps[then.step]?.at);
      setRing((o) => (o && box && ["x", "y", "width", "height"].every((k) => Math.abs(o[k as "x"] - box[k as "x"]) < 1) ? o : box));
    }, 160);
    return () => { clearInterval(t); setRing(null); };
  }, [!r]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => setWhy(false), [r?.step]);
  if (!r || !lesson) return null;
  const skip = () => { const n = { ...r, step: r.step + 1, then: live.current() }; guide.set({ running: n, progress: { ...g.progress, [r.id]: over(n) ? "done" : n.step } }); };
  const after = next(g.progress);
  return <>
    {ring && <div className="lesson-ring" aria-hidden="true" style={{ left: ring.x - 4, top: ring.y - 4, width: ring.width + 8, height: ring.height + 8 }} />}
    <section className="lesson" aria-label={`Lesson: ${lesson.title}`} data-folded={g.folded || undefined}>
      <header><b>{lesson.title}</b><small>{end ? "Done" : `${r.step + 1} of ${lesson.steps.length}`}</small>
        <IconButton size="sm" icon={Icons.down} label={g.folded ? "Show the lesson" : "Fold the lesson away"} aria-expanded={!g.folded} onClick={() => guide.set({ folded: !g.folded })} />
        <IconButton size="sm" icon={Icons.close} label="Leave the lesson" onClick={onLeave} /></header>
      <div className="lesson-bar" aria-hidden="true">{lesson.steps.map((_, i) => <i key={i} data-on={i < r.step || undefined} />)}</div>
      <div role="status">{!g.folded && <p>{step?.say ?? lesson.end}</p>}</div>
      {!g.folded && <>
        {step?.more && (why ? <p className="note">{step.more}</p> : <button className="link quiet" onClick={() => setWhy(true)}>More about this</button>)}
        <footer>{end ? <>
          <Button size="sm" variant="ghost" onClick={onLeave}>Close</Button>
          {after && <Button size="sm" onClick={() => onStart(after.id)}>Next: {after.title}</Button>}
        </> : <>
          {r.step > 0 && <Button size="sm" variant="ghost" onClick={() => onStart(r.id, true)}>Start over</Button>}
          <Button size="sm" variant="ghost" onClick={skip}>Skip this step</Button>
        </>}</footer>
      </>}
    </section>
  </>;
}
