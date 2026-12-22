import { memo, useEffect, useRef, useState, type ReactNode } from "react";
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
import { Icons } from "./icons";

const IDEAS = [
  "A desk hook that clamps to a 25 mm table edge and holds a headset",
  "A drip-free funnel with a 12 mm spout and air channels",
  "Make this 20% lighter without losing strength where it matters",
  "Lower the drag of this shape and prove it in the wind tunnel",
];
const DRAWINGS = [
  "Draw a flange: 100 mm across, a 40 mm bore and six 9 mm bolt holes, with dimensions",
  "Draw a floor plan of a 4 by 3 m room with a door and a window",
  "Check this drawing for missing dimensions and add them",
];
const EFFORTS = [["", "Model default", "What the model does by itself."], ["low", "Low", "Quick, for small changes."], ["medium", "Medium", "Everyday parts."], ["high", "High", "Parts that fit together."], ["xhigh", "Extra high", "Mechanisms and assemblies."], ["max", "Max", "Slowest, and uses the most."]];

/** Just enough formatting for what agents write. */
const Words = memo(function Words({ text }: { text: string }) {
  const inline = (s: string): ReactNode[] =>
    s.split(/(\*\*[^*]+\*\*|`[^`]+`)/).map((p, i) =>
      p.startsWith("**") && p.length > 4 ? <strong key={i}>{p.slice(2, -2)}</strong> : p.startsWith("`") && p.length > 2 ? <code key={i}>{p.slice(1, -1)}</code> : p);
  const blocks: ReactNode[] = [];
  let list: string[] = [];
  const flush = () => { if (list.length) blocks.push(<ul key={blocks.length}>{list.map((l, i) => <li key={i}>{inline(l)}</li>)}</ul>); list = []; };
  for (const l of text.split("\n")) {
    const m = l.match(/^\s*(?:[-*]|\d+\.)\s+(.*)/);
    if (m) list.push(m[1]);
    else { flush(); if (l.trim()) blocks.push(<p key={blocks.length}>{inline(l.replace(/^#+\s*/, ""))}</p>); }
  }
  flush();
  return <>{blocks}</>;
});

/** Waiting for the agent to be free, and the chat it was written in. */
export type Queued = { chat: string; text: string; files: Attached[] };

type Props = {
  items: ChatItem[];
  chat: Poll["chat"] | null;
  accounts: Account[] | null;
  prefs: Prefs;
  setPrefs: (p: Partial<Prefs>) => void;
  /** Working on a drawing rather than a model. */
  flat: boolean;
  draft: string;
  setDraft: (s: string) => void;
  onAsk: (text: string, files?: Attached[]) => void;
  /** Chosen for the next message, and how many are still being read. */
  files: Attached[];
  setFiles: (f: Attached[]) => void;
  adding: number;
  /** What is chosen in the view, which goes along with a message. */
  about: string | null; onForget: () => void;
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
  ideas: string[];
  onCopy: (t: string) => void;
  onHide: () => void;
};

export function Chat({ items, chat, accounts, prefs, setPrefs, flat, draft, setDraft, onAsk, files, setFiles, adding, about, onForget, onAttach, onShot, skills, onStop, onAccounts, queued: waiting, setQueued, script, onModel, onTurn, say, ideas, onCopy, onHide }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [stick, setStick] = useState(true);
  const id = chat?.id ?? "";
  // The agent is at work here, or in a chat that is not on show.
  const busy = !!chat?.running && chat.work?.id === id, elsewhere = !!chat?.running && !busy;
  const queued = waiting.find((q) => q.chat === id);
  const others = waiting.filter((q) => q.chat !== id);
  const account = accounts?.find((a) => a.id === prefs.account);
  const ready = !!account?.ready;
  useEffect(() => setStick(true), [id]);
  useEffect(() => { if (stick && box.current) box.current.scrollTop = box.current.scrollHeight; }, [items, chat?.status, chat?.typing, chat?.live?.row, chat?.sketching, stick]);
  const pick = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState<Attached | null>(null);
  const some = !!draft.trim() || files.length > 0;
  const send = () => {
    if (!some || !ready || adding) return;
    const text = draft.trim() || "Use what I attached.";
    if (busy || elsewhere) setQueued([...others, { chat: id, text: queued ? `${queued.text}\n${text}` : text, files: [...(queued?.files ?? []), ...files] }]); else onAsk(text, files);
    setDraft(""); setFiles([]); setStick(true);
  };
  const again = (text: string, l: Attached[]) => { setDraft(text); setFiles(l); document.getElementById("ask")?.focus(); };
  const mine = items.filter((i) => i.who === "You").map((i) => i.text!), back = useRef(-1);
  const code = chat?.live?.script ?? chat?.sketching ?? "", tail = busy && chat?.kind ? code.trimEnd().split("\n").slice(-6) : [];
  const last = items.at(-1);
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
      <div className="chat-log" ref={box} role="log" aria-live="polite"
        onScroll={(e) => { const b = e.currentTarget; setStick(b.scrollHeight - b.scrollTop - b.clientHeight < 40); }}>
        {!items.length && (
          <div className="chat-empty">
            <h2>{flat ? "What should we draw?" : "What should we make?"}</h2>
            <p>{flat ? "Describe a drawing. The agent draws it with the same commands you use, on its own layers, and one undo takes it back." : "Describe a part. The agent models it, looks at the result, checks that it prints and tests airflow when it matters."} It starts from what you have open.</p>
            {(flat ? DRAWINGS : IDEAS).map((t) => <button key={t} onClick={() => setDraft(t)}>{t}</button>)}
          </div>
        )}
        {items.map((m, i) =>
          m.kind === "step" ? (
            <ToolCallCard key={i} name={m.name!} summary={m.summary} status={m.state!} args={m.input} result={m.output} error={m.error} startedAt={m.at} duration={m.took} openOnError={false} maxCodeHeight={260} />
          ) : m.kind === "error" ? (
            <div key={i} className="say say-error" role="alert">{m.text}</div>
          ) : (
            <div key={i} className={`say say-${m.who}`}>
              {m.who === "Reviewer" && <span className="say-who">Reviewer</span>}
              {!!m.files?.length && <Files files={m.files} onOpen={setOpen} />}
              <Words text={m.text!} />
              <span className="say-tools">
                <button aria-label="Copy message" title="Copy" onClick={() => onCopy(m.text!)}>{Icons.copy}</button>
                {m.who === "You" && <button aria-label="Write this again" title="Edit and send again" onClick={() => again(m.text!, m.files ?? [])}>{Icons.pen}</button>}
              </span>
            </div>
          ))}
        {busy && chat!.typing && <div className="say say-live"><Words text={chat!.typing} /></div>}
        {tail.length > 0 && (
          <div className="writing" aria-hidden="true">
            <header><b>{chat!.kind === "draft" ? "Drawing" : "Writing the model"}</b><span>{code.split("\n").length} lines</span></header>
            <pre>{tail.map((l, i) => <span key={i}>{l || " "}{"\n"}</span>)}</pre>
          </div>
        )}
        {busy && !tail.length && <ThinkingLoader phases={[chat!.status || "Working"]} phase={0} variant="plain" size="sm" />}
      </div>
      <footer className="chat-foot">
        {!stick && items.length > 0 && <button className="to-end" onClick={() => { setStick(true); }}>{Icons.down}Latest</button>}
        {queued && <div className="queued"><span><b>Next:</b> {queued.text}{queued.files.length > 0 && ` (${queued.files.length} attached)`}</span><button className="link" onClick={() => { again(queued.text, queued.files); setQueued(others); }}>Edit</button></div>}
        {!busy && !elsewhere && !some && last?.who === "Designer" && ideas.length > 0 && <div className="ideas">{ideas.map((t) => <button key={t} onClick={() => onAsk(t)}>{t}</button>)}</div>}
        {accounts && !ready ? (
          <div className="connect">
            <p>Use the Claude or ChatGPT plan you already have. No API key needed.</p>
            <Button onClick={onAccounts} icon={Icons.spark}>Connect Claude</Button>
          </div>
        ) : (
          <div className="composer">
            {about && <p className="about"><span>{Icons.pointer}</span><b>{cap(about)}</b><small>is chosen, and goes along</small><button type="button" aria-label="Leave it out" onClick={onForget}>{Icons.close}</button></p>}
            <Files files={files} adding={adding} onOpen={setOpen} onRemove={(id) => setFiles(files.filter((f) => f.id !== id))} />
            <TextArea id="ask" aria-label="Message to the agent" placeholder={busy ? "Add something for when it is done" : elsewhere ? "Write here. It goes out when the agent is free" : flat ? "Describe a drawing or a change" : "Describe a part or a change"} value={draft} minRows={2} maxRows={9}
              onChange={(e) => { back.current = -1; setDraft(e.target.value); }}
              onPaste={(e) => { const l = [...e.clipboardData.files]; if (l.length && !e.clipboardData.getData("text/plain")) { e.preventDefault(); onAttach(l); } }}
              onKeyDown={(e) => {
                // Up brings back what was asked before.
                if ((e.key === "ArrowUp" || e.key === "ArrowDown") && (!draft || back.current >= 0) && mine.length) {
                  e.preventDefault();
                  back.current = Math.min(mine.length - 1, back.current + (e.key === "ArrowUp" ? 1 : -1));
                  setDraft(back.current < 0 ? "" : mine[mine.length - 1 - back.current]);
                } if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); } }} />
            <input ref={pick} type="file" multiple hidden aria-label="Files for the agent" onChange={(e) => { onAttach([...e.target.files!]); e.target.value = ""; }} />
            <div className="composer-bar">
              <Tooltip content="Attach photos, sketches, PDFs, STL or text"><IconButton icon={Icons.clip} label="Attach files" size="sm" disabled={files.length + adding >= MOST} onClick={() => pick.current?.click()} /></Tooltip>
              <Tooltip content="Attach what you see now"><IconButton icon={Icons.camera} label="Attach a picture of this view" size="sm" disabled={files.length + adding >= MOST} onClick={onShot} /></Tooltip>
              <span />
              {busy && !some
                ? <IconButton icon={Icons.stop} label="Stop the agent" variant="primary" onClick={onStop} />
                : <IconButton icon={Icons.send} label={busy || elsewhere ? "Send when it is done" : "Send"} variant="primary" disabled={!some || !ready || adding > 0} onClick={send} />}
            </div>
          </div>
        )}
        <FileView file={open} onClose={() => setOpen(null)} />
      </footer>
    </section>
  );
}
