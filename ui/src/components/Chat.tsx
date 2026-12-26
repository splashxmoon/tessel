import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { TextArea } from "@/components/ui/text-area";
import { ThinkingLoader } from "@/components/ui/thinking-loader";
import { ToolCallCard } from "@/components/ui/tool-call-card";
import { Tooltip } from "@/components/ui/tooltip";
import type { Account, Attached, ChatItem, Poll, Prefs, Skill } from "@/lib/api";
import { MOST } from "@/lib/attach";
import { ChatBar, ChatStrips } from "./Chats";
import { Files, FileView } from "./Files";
import { cap } from "./DesignPanel";
import { LevelPick } from "./Suggest";
import { choices } from "@/lib/pointing";
import type { Level } from "@/lib/suggest";
import { Icons } from "./icons";
import { Mine, Words } from "./Words";

/** Starts that fit any time. What is open adds its own. */
const IDEAS = [
  "A milled 6061 pillow block for a 6202 bearing, H7 seat, two M6 cap screws",
  "A NEMA 17 motor mount bent from 2 mm steel sheet, with slotted holes for belt tension",
];
const DRAWINGS = [
  "Draw a flange: 100 mm across, a 40 mm bore and six 9 mm bolt holes, with dimensions",
  "Draw a floor plan of a 4 by 3 m room with a door and a window",
];
const CIRCUITS = [
  "A night light: an LED that comes on when it gets dark, from two AA cells",
  "A 5 V to 3.3 V supply for 300 mA, with a power light, on a board 30 by 20 mm",
];
const EFFORTS = [["", "Model default", "What the model does by itself."], ["low", "Low", "Quick, for small changes."], ["medium", "Medium", "Everyday parts."], ["high", "High", "Parts that fit together."], ["xhigh", "Extra high", "Mechanisms and assemblies. Plans slowly; checks at High."], ["max", "Max", "Slowest, and uses the most. Checks at High."]];

/** A picture for each thing the agent does. */
const STEPS: Record<string, ReactNode> = { Build: Icons.cube, Draw: Icons.pen, Airflow: Icons.wind, "Fast air": Icons.wind, Motion: Icons.turn, Engine: Icons.around, Stress: Icons.bed, Heat: Icons.sun, Vibration: Icons.pulse, Folding: Icons.fold, Inspect: Icons.eye, Download: Icons.save, Files: Icons.save, "Search the web": Icons.search, "Read a page": Icons.globe, "Use a skill": Icons.book };

/** Something worth asking for next: a few words, and the whole request. */
export type Idea = { label: string; ask: string };

/** Waiting for the agent to be free, and the chat it was written in. */
export type Queued = { chat: string; text: string; files: Attached[]; /** What was chosen when it was written: exact, and in a few words. */ about: { tell: string; label: string } | null };

type Props = {
  items: ChatItem[];
  chat: Poll["chat"] | null;
  accounts: Account[] | null;
  prefs: Prefs;
  setPrefs: (p: Partial<Prefs>) => void;
  /** Working on a drawing rather than a model. */
  flat: boolean; /** Working on a circuit. */ wired?: boolean;
  draft: string;
  setDraft: (s: string) => void;
  onAsk: (text: string, files?: Attached[]) => void;
  /** Chosen for the next message, and how many are still being read. */
  files: Attached[];
  setFiles: (f: Attached[]) => void;
  adding: number;
  /** What is chosen in the view, which goes along with a message. */
  about: string | null; onForget: () => void;
  /** How much the agent does, and what is chosen as a message is sent. */
  level: Level; onLevel: (l: Level) => void; chosen: () => Queued["about"];
  /** The suggestion and the hints, over the message box. */
  beside: ReactNode;
  onAttach: (l: File[]) => void;
  onShot: () => void;
  skills: Skill[];
  onStop: () => void;
  onAccounts: () => void;
  /** Sent while the agent works: it goes out when the agent is done. */
  queued: Queued[];
  setQueued: (q: Queued[]) => void;
  /** The model on screen, and a way to put back the one a chat had. */
  script: string;
  onModel: (src: string, title: string) => void;
  /** Another chat is on show now. */
  onTurn: () => Promise<void>;
  say: (t: string, bad?: boolean) => void;
  /** Next things worth asking for. */
  ideas: Idea[];
  onCopy: (t: string) => void;
  onHide: () => void;
};

