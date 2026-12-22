import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Popover } from "@/components/ui/popover";
import { Spinner } from "@/components/ui/spinner";
import { TextField } from "@/components/ui/text-field";
import { Tooltip } from "@/components/ui/tooltip";
import { call, type Attached, type ChatHead, type ChatList, type Poll } from "@/lib/api";
import { Icons } from "./icons";

type Now = Poll["chat"];
type Shared = { chat: Now; onTurn: () => Promise<void>; onModel: (src: string, title: string) => void; say: (t: string, bad?: boolean) => void };

/** What is written but not sent stays with the chat it was written in. */
export function useDrafts(id: string, draft: string, setDraft: (s: string) => void, files: Attached[], setFiles: (f: Attached[]) => void) {
  const kept = useRef(new Map<string, { text: string; files: Attached[] }>()), at = useRef(id);
  useEffect(() => {
    if (id === at.current) return;
    if (at.current) {
      kept.current.set(at.current, { text: draft, files });
      const k = kept.current.get(id);
      setDraft(k?.text ?? "");
      setFiles(k?.files ?? []);
    }
    at.current = id;
  }, [id]); // eslint-disable-line
  /** A message that will not go out after all, back in its own box. */
  const back = (q: { chat: string; text: string; files: Attached[] }) => {
    const has = q.chat === id ? { text: draft, files } : kept.current.get(q.chat);
    const all = { text: [q.text, has?.text].filter(Boolean).join("\n"), files: [...q.files, ...(has?.files ?? [])] };
    if (q.chat === id) { setDraft(all.text); setFiles(all.files); } else kept.current.set(q.chat, all);
  };
  return { back };
}

const days = (t: number) => { const d = new Date(t); return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()) / 864e5; };
function group(t: number) {
  const ago = days(Date.now()) - days(t), d = new Date(t);
  if (ago < 1) return "Today";
  if (ago < 2) return "Yesterday";
  if (ago < 7) return "Last 7 days";
  return d.toLocaleDateString(undefined, { month: "long", ...(d.getFullYear() !== new Date().getFullYear() && { year: "numeric" }) });
}
const when = (t: number) => {
  const ago = days(Date.now()) - days(t), d = new Date(t);
  return ago < 2 ? d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" }) : ago < 7 ? d.toLocaleDateString(undefined, { weekday: "short" }) : d.toLocaleDateString(undefined, { day: "numeric", month: "short" });
};

