import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { Icons } from "@/components/icons";
import { describe, nearest } from "./describe.ts";
import { ABOUT, pictureOf } from "./examples.ts";
import { LESSONS, next, type LessonId } from "./lessons.ts";
import { guide, thumbs, useGuide } from "./store.ts";
import type { Doing } from "./Guide";

type Example = { name: string; script: string };
const file = (p: string) => p.split("/").pop()!;
const plain = (p: string) => file(p).replace(/\.(rhai|dxf|step|stp|stl|3mf)$/i, "");

/** Where a person starts: describe a part, start a new one, open one, learn, or take an example. It needs no agent. */
export function Home({ examples, recent, agent, locked, now, going, onLesson }: {
  examples: Example[]; recent: string[];
  /** The agent that is signed in, by name, or null. */
  agent: string | null; locked: boolean;
  /** The model on the bed: its name and a picture. */
  now: { name: string; picture: () => string | null } | null;
  going: Doing; onLesson: (id: LessonId) => void;
}) {
  const g = useGuide(), box = useRef<HTMLDialogElement>(null), [text, setText] = useState("");
  useEffect(() => { const d = box.current!; if (g.home && !d.open) { d.showModal(); document.getElementById("home-ask")?.focus(); } if (!g.home && d.open) d.close(); }, [g.home]);
  const leave = () => guide.set({ home: false }), then = (f: () => void) => () => { leave(); f(); };
  const said = text.trim(), made = useMemo(() => (said ? describe(said) : null), [said]);
  const like = useMemo(() => (said ? nearest(said, examples.map((x) => ({ ...x, words: ABOUT[x.name]?.words ?? "" }))) : []), [said, examples]);
  // Plain shapes are made here at once. The rest is for the agent, when there is one.
  const here = !!made && (!made.missed.length || !agent);
  const go = () => { if (locked || !said) return; if (here) { leave(); going.make(made!.script, made!.name); } else if (agent) { leave(); going.ask(said); } };
  const pics = useMemo(() => (g.home ? thumbs.all() : {}), [g.home]), [shown, setShown] = useState<string | null>(null), there = !!now;
  // The model may still be on its way into the picture.
  useEffect(() => { if (!g.home || !there) return; const f = () => setShown(now?.picture() ?? null), t = setTimeout(f, 900); f(); return () => clearTimeout(t); }, [g.home, there]); // eslint-disable-line react-hooks/exhaustive-deps
  const offer = next(g.progress);
  return (
    <dialog ref={box} className="home" aria-labelledby="home-title" onClose={leave}>
      {g.home && <>
        <header data-tauri-drag-region="deep"><h1 id="home-title">Tessel</h1>{now && <Button size="sm" variant="secondary" onClick={leave}>Back to the model</Button>}</header>
        <div className="home-page">
          {locked && <p className="notice" data-level="warn" role="status">{Icons.warn}<span>The agent is working on your model. You can start something else when it is done, or stop it first.</span></p>}
          <form className="home-ask" onSubmit={(e) => { e.preventDefault(); go(); }}>
            <label htmlFor="home-ask">Describe a part</label>
            <div><input id="home-ask" value={text} spellCheck={false} autoComplete="off" placeholder="A plate 80 x 50 x 5 mm with four 4 mm holes" aria-describedby="home-said" onChange={(e) => setText(e.target.value)} />
              <Button type="submit" disabled={locked || !said || (!here && !agent)}>{!said || here ? "Make it" : agent ? `Ask ${agent}` : "Make it"}</Button></div>
            <div id="home-said" className="home-said" role="status">
              {!said ? <p>{agent ? `Plain shapes with sizes are made at once. ${agent} makes the rest.` : "Plain shapes with sizes and holes are made right here, without an agent."}</p>
                : here ? <>
                  <p><b>{made!.said}.</b>{made!.assumed.length > 0 && ` Not said, so a usual size: ${list(made!.assumed)}. Every size gets a slider.`}</p>
                  {made!.missed.length > 0 && <p>Not understood: {list(made!.missed.map((w) => `“${w}”`))}. An agent could do that part. <button type="button" className="link" onClick={then(going.accounts)}>Sign in to one</button></p>}
                  {agent && <p><button type="button" className="link" disabled={locked} onClick={() => { leave(); going.ask(said); }}>Ask {agent} instead</button></p>}
                </> : agent ? <p>{agent} makes this. You can watch, and stop it at any time.</p>
                : <p>{like.length ? "Without an agent only plain shapes can be made from words. The nearest examples are below, and all their sizes can be changed." : "Without an agent only plain shapes can be made from words: a box, plate, cylinder, tube, ball or cone, with holes."} <button type="button" className="link" onClick={then(going.accounts)}>Sign in to an agent</button></p>}
              {said && !here && !agent && like.length > 0 && <ul className="home-cards" data-near>{like.map((x) => <Card key={x.name} name={x.name} about={ABOUT[x.name]?.about} picture={pictureOf(x.name)} off={locked} onClick={then(() => going.example(x))} />)}</ul>}
            </div>
          </form>

          <section aria-labelledby="home-start"><h2 id="home-start">Start</h2>
            <ul className="home-start">
              <Start icon={Icons.cube} name="New part" about="A block to shape by hand" off={locked} onClick={then(going.part)} />
              <Start icon={Icons.pen} name="New drawing" about="Flat, with lines and dimensions" off={locked} onClick={then(going.drawing)} />
              <Start icon={Icons.open} name="Open a model" about="A model, STEP, STL or 3MF" off={locked} onClick={() => going.open()} />
              <Start icon={Icons.file} name="Open a drawing" about="A DXF from any CAD program" off={locked} onClick={() => going.open("dxf")} />
            </ul>
          </section>

          <section aria-labelledby="home-recent"><h2 id="home-recent">Recent</h2>
            {now || recent.length ? <ul className="home-cards">
              {now && <Card name={now.name} about="Go on where you were" picture={shown ?? undefined} onClick={leave} />}
              {recent.map((p) => <Card key={p} name={plain(p)} about={/\.dxf$/i.test(p) ? "Drawing" : p.split("/").slice(-2, -1)[0]} title={p} picture={pics[p]} drawing={/\.dxf$/i.test(p)} off={locked} onClick={then(() => going.openAt(p))} />)}
            </ul> : <p className="note">Files you open or save show here.</p>}
          </section>

          <section aria-labelledby="home-learn"><h2 id="home-learn">Learn by doing</h2>
            <p className="note">Short lessons in the real app. Leave one at any time, it goes on where you stopped.</p>
            <ol className="home-lessons">{LESSONS.map((l) => { const at = g.progress[l.id], done = at === "done", half = typeof at === "number" && at > 0; return (
              <li key={l.id}><button disabled={locked} data-next={offer?.id === l.id || undefined} onClick={() => { leave(); onLesson(l.id); }}>
                <i data-done={done || undefined} aria-hidden="true">{done ? Icons.check : LESSONS.indexOf(l) + 1}</i>
                <span><b>{l.title}</b><small>{l.about}</small></span>
                <small>{done ? "Done" : half ? `Step ${(at as number) + 1} of ${l.steps.length}` : `${l.minutes} min`}</small>
              </button></li>); })}</ol>
          </section>

          <section aria-labelledby="home-examples"><h2 id="home-examples">Examples</h2>
            <p className="note">Each opens as a model of your own, with sizes to change.</p>
            <ul className="home-cards">{examples.map((x) => <Card key={x.name} name={x.name} about={ABOUT[x.name]?.about} picture={pictureOf(x.name)} off={locked} onClick={then(() => going.example(x))} />)}</ul>
          </section>
          <footer><Switch size="sm" label="Show this when Tessel opens" checked={g.atStart} onChange={(e) => guide.set({ atStart: e.target.checked })} /></footer>
        </div>
      </>}
    </dialog>
  );
}
const list = (l: string[]) => l.join(", ").replace(/, ([^,]*)$/, " and $1");

function Start({ icon, name, about, off, onClick }: { icon: ReactNode; name: string; about: string; off: boolean; onClick: () => void }) {
  return <li><button disabled={off} onClick={onClick}><i aria-hidden="true">{icon}</i><span><b>{name}</b><small>{about}</small></span></button></li>;
}
function Card({ name, about, picture, drawing, title, off, onClick }: { name: string; about?: string; picture?: string; drawing?: boolean; title?: string; off?: boolean; onClick: () => void }) {
  return <li><button disabled={off} title={title} onClick={onClick}>{picture ? <img src={picture} alt="" loading="lazy" /> : <i aria-hidden="true">{drawing ? Icons.pen : Icons.cube}</i>}<b>{name}</b>{about && <small>{about}</small>}</button></li>;
}
