import "./board.css";
import { Component, useEffect, useState, type ComponentType, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { EmptyState } from "@/components/ui/empty-state";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { TextField } from "@/components/ui/text-field";
import { Tooltip } from "@/components/ui/tooltip";
import { Icons } from "@/components/icons";
import { call, keep, recall } from "@/lib/api";
import type { BoardWork } from "@/lib/useBoard";
import { called, rows, when } from "@/lib/versions";
import { fresh, whole } from "./design";
import { Fab } from "./fab/Fab";
import { Layout } from "./layout/Layout";
import { Schematic } from "./schematic/Schematic";
import { Scope } from "./scope/Scope";
import type { Design, PageProps } from "./types";

export type Page = "diagram" | "board" | "test" | "solid" | "make";
export const PAGES: { value: Page; label: string; hint: string }[] = [
  { value: "diagram", label: "Diagram", hint: "Parts, and what is joined to what" }, { value: "board", label: "Board", hint: "Where parts stand, and the copper" },
  { value: "test", label: "Test", hint: "Voltages and currents, worked out" }, { value: "solid", label: "3D", hint: "The finished board as a solid" }, { value: "make", label: "Make", hint: "Files for the board maker, and what to buy" },
];
/** The page is found when it is there, so that the rest works without it. */
const solid = Object.values(import.meta.glob<{ Physical?: ComponentType<PageProps> }>("./physical/Physical.tsx", { eager: true }))[0]?.Physical;
const SHOWN: Record<Page, ComponentType<PageProps> | undefined> = { diagram: Schematic, board: Layout, test: Scope, solid, make: Fab };
export const startPage = () => { const p = recall<Page>("board:page", "diagram"); return PAGES.some((x) => x.value === p) ? p : "diagram"; };

/** One page that fails must not take the others with it, nor the circuit. */
class Guard extends Component<{ children: ReactNode; name: string }, { why: string | null }> {
  state = { why: null as string | null };
  static getDerivedStateFromError = (e: unknown) => ({ why: e instanceof Error ? e.message : String(e) });
  render() {
    if (this.state.why === null) return this.props.children;
    return <Middle><EmptyState bare icon={Icons.warn} title={`${this.props.name} stopped working`} text={`Your circuit is safe, and the other pages still work. ${this.state.why}`} action={<Button size="sm" variant="secondary" onClick={() => this.setState({ why: null })}>Try again</Button>} /></Middle>;
  }
}
const Middle = ({ children }: { children: ReactNode }) => <div className="board-middle">{children}</div>;

export type Starter = { name: string; about: string };
/** The circuits to start from, which the core has as text. */
export const starters = () => call<Starter[]>("board", { area: "said", do: "starters", design: {} });
export const starter = async (name: string): Promise<Design> => whole(await call("board", { area: "said", do: "starter", name, design: {} }));

type Props = Omit<PageProps, "design" | "change" | "pick" | "setPick" | "locked"> & {
  b: BoardWork; page: Page; setPage: (p: Page) => void;
  /** Lines to the end of the model's script, which is then shown. */ add: (script: string, label: string) => void;
  onAsk: (() => void) | null; onGuide: () => void; onCopy: (t: string) => void;
};
export function Electronics({ b, page, setPage, onAsk, onGuide, onCopy, ...rest }: Props) {
  const [begun, setBegun] = useState(false), [name, setName] = useState<string | null>(null);
  const naming = () => { if (name !== null) void b.rename(b.tree.at, name).then(() => setName(null), (e) => rest.say((e as Error).message, true)); };
  useEffect(() => keep("board:page", page), [page]);
  const at = PAGES.find((p) => p.value === page)!, Page = SHOWN[page];
  const props = { ...rest, design: b.design, change: b.change, pick: b.pick, setPick: b.setPick, locked: b.looking };
  // The start and the notices bring no side panel, so they have its room too.
  const bare = !!b.why || (b.empty && !begun);
  const past = rows(b.tree).slice(0, 14);
  return (
    <section className="board" aria-label="Electronics" style={{ "--from": `${rest.inset.left}px`, "--to": `${bare ? 0 : rest.inset.right}px` } as React.CSSProperties}>
      <div className="board-page">
        {b.why ? (
          <Middle><EmptyState bare icon={Icons.warn} title="This circuit could not be read" text={`Nothing was changed: ${b.why}. The text stays in the project as it is, and saving keeps it. A newer Tessel, or an older version from the list above, may still open it.`}
            action={<><Button size="sm" variant="secondary" onClick={() => onCopy(b.text)}>Copy the text</Button><Button size="sm" variant="ghost" onClick={() => b.change(fresh(), "Started another circuit")}>Start another circuit</Button></>} /></Middle>
        ) : b.empty && !begun ? <Middle><Start onUse={async (name) => { try { b.change(await starter(name), `Started from ${name}`); } catch (e) { rest.say((e as Error).message, true); } }} onEmpty={() => setBegun(true)} onAsk={onAsk} onGuide={onGuide} /></Middle>
        : Page ? <Guard key={page} name={at.label}><Page {...props} /></Guard>
        : <Middle><EmptyState bare icon={Icons.cube} title="The board in 3D is not here yet" text="A later version of Tessel shows the finished board as a solid, to build a case around it." /></Middle>}
      </div>
      <div className="board-strip">
        <SegmentedControl aria-label="Electronics page" size="sm" value={page} onChange={setPage} options={PAGES.map(({ value, label, hint }) => ({ value, label, hint }))} />
        <DropdownMenu aria-label="Versions of the circuit" align="end" width={280}
          trigger={({ toggle, triggerProps }) => <Tooltip content="Versions of the circuit"><IconButton icon={Icons.table} label="Versions of the circuit" size="sm" {...triggerProps} onClick={toggle} /></Tooltip>}
          items={past.length ? [{ label: "Name this version", description: "One with a name is always kept", icon: Icons.pen, onSelect: () => setName(past.find((v) => v.id === b.tree.at)?.name ?? "") }, ...past.map((v, i) => ({ label: called(v), divider: i === 0, description: v.id === b.tree.at ? "Now" : when(v.at), type: "radio" as const, checked: v.id === b.tree.at, onSelect: () => b.go(v.id) }))] : [{ label: "Every change is kept here", description: "There is none yet", disabled: true }]} />
        <Tooltip content="A short guide"><IconButton icon={Icons.book} label="Guide to electronics" size="sm" onClick={onGuide} /></Tooltip>
      </div>
      <Dialog open={name !== null} onOpenChange={(o) => !o && setName(null)} size="sm" title="Name this version" footer={<><Button variant="secondary" onClick={() => setName(null)}>Cancel</Button><Button onClick={naming}>Save</Button></>}>
        <form className="form" onSubmit={(e) => { e.preventDefault(); naming(); }}><TextField label="Name" autoFocus maxLength={120} value={name ?? ""} onChange={(e) => setName(e.target.value)} /></form>
      </Dialog>
    </section>
  );
}

function Start({ onUse, onEmpty, onAsk, onGuide }: { onUse: (name: string) => Promise<void>; onEmpty: () => void; onAsk: (() => void) | null; onGuide: () => void }) {
  const [list, setList] = useState<Starter[]>([]), [busy, setBusy] = useState("");
  useEffect(() => { void starters().then(setList, () => {}); }, []);
  return (
    <div className="board-start">
      <h2>Start a circuit</h2>
      <p>Draw what is joined to what, lay it out on a board, try it, and get the files to have it made. It is saved with this project.</p>
      <ul>{list.map((s) => <li key={s.name}><button disabled={!!busy} onClick={() => { setBusy(s.name); void onUse(s.name).finally(() => setBusy("")); }}><b>{s.name}</b><span>{s.about}</span></button></li>)}</ul>
      <div className="row"><Button size="sm" variant="secondary" onClick={onEmpty}>Start empty</Button>{onAsk && <Button size="sm" variant="ghost" icon={Icons.spark} onClick={onAsk}>Describe it to the agent</Button>}<Button size="sm" variant="ghost" onClick={onGuide}>Read the guide</Button></div>
    </div>
  );
}