/** The chat on show, the way to the others, and a new one. */
export function ChatBar({ chat, empty, locked, onTurn, onModel, onGone, say }: Shared & { empty: boolean; locked: boolean; onGone: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const [list, setList] = useState<ChatList | null>(null);
  const [find, setFind] = useState("");
  const [bin, setBin] = useState(false);
  const [naming, setNaming] = useState<string | null>(null);
  const [gone, setGone] = useState<ChatHead | null>(null);
  const rows = useRef<HTMLDivElement>(null), asked = useRef(0), quit = useRef(false);

  const attempt = async (f: () => Promise<unknown>) => { try { await f(); } catch (e) { say((e as Error).message, true); } };
  const read = useCallback(async (words: string) => {
    const n = ++asked.current, l = await call<ChatList>("chats", { find: words });
    if (n === asked.current) setList(l);
  }, []);
  const show = () => attempt(async () => {
    if (open) return setOpen(false);
    setFind(""); setBin(false); setNaming(null); setGone(null);
    await read("");
    setOpen(true);
  });
  // The list keeps up with an agent that starts or finishes while it is open.
  useEffect(() => { if (open) void read(find).catch(() => {}); }, [chat.work?.id, chat.news?.id]); // eslint-disable-line

  const turn = (id: string) => attempt(async () => {
    setOpen(false);
    if (id !== chat.id) await call("chat_open", { id });
    await onTurn();
  });
  const fresh = () => attempt(async () => { setOpen(false); await call("chat_new"); await onTurn(); document.getElementById("ask")?.focus(); });
  const model = (c: ChatHead) => attempt(async () => { const src = await call<string>("chat_model", { id: c.id }); setOpen(false); onModel(src, c.title); });
  /** The focus goes to a row once the list is drawn again. */
  const focus = (id?: string) => setTimeout(() => ((id && rows.current?.querySelector<HTMLElement>(`[data-row="${id}"]`)) || rows.current?.querySelector<HTMLElement>("[data-row]") || rows.current)?.focus());
  const rename = (c: ChatHead, title: string | null) => attempt(async () => {
    setNaming(null);
    if (title !== null && title.trim() !== c.title) { await call("chat_rename", { id: c.id, title }); await read(find); await onTurn(); }
  });
  const remove = (c: ChatHead) => attempt(async () => {
    const at = list!.chats.indexOf(c), next = list!.chats[at + 1] ?? list!.chats[at - 1];
    await call("chat_delete", { id: c.id });
    onGone(c.id);
    setGone(c);
    await read(find);
    focus(next?.id);
    await onTurn();
  });
  const restore = (c: ChatHead) => attempt(async () => {
    await call("chat_restore", { id: c.id });
    setGone(null);
    await read(find);
    if (list && list.deleted.length <= 1) setBin(false);
    focus(c.id);
  });

  const keys = (e: KeyboardEvent<HTMLDivElement>) => {
    const all = [...(rows.current?.querySelectorAll<HTMLElement>("[data-row]") ?? [])], el = e.target as HTMLElement, at = all.indexOf(el);
    const go = (i: number) => { e.preventDefault(); all[Math.max(0, Math.min(all.length - 1, i))]?.focus(); };
    if (at < 0 && !el.matches("[data-find]")) return;
    if (e.key === "ArrowDown") return go(at + 1);
    if (e.key === "ArrowUp" && at === 0) { const f = rows.current?.parentElement?.querySelector<HTMLElement>("[data-find]"); if (f) { e.preventDefault(); f.focus(); } return; }
    if (e.key === "ArrowUp" && at > 0) return go(at - 1);
    if (at < 0) { if (e.key === "Enter") all[0]?.click(); return; }
    if (e.key === "Home") return go(0);
    if (e.key === "End") return go(all.length - 1);
    const c = !bin && list?.chats.find((x) => x.id === el.dataset.row);
    if (!c) return;
    if (e.key === "F2") { e.preventDefault(); setNaming(c.id); }
    if ((e.key === "Backspace" || e.key === "Delete") && c.id !== chat.work?.id) { e.preventDefault(); void remove(c); }
  };

  const shown = (bin ? list?.deleted : list?.chats) ?? [];
  let day = "";
  return (
    <div className="chat-bar">
      <span className="chat-past">
        <Tooltip content="Past chats">
          <button id="past-chats" className="chat-title" aria-label={`${chat.title}. Past chats`} aria-haspopup="dialog" aria-expanded={open} onClick={show}>
            <span>{chat.title}</span>
            <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" aria-hidden="true"><path d="m3 4.500 3 3 3-3" /></svg>
          </button>
        </Tooltip>
        <Popover open={open} width={332} className="chats" aria-label={bin ? "Deleted chats" : "Past chats"}
          onClose={() => {
            // Escape while naming gives up the name, not the list.
            if (naming && window.event?.type === "keydown") { const id = naming; quit.current = true; setNaming(null); focus(id); } else setOpen(false);
          }}>
          <div className="chats-in" onKeyDown={keys}>
            {bin ? (
              <div className="chats-top"><IconButton icon={Icons.undo} label="Back to past chats" size="sm" onClick={() => { setBin(false); focus(); }} /><p>Deleted chats<small>Each is kept for 30 days</small></p></div>
            ) : (list?.total ?? 0) > 6 && (
              <TextField data-find="" aria-label="Find a chat" placeholder="Find a chat" prefix={Icons.search} size="sm" value={find} onChange={(e) => { setFind(e.target.value); void read(e.target.value).catch(() => {}); }} />
            )}
            <div className="chats-list" ref={rows} tabIndex={-1}>
              {!shown.length && <p className="chats-none">{bin ? "Nothing deleted." : find ? `No chat says "${find}".` : "Chats you start show up here."}</p>}
              {shown.map((c) => {
                const g = group(bin ? c.deleted : c.used), head = g !== day && <h3>{g}</h3>;
                day = g;
                const works = chat.work?.id === c.id;
                return (
                  <div key={c.id}>
                    {head}
                    {naming === c.id ? (
                      <input className="chats-name" aria-label="Name of the chat" defaultValue={c.title} maxLength={80} autoFocus onFocus={(e) => { quit.current = false; e.target.select(); }}
                        onBlur={(e) => { if (!quit.current) void rename(c, e.target.value); }}
                        onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); quit.current = true; void rename(c, e.currentTarget.value).then(() => focus(c.id)); } }} />
                    ) : (
                      <div className="chats-row" data-here={(!bin && c.id === chat.id) || undefined}>
                        <button data-row={c.id} aria-current={(!bin && c.id === chat.id) || undefined} aria-label={bin ? `Bring back ${c.title}` : undefined} onClick={() => (bin ? restore(c) : turn(c.id))}>
                          <span className="chats-line"><b>{c.title}</b>{works ? <Spinner size={12} label="The agent is working here" /> : c.news ? <i className="chat-dot" role="img" aria-label="New answer" /> : <time>{when(bin ? c.deleted : c.used)}</time>}</span>
                          <span className="chats-say">{works ? "The agent is working here" : c.preview}</span>
                        </button>
                        {bin ? <button className="link" tabIndex={-1} aria-hidden="true" onClick={() => restore(c)}>Bring back</button> : (
                          <DropdownMenu aria-label={`More for ${c.title}`} align="end" width={210}
                            trigger={({ toggle, triggerProps }) => <IconButton icon={Icons.more} label={`More for ${c.title}`} size="sm" {...triggerProps} onClick={toggle} />}
                            items={[
                              { label: "Rename", icon: Icons.pen, shortcut: "F2", onSelect: () => setNaming(c.id) },
                              { label: "Bring back its model", icon: Icons.cube, disabled: locked || !c.model, onSelect: () => void model(c) },
                              { label: "Delete", icon: Icons.trash, shortcut: "⌫", danger: true, divider: true, disabled: works, onSelect: () => void remove(c) },
                            ]} />
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
            {!bin && (gone || !!list?.deleted.length || !!list?.broken) && (
              <footer className="chats-foot">
                {gone ? <p role="status"><span>Deleted "{gone.title}"</span><button className="link" onClick={() => restore(gone)}>Undo</button></p>
                  : !!list?.deleted.length && <button onClick={() => { setBin(true); setFind(""); void read("").catch(() => {}); focus(); }}>{Icons.trash}Deleted chats<span>{list.deleted.length}</span></button>}
                {!!list?.broken && <p>{list.broken === 1 ? "1 chat file" : `${list.broken} chat files`} could not be read. Nothing was removed.</p>}
              </footer>
            )}
          </div>
        </Popover>
      </span>
      <Tooltip content="New chat"><IconButton icon={Icons.plus} label="New chat" size="sm" disabled={empty} onClick={fresh} /></Tooltip>
    </div>
  );
}

/** One line under the bar: where the agent is, or a model to go back to. */
export function ChatStrips({ chat, count, script, onTurn, onModel, say }: Shared & { count: number; script: string }) {
  // The model this chat had, from when it was opened until it is used again.
  const [was, setWas] = useState<{ id: string; count: number; script: string } | null>(null);
  const first = useRef(chat.id);
  useEffect(() => {
    setWas(null);
    if (first.current === chat.id) return;
    first.current = "";
    if (!count) return;
    let on = true;
    void call<string>("chat_model", { id: chat.id }).then((s) => { if (on) setWas({ id: chat.id, count, script: s }); }).catch(() => {});
    return () => { on = false; };
  }, [chat.id]); // eslint-disable-line
  const go = async (id: string) => { try { await call("chat_open", { id }); await onTurn(); } catch (e) { say((e as Error).message, true); } };
  const away = chat.work && chat.work.id !== chat.id ? chat.work : null;
  if (away) return <div className="chat-strip" role="status"><Spinner size={12} aria-hidden="true" /><p>Working in <b>{away.title}</b></p><button className="link" onClick={() => go(away.id)}>Open</button></div>;
  if (chat.news && !chat.running) return <div className="chat-strip" role="status"><i className="chat-dot" /><p>Finished in <b>{chat.news.title}</b></p><button className="link" onClick={() => go(chat.news!.id)}>Open</button></div>;
  if (was && was.id === chat.id && was.count === count && !chat.running && was.script.trim() && was.script.trim() !== script.trim())
    return <div className="chat-strip"><p>This chat had another model.</p><button className="link" onClick={() => onModel(was.script, chat.title)}>Bring it back</button></div>;
  return null;
}
