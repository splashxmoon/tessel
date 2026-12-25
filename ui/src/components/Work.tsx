import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Spinner } from "@/components/ui/spinner";
import { call } from "@/lib/api";
import type { Work } from "@/lib/useWork";
import { when } from "@/lib/versions";
import { Icons } from "./icons";
import { Report } from "./Problem";
import "../work.css";

type Kept = { id: string; name: string; changed: number; dropped: number; path: string | null; lines: number; picture: string | null };
const file = (p: string) => p.split(/[/\\]/).pop() ?? p;

function Thumb({ of, version }: { of: string; version: string | null }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => { if (version) void call<string | null>("work_picture", { of, version }).then((d) => setSrc(d && `data:image/*;base64,${d}`), () => {}); }, [of, version]);
  return <i>{src && <img src={src} alt="" />}</i>;
}

/** Work that is in no file. Nothing in it goes away by itself. */
function Unsaved({ work, locked, say }: { work: Work; locked: boolean; say: (t: string, bad?: boolean) => void }) {
  const [list, setList] = useState<Kept[] | null>(null);
  const look = () => void call<Kept[]>("work_list").then(setList, (e) => { say((e as Error).message, true); setList([]); });
  useEffect(look, []); // eslint-disable-line
  const act = (f: () => Promise<unknown>) => void f().catch((e) => say((e as Error).message, true));
  return (
    <Dialog open onOpenChange={(o) => !o && work.setAsk(null)} size="md" title="Unsaved work" description="Models with changes that are in no file. They stay here until you save or delete them." footer={<Button onClick={() => work.setAsk(null)}>Done</Button>}>
      {!list ? <p className="looking" role="status"><Spinner />Looking</p> : !list.length ? <p className="note">There is nothing else. What you have open is kept as you change it.</p> : (
        <ul className="kept">
          {list.map((w) => (
            <li key={w.id} data-gone={w.dropped > 0 || undefined}>
              <Thumb of={w.id} version={w.picture} />
              <span><b>{w.name}</b><small>{w.dropped ? "Deleted. It can come back for 30 days" : `Changed ${when(w.changed)}${w.path ? `, not yet in ${file(w.path)}` : ""}`}</small></span>
              {w.dropped > 0
                ? <Button size="sm" variant="secondary" onClick={() => act(async () => { await call("work_drop", { id: w.id, back: true }); look(); })}>Bring back</Button>
                : <><Button size="sm" variant="ghost" onClick={() => act(async () => { await call("work_drop", { id: w.id }); look(); })}>Delete</Button><Button size="sm" variant="secondary" disabled={locked} onClick={() => act(() => work.resume(w.id))}>Open</Button></>}
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}

/** What has to be asked or said about the project that is open. */
export function WorkDialogs({ work, locked, say }: { work: Work; locked: boolean; say: (t: string, bad?: boolean) => void }) {
  const { ask } = work, close = () => work.setAsk(null), act = (f: () => Promise<unknown>) => () => void f().catch((e) => { close(); say((e as Error).message, true); });
  if (!ask) return null;
  if (ask.kind === "unsaved") return <Unsaved work={work} locked={locked} say={say} />;
  if (ask.kind === "report") return <Report onClose={close} say={say} />;
  if (ask.kind === "conflict") return (
    <Dialog open onOpenChange={(o) => !o && close()} size="md" title={`${file(ask.path)} has changed`} description="Something else has written to this file since you opened it. Saving now would replace those changes with yours."
      footer={<><Button variant="ghost" onClick={close}>Cancel</Button><Button variant="secondary" onClick={act(() => work.save({ to: ask.path, over: true }))}>Replace it</Button><Button onClick={act(() => work.save({ as: true }))}>Save as another file</Button></>} />
  );
  if (ask.kind === "busy") return (
    <Dialog open onOpenChange={(o) => !o && close()} size="sm" title={`${ask.name} is already open`} description="Another Tessel has this file open. Open a copy here to look at it or to try something. Changes to the copy do not reach the file."
      footer={<><Button variant="secondary" onClick={close}>Cancel</Button><Button onClick={act(() => work.open(ask.path, "copy"))}>Open a copy</Button></>} />
  );
  if (ask.kind === "same" || ask.kind === "revert") return (
    <Dialog open onOpenChange={(o) => !o && close()} size="sm" title={ask.kind === "same" ? `${work.name} is already open` : "Go back to the saved file?"} description={`It has changes you have not saved. They stay in Versions if you go back to the file.`}
      footer={<><Button variant="secondary" onClick={act(async () => { const p = work.path; close(); if (p) await work.open(p, "saved"); })}>Go back to the file</Button><Button onClick={close}>Keep my changes</Button></>} />
  );
  return null;
}

/** Lines at the top of the view while something is wrong with where the work is kept. */
export function WorkBar({ work, say, onSave }: { work: Work; say: (t: string, bad?: boolean) => void; onSave: () => void }) {
  if (work.stuck) return (
    <div className="float rolled work-bar" role="alert"><i>{Icons.warn}</i><p><b>Your changes are not being kept.</b> {work.stuck.replace(/ The file that was there is unchanged\./, "")} Tessel tries again by itself.</p><Button size="sm" variant="secondary" onClick={onSave}>Save somewhere else</Button></div>
  );
  if (!work.outside || !work.path) return null;
  const name = file(work.path);
  return work.outside === "gone" ? (
    <div className="float rolled work-bar" role="status"><i>{Icons.warn}</i><p><b>{name} was moved or deleted.</b> Your work is still here.</p><Button size="sm" variant="ghost" onClick={() => void work.goOn()}>Not now</Button><Button size="sm" variant="secondary" onClick={onSave}>Save again</Button></div>
  ) : (
    <div className="float rolled work-bar" role="status"><i>{Icons.warn}</i><p><b>{name} was changed outside Tessel.</b> You have changes of your own here.</p><Button size="sm" variant="ghost" onClick={() => void work.goOn()}>Keep mine</Button><Button size="sm" variant="secondary" onClick={() => void work.open(work.path!, "saved").catch((e) => say((e as Error).message, true))}>Load the file</Button></div>
  );
}
