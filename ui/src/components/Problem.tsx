import { Component, useEffect, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { call, pickSave, reveal } from "@/lib/api";
import { Icons } from "./icons";
import "../work.css";

const text = (e: unknown) => (e instanceof Error ? `${e.name}: ${e.message}\n${(e.stack ?? "").split("\n").slice(0, 8).join("\n")}` : String(e));
let told = 0;
/** Written down on this computer only, for a report a person may choose to save. */
export const note = (what: string) => { if (told++ < 30) void call("work_trouble", { text: what.slice(0, 2000) }).catch(() => {}); };
export function listen() {
  addEventListener("error", (e) => note(text(e.error ?? e.message)));
  addEventListener("unhandledrejection", (e) => note(text(e.reason)));
}

/** Development only: #broken shows what a person sees when the window breaks. */
const Broken = () => { if (location.hash.includes("broken")) throw new Error("Broken for a check"); return null; };

/** A report to read, change and save. Nothing is sent. */
export function Report({ onClose, say }: { onClose: () => void; say?: (t: string, bad?: boolean, at?: string) => void }) {
  const [t, setT] = useState<string | null>(null), [said, setSaid] = useState("");
  useEffect(() => void call<string>("work_report").then(setT, (e) => setT(`The report could not be made: ${(e as Error).message}`)), []);
  const save = async () => {
    try {
      const to = await pickSave("Tessel report.txt");
      if (!to) return;
      await call("save", { path: to, kind: "text", text: t });
      if (say) { say("Saved the report. Send it yourself, if you want to.", false, to); onClose(); } else { setSaid("Saved."); void reveal(to); }
    } catch (e) { setSaid((e as Error).message); }
  };
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()} size="lg" title="Problem report" description="Tessel sends nothing anywhere. Read this, take out what you like, and save it to a file. Then it is yours to send."
      footer={<>{said && <span className="report-said" role="status">{said}</span>}<Button variant="secondary" onClick={onClose}>Close</Button><Button disabled={!t} onClick={() => void save()}>Save to a file</Button></>}>
      <textarea className="report" aria-label="The report" spellCheck={false} value={t ?? "Putting it together"} readOnly={t === null} onChange={(e) => setT(e.target.value)} />
      <p className="note report-note">It does not hold your model, your chats or your name.</p>
    </Dialog>
  );
}

/** Stands in for the window when something in it breaks, so that it is never just blank. */
export class Boundary extends Component<{ children: ReactNode }, { error: unknown; report: boolean }> {
  state = { error: null as unknown, report: false };
  static getDerivedStateFromError = (error: unknown) => ({ error });
  componentDidCatch(e: unknown) { note(text(e)); }
  render() {
    const { error, report } = this.state;
    if (error === null) return import.meta.env.DEV ? <>{this.props.children}<Broken /></> : this.props.children;
    const graphics = /webgl/i.test(String((error as Error)?.message));
    return (
      <div className="broken" data-tauri-drag-region>
        <EmptyState bare icon={Icons.warn} title={graphics ? "Tessel can't draw in 3D here" : "Something went wrong in the window"}
          text={graphics ? "This computer gave Tessel no 3D graphics (WebGL). Close other programs that draw a lot, restart the computer, or update its graphics driver." : "Your work is kept and will be here when the window loads again."}
          action={<><Button icon={Icons.refresh} onClick={() => location.reload()}>Load again</Button><Button variant="secondary" onClick={() => this.setState({ report: true })}>Problem report</Button></>} />
        {report && <Report onClose={() => this.setState({ report: false })} />}
      </div>
    );
  }
}
