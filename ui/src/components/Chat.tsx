import { memo, useEffect, useRef, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { TextArea } from "@/components/ui/text-area";
import { ThinkingLoader } from "@/components/ui/thinking-loader";
import { ToolCallCard } from "@/components/ui/tool-call-card";
import { Tooltip } from "@/components/ui/tooltip";
import type { Account, ChatItem, Poll, Prefs } from "@/lib/api";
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
const MODELS = [["", "Account default"], ["fable", "Fable"], ["opus", "Opus"], ["sonnet", "Sonnet"], ["haiku", "Haiku"]];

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
  onAsk: (text: string) => void;
  onStop: () => void;
  onClear: () => void;
  onAccounts: () => void;
  /** Sent while the agent works: it goes out when the agent is done. */
  queued: string | null;
  setQueued: (t: string | null) => void;
  /** Next things worth asking for. */
  ideas: string[];
  onCopy: (t: string) => void;
  onHide: () => void;
};

export function Chat({ items, chat, accounts, prefs, setPrefs, flat, draft, setDraft, onAsk, onStop, onClear, onAccounts, queued, setQueued, ideas, onCopy, onHide }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [stick, setStick] = useState(true);
  const busy = !!chat?.running;
  const account = accounts?.find((a) => a.id === prefs.account);
  const ready = !!account?.ready;
  useEffect(() => { if (stick && box.current) box.current.scrollTop = box.current.scrollHeight; }, [items, chat?.status, chat?.typing, chat?.live?.row, chat?.sketching, stick]);
  const send = () => { const t = draft.trim(); if (t && ready) { if (busy) setQueued(queued ? `${queued}\n${t}` : t); else onAsk(t); setDraft(""); setStick(true); } };
  const mine = items.filter((i) => i.who === "You").map((i) => i.text!), back = useRef(-1);
  const code = chat?.live?.script ?? chat?.sketching ?? "", tail = busy && chat?.kind ? code.trimEnd().split("\n").slice(-6) : [];
  const last = items.at(-1);
  const claude = account?.tool !== "codex";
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
            ...(claude ? [{ label: "Model", divider: true, submenu: MODELS.map(([v, l]) => ({ label: l, type: "radio" as const, checked: prefs.model === v, onSelect: () => setPrefs({ model: v }) })) }] : []),
            { label: "Second agent reviews", description: "Fresh eyes check the design. Uses more of your plan.", type: "checkbox" as const, checked: prefs.review, keepOpen: true, divider: !claude, onSelect: () => setPrefs({ review: !prefs.review }) },
            { label: "Accounts and sign-in", divider: true, icon: Icons.person, onSelect: onAccounts },
          ]}
        />
        <span className="head-end">
          <Tooltip content="Clear chat"><IconButton icon={Icons.trash} label="Clear chat" size="sm" onClick={onClear} disabled={busy || !items.length} /></Tooltip>
          <Tooltip content="Hide this panel" shortcut="⌘B"><IconButton icon={Icons.left} label="Hide this panel" size="sm" onClick={onHide} /></Tooltip>
        </span>
      </header>
      <div className="chat-log" ref={box} role="log" aria-live="polite"
        onScroll={(e) => { const b = e.currentTarget; setStick(b.scrollHeight - b.scrollTop - b.clientHeight < 40); }}>
        {!items.length && (
          <div className="chat-empty">
            <h2>{flat ? "What should we draw?" : "What should we make?"}</h2>
            <p>{flat ? "Describe a drawing. The agent draws it with the same commands you use, on its own layers, and one undo takes it back." : "Describe a part. The agent models it, looks at the result, checks that it prints and tests airflow when it matters."}</p>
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
              <Words text={m.text!} />
              <span className="say-tools">
                <button aria-label="Copy message" title="Copy" onClick={() => onCopy(m.text!)}>{Icons.copy}</button>
                {m.who === "You" && <button aria-label="Write this again" title="Edit and send again" onClick={() => { setDraft(m.text!); document.getElementById("ask")?.focus(); }}>{Icons.pen}</button>}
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
        {queued && <div className="queued"><span><b>Next:</b> {queued}</span><button className="link" onClick={() => { setDraft(queued); setQueued(null); }}>Edit</button></div>}
        {!busy && !draft && last?.who === "Designer" && ideas.length > 0 && <div className="ideas">{ideas.map((t) => <button key={t} onClick={() => onAsk(t)}>{t}</button>)}</div>}
        {accounts && !ready ? (
          <div className="connect">
            <p>Use the Claude or ChatGPT plan you already have. No API key needed.</p>
            <Button onClick={onAccounts} icon={Icons.spark}>Connect Claude</Button>
          </div>
        ) : (
          <div className="composer">
            <TextArea id="ask" aria-label="Message to the agent" placeholder={busy ? "Add something for when it is done" : flat ? "Describe a drawing or a change" : "Describe a part or a change"} value={draft} minRows={2} maxRows={9}
              onChange={(e) => { back.current = -1; setDraft(e.target.value); }}
              onKeyDown={(e) => {
                // Up brings back what was asked before.
                if ((e.key === "ArrowUp" || e.key === "ArrowDown") && (!draft || back.current >= 0) && mine.length) {
                  e.preventDefault();
                  back.current = Math.min(mine.length - 1, back.current + (e.key === "ArrowUp" ? 1 : -1));
                  setDraft(back.current < 0 ? "" : mine[mine.length - 1 - back.current]);
                } if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); } }} />
            <div className="composer-send">
              {busy && !draft.trim()
                ? <IconButton icon={Icons.stop} label="Stop the agent" variant="primary" onClick={onStop} />
                : <IconButton icon={Icons.send} label={busy ? "Send when it is done" : "Send"} variant="primary" disabled={!draft.trim() || !ready} onClick={send} />}
            </div>
          </div>
        )}
      </footer>
    </section>
  );
}