export function Chat({ items, chat, accounts, prefs, setPrefs, flat, wired = false, draft, setDraft, onAsk, files, setFiles, adding, about, onForget, level, onLevel, chosen, beside, onAttach, onShot, skills, onStop, onAccounts, queued: waiting, setQueued, script, onModel, onTurn, say, ideas, onCopy, onHide }: Props) {
  const box = useRef<HTMLDivElement>(null), inner = useRef<HTMLDivElement>(null), top = useRef(0);
  // Follow what is written, until the person scrolls up to read.
  const [stick, setStickState] = useState(true), held = useRef(true);
  const setStick = (on: boolean) => { held.current = on; setStickState(on); };
  const below = () => { const b = box.current!; return b.scrollHeight - b.scrollTop - b.clientHeight; };
  useLayoutEffect(() => {
    const b = box.current!, follow = () => { if (held.current) b.scrollTop = b.scrollHeight; };
    const ro = new ResizeObserver(follow);
    ro.observe(b); ro.observe(inner.current!);
    return () => ro.disconnect();
  }, []);
  const id = chat?.id ?? "";
  // The agent is at work here, or in a chat that is not on show.
  const busy = !!chat?.running && chat.work?.id === id, elsewhere = !!chat?.running && !busy;
  const queued = waiting.find((q) => q.chat === id);
  const others = waiting.filter((q) => q.chat !== id);
  const account = accounts?.find((a) => a.id === prefs.account);
  const ready = !!account?.ready;
  useEffect(() => setStick(true), [id]);
  useLayoutEffect(() => { if (stick) box.current!.scrollTop = box.current!.scrollHeight; }, [stick, id]);
  const pick = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState<Attached | null>(null);
  const some = !!draft.trim() || files.length > 0;
  const send = () => {
    if (!some || !ready || adding) return;
    const text = draft.trim() || "Use what I attached.";
    if (busy || elsewhere) setQueued([...others, { chat: id, text: queued ? `${queued.text}\n${text}` : text, files: [...(queued?.files ?? []), ...files], about: join(queued?.about ?? null, chosen()) }]); else onAsk(text, files);
    setDraft(""); setFiles([]); setStick(true);
  };
  /** A message added to one that waits keeps what both spoke of. */
  const join = (a: Queued["about"], b: Queued["about"]) => (a && b && a.tell !== b.tell ? { tell: `${a.tell}; ${b.tell}`, label: `${a.label} and ${b.label}` } : b ?? a);
  /** Into the box, before anything already written there. */
  const put = (text: string, l: Attached[] = []) => {
    setDraft([text, draft.trim()].filter(Boolean).join("\n"));
    if (l.length) setFiles([...l, ...files.filter((f) => !l.some((n) => n.id === f.id))].slice(0, MOST));
    requestAnimationFrame(() => { const a = document.getElementById("ask") as HTMLTextAreaElement | null; a?.focus(); a?.setSelectionRange(text.length, text.length); });
  };
  const mine = items.filter((i) => i.who === "You").map((i) => i.text!), back = useRef(-1);
  const code = chat?.live?.script ?? chat?.sketching ?? "", tail = busy && chat?.kind ? code.trimEnd().split("\n").slice(-6) : [];
  const lines = code.trimEnd().split("\n").length;
  const last = items.at(-1), asked = items.findLast((i) => i.who === "You");
  const answers = !chat?.running && ready && last?.who === "Designer" ? choices(last.text ?? "") : [];
  const claude = account?.tool !== "codex";
  const models = account?.models ?? [], picked = models.find((m) => m.id === prefs.model);
  return (
    <section className="panel chat" aria-label="Design with an agent">
      <header className="panel-head" data-tauri-drag-region="deep">
        <DropdownMenu
          aria-label="Agent account"
          title="Work with"
          width={290}
          trigger={({ toggle, triggerProps }) => (
            <button className="who" {...triggerProps} onClick={toggle}>
              <span className="dot" data-on={ready || undefined} />
              <span>{accounts === null ? "Looking for your accounts" : account?.label ?? "Connect Claude"}</span>
              <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round"><path d="m3 4.500 3 3 3-3" /></svg>
            </button>
          )}
          items={[
            ...(accounts ?? []).map((a) => ({
              label: a.label, description: a.detail, checked: a.id === prefs.account, type: "radio" as const, disabled: !a.ready,
              onSelect: () => setPrefs({ account: a.id, model: "" }),
            })),
            { label: "Model", description: picked?.label ?? "Account default", divider: true, submenu: [
              { label: "Account default", description: claude ? "What your plan uses by itself." : "What Codex uses by itself.", type: "radio" as const, checked: !picked, onSelect: () => setPrefs({ model: "" }) },
              ...models.map((m) => ({ label: m.label, description: m.about, type: "radio" as const, checked: picked?.id === m.id,
                // A level the new model cannot take goes back to its own.
                onSelect: () => setPrefs({ model: m.id, ...(prefs.effort && !m.efforts.includes(prefs.effort) ? { effort: "" } : {}) }) })),
            ] },
            { label: "Effort", description: EFFORTS.find(([v]) => v === prefs.effort)?.[1], submenu: EFFORTS.filter(([v]) => !v || !picked || picked.efforts.includes(v)).map(([v, l, description]) => ({ label: l, description, type: "radio" as const, checked: prefs.effort === v, onSelect: () => setPrefs({ effort: v }) })) },
            { label: "Second agent reviews", description: "Fresh eyes check the design. Uses more of your plan.", type: "checkbox" as const, checked: prefs.review, keepOpen: true, divider: true, onSelect: () => setPrefs({ review: !prefs.review }) },
            { label: "Look things up online", description: "Search, read pages and fetch files such as a logo.", type: "checkbox" as const, checked: prefs.web, keepOpen: true, onSelect: () => setPrefs({ web: !prefs.web }) },
            ...(skills.length ? [{
              label: "Skills", icon: Icons.book, submenu: [{
                label: "All skills", type: "checkbox" as const, keepOpen: true, checked: !skills.some((s) => prefs.skillsOff.includes(s.name)),
                onSelect: () => setPrefs({ skillsOff: skills.some((s) => prefs.skillsOff.includes(s.name)) ? [] : skills.map((s) => s.name) }),
              }, ...skills.map((s, i) => ({
                divider: !i,
                label: s.name, type: "checkbox" as const, keepOpen: true, checked: !prefs.skillsOff.includes(s.name),
                onSelect: () => setPrefs({ skillsOff: prefs.skillsOff.includes(s.name) ? prefs.skillsOff.filter((n) => n !== s.name) : [...prefs.skillsOff, s.name] }),
              }))],
            }] : []),
            { label: "Accounts and sign-in", divider: true, icon: Icons.person, onSelect: onAccounts },
          ]}
        />
        <span className="head-end">
          <Tooltip content="Hide this panel" shortcut="⌘B"><IconButton icon={Icons.left} label="Hide this panel" size="sm" onClick={onHide} /></Tooltip>
        </span>
      </header>
      {chat && <ChatBar chat={chat} empty={!items.length} locked={chat.running} onTurn={onTurn} onModel={onModel} say={say} onGone={(gone) => setQueued(waiting.filter((q) => q.chat !== gone))} />}
      {chat && <ChatStrips chat={chat} count={items.length} script={script} onTurn={onTurn} onModel={onModel} say={say} />}
      <div className="chat-log" ref={box} role="log" aria-live="polite" aria-label="Messages" tabIndex={0}
        onWheel={(e) => { if (e.deltaY < 0 && box.current!.scrollTop > 0) setStick(false); }}
        onScroll={() => {
          const now = box.current!.scrollTop, up = now < top.current;
          top.current = now;
          if (below() < 4) { if (!up) setStick(true); } else if (up) setStick(false);
        }}
        onClick={(e) => {
          // What the person opens stays where it is.
          if (!(e.target as HTMLElement).closest(".ui-tcl button, .say-more")) return;
          held.current = false;
          setTimeout(() => { if (box.current) setStick(below() < 4); }, 400);
        }}>
        <div className="chat-in" ref={inner}>
        {!items.length && (
          <div className="chat-empty">
            <h2>{wired ? "What should it do?" : flat ? "What should we draw?" : "What should we make?"}</h2>
            <p>{wired ? "Describe a circuit: what it does, what feeds it, how big the board may be. The agent chooses the parts, joins them, lays out the board and checks it. For mains voltage or charging batteries, have a qualified person check the result." : flat ? "Describe a drawing. The agent draws it with the same commands you use, on its own layers, and one undo takes it back." : "Describe a part or an assembly. The agent models it for the way it is made, measures what you asked for, checks fits and tests airflow when it matters. Export STEP for your other CAD tools, or print it."} It starts from what you have open.</p>
            {(wired ? CIRCUITS : flat ? DRAWINGS : IDEAS).map((t) => <button key={t} onClick={() => put(t)}>{t}</button>)}
            {ideas.map((t) => <button key={t.label} title={t.ask} onClick={() => put(t.ask)}>{t.label}</button>)}
          </div>
        )}
        {items.map((m, i) =>
          m.kind === "step" ? (
            <ToolCallCard key={i} name={m.name!} icon={STEPS[m.name!] ?? Icons.spark} summary={m.summary} status={m.state!} args={m.input} result={m.output} error={m.error} startedAt={m.at} duration={m.took} openOnError={false} maxCodeHeight={260} />
          ) : m.kind === "note" ? <p key={i} className="say-stopped">{m.text}</p> : m.kind === "error" ? (
            /^Stopped\.?$/.test(m.text!) ? <p key={i} className="say-stopped">You stopped the agent.</p>
              : <div key={i} className="say say-error" role="alert"><p>{m.text}</p>{m === last && !chat?.running && asked && ready && <Button size="sm" variant="secondary" icon={Icons.refresh} onClick={() => onAsk(asked.text!, asked.files ?? [])}>Try again</Button>}</div>
          ) : (
            <div key={i} className={`say say-${m.who}`}>
              {m.who === "Reviewer" && <span className="say-who">Reviewer</span>}
              {!!m.files?.length && <Files files={m.files} onOpen={setOpen} />}
              {m.who === "You" ? <Mine text={m.text!} /> : <Words text={m.text!} />}
              {m.about && <small className="say-about">{Icons.pointer}{cap(m.about)}</small>}
              <span className="say-tools">
                <button aria-label="Copy message" title="Copy" onClick={() => onCopy(m.text!)}>{Icons.copy}</button>
                {m.who === "You" && <button aria-label="Write this again" title="Edit and send again" onClick={() => put(m.text!, m.files ?? [])}>{Icons.pen}</button>}
              </span>
            </div>
          ))}
        {busy && chat!.typing && <div className="say say-live" aria-live="off"><Words text={chat!.typing} /></div>}
        {tail.length > 0 && (
          <div className="writing" aria-hidden="true">
            <header><b>{chat!.kind === "draft" ? "Drawing" : chat!.kind === "circuit" ? "Writing the circuit" : "Writing the model"}</b><span>{lines} {lines === 1 ? "line" : "lines"}</span></header>
            <pre>{tail.map((l, i) => <span key={i}>{l || " "}{"\n"}</span>)}</pre>
          </div>
        )}
        {busy && !tail.length && <div className="working"><ThinkingLoader phases={[chat!.status || "Working"]} phase={0} variant="plain" size="sm" />{chat!.clock && <span className="working-clock">{chat!.clock}</span>}</div>}
        </div>
      </div>
      <footer className="chat-foot">
        {!stick && items.length > 0 && <button className="to-end" onClick={() => { setStick(true); box.current?.focus({ preventScroll: true }); }}>{Icons.down}Latest</button>}
        {queued && <div className="queued"><span><b>Next:</b> {queued.text}{queued.files.length > 0 && ` (${queued.files.length} attached)`}</span><button className="link" onClick={() => { put(queued.text, queued.files); setQueued(others); }}>Edit</button><IconButton icon={Icons.close} label="Do not send it" size="sm" onClick={() => setQueued(others)} /></div>}
        {answers.length > 0 && !some && <div className="ideas" role="group" aria-label="Answers">{answers.map((t) => <button key={t} onClick={() => onAsk(t)}>{t}</button>)}</div>}
        {beside}
        {!answers.length && !busy && !elsewhere && !some && last?.who === "Designer" && ideas.length > 0 && <div className="ideas" role="group" aria-label="Ideas for next">{ideas.map((t) => <button key={t.label} title={t.ask} onClick={() => put(t.ask)}>{t.label}</button>)}</div>}
        {accounts && !ready ? (
          <div className="connect">
            <p>Use the Claude or ChatGPT plan you already have. No API key needed.</p>
            <Button onClick={onAccounts} icon={Icons.spark}>Connect Claude</Button>
          </div>
        ) : (
          <div className="composer">
            {about && <p className="about"><span>{Icons.pointer}</span><b>{cap(about)}</b><small>is chosen, and goes along</small><button type="button" aria-label="Leave it out" onClick={onForget}>{Icons.close}</button></p>}
            <Files files={files} adding={adding} onOpen={setOpen} onRemove={(id) => setFiles(files.filter((f) => f.id !== id))} />
            <TextArea id="ask" aria-label="Message to the agent" placeholder={busy ? "Add something for when it is done" : elsewhere ? "Write here. It goes out when the agent is free" : wired ? "Describe a circuit or a change" : flat ? "Describe a drawing or a change" : "Describe a part or a change"} value={draft} minRows={2} maxRows={9}
              onChange={(e) => { back.current = -1; setDraft(e.target.value); }}
              onPaste={(e) => { const l = [...e.clipboardData.files]; if (l.length && !e.clipboardData.getData("text/plain")) { e.preventDefault(); onAttach(l); } }}
              onKeyDown={(e) => {
                // Up brings back what was asked before.
                if ((e.key === "ArrowUp" || e.key === "ArrowDown") && (!draft || back.current >= 0) && mine.length) {
                  e.preventDefault();
                  back.current = Math.max(-1, Math.min(mine.length - 1, back.current + (e.key === "ArrowUp" ? 1 : -1)));
                  setDraft(back.current < 0 ? "" : mine[mine.length - 1 - back.current]);
                } if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); } }} />
            <input ref={pick} type="file" multiple hidden aria-label="Files for the agent" onChange={(e) => { onAttach([...e.target.files!]); e.target.value = ""; }} />
            <div className="composer-bar">
              <Tooltip content="Attach photos, sketches, PDFs, STL or text"><IconButton icon={Icons.clip} label="Attach files" size="sm" disabled={files.length + adding >= MOST} onClick={() => pick.current?.click()} /></Tooltip>
              <Tooltip content="Attach what you see now"><IconButton icon={Icons.camera} label="Attach a picture of this view" size="sm" disabled={files.length + adding >= MOST} onClick={onShot} /></Tooltip>
              <LevelPick level={level} onLevel={onLevel} flat={flat} wired={wired} />
              <span />
              {busy && <Tooltip content="Stop the agent"><IconButton icon={Icons.stop} label="Stop the agent" variant={some ? "secondary" : "primary"} onClick={onStop} /></Tooltip>}
              {(!busy || some) && <IconButton icon={Icons.send} label={busy || elsewhere ? "Send when it is done" : "Send"} variant="primary" disabled={!some || !ready || adding > 0} onClick={send} />}
            </div>
          </div>
        )}
        <FileView file={open} onClose={() => setOpen(null)} />
      </footer>
    </section>
  );
}
