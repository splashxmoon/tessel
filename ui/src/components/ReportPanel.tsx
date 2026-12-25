import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Spinner } from "@/components/ui/spinner";
import { TextArea } from "@/components/ui/text-area";
import { TextField } from "@/components/ui/text-field";
import { call, keep, pickSave, recall } from "@/lib/api";
import type { Goal } from "@/lib/goals";
import "../results.css";
import { Notice } from "./SimParts";

type Props = {
  open: boolean; onClose: () => void;
  name: string; script: string; material: string; inches: boolean;
  goals: Goal[]; checking: boolean; onCheck: () => void;
  say: (t: string, bad?: boolean, at?: string) => void;
};
const text = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Everything known of the design as pages to send: looked at here, saved as a PDF or a web page. */
export function ReportPanel({ open, onClose, name, script, material, inches, goals, checking, onCheck, say }: Props) {
  const [title, setTitle] = useState(""), [by, setBy] = useState(() => recall("report:by", "")), [to, setTo] = useState(""), [notes, setNotes] = useState("");
  const [page, setPage] = useState<{ html: string; lost: boolean } | null>(null), [error, setError] = useState<string | null>(null), [busy, setBusy] = useState(false);
  const old = goals.filter((g) => g.state === "stale" || g.state === "unchecked").length;
  useEffect(() => { if (open) { setTitle(name === "Untitled" ? "" : name); setPage(null); setError(null); } }, [open]); // eslint-disable-line react-hooks/exhaustive-deps
  // Letter where inches are used, A4 everywhere else.
  const ask = { script, material, paper: { title, by, to, notes, when: new Date().toLocaleDateString("en", { day: "numeric", month: "long", year: "numeric" }), letter: inches, inches } }, key = JSON.stringify(ask);
  useEffect(() => {
    if (!open || checking) return;
    let off = false;
    const t = setTimeout(() => void call<{ html: string; lost: boolean }>("report_page", ask).then((p) => { if (!off) { setPage(p); setError(null); } }, (e) => { if (!off) setError(text(e)); }), page ? 350 : 0);
    return () => { off = true; clearTimeout(t); };
  }, [open, checking, key, goals]); // eslint-disable-line react-hooks/exhaustive-deps
  const save = async (kind: "pdf" | "html") => {
    setBusy(true);
    try {
      const path = await pickSave(`${(title.trim() || "design").replace(/[/\\:]/g, "-")} report.${kind}`);
      if (path) { await call("report_save", { ...ask, kind, path }); keep("report:by", by); say(`Saved ${path.split("/").pop()}`, false, path); onClose(); }
    } catch (e) { setError(text(e)); } finally { setBusy(false); }
  };
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Report" width={860} description="What the design is, whether it meets its goals, every test and how it was done, and all it takes to run it again."
      footer={<><Button variant="secondary" disabled={busy || checking || !page} onClick={() => void save("html")}>Save as a web page</Button><Button disabled={busy || checking || !page} onClick={() => void save("pdf")}>Save as PDF</Button></>}>
      <div className="report">
        <div className="report-form">
          <TextField label="Title" placeholder="Design report" value={title} onChange={(e) => setTitle(e.target.value)} />
          <TextField label="For" optional value={to} onChange={(e) => setTo(e.target.value)} />
          <TextField label="By" optional value={by} onChange={(e) => setBy(e.target.value)} />
          <div className="wide"><TextArea label="A few words of your own" optional minRows={2} value={notes} onChange={(e) => setNotes(e.target.value)} /></div>
        </div>
        {checking ? <p className="looking" role="status"><Spinner />Checking the goals. The report follows when they are done.</p>
          : old > 0 && <Notice level="warn" action={<button className="link" onClick={onCheck}>Check them now</button>}>{old === 1 ? "One goal has" : `${old} goals have`} not been checked on this version, and the report says so.</Notice>}
        {page?.lost && <Notice level="warn">Some letters are not in the fonts of the PDF and show as "?". The web page has them all.</Notice>}
        {error && <Notice level="bad">{error}</Notice>}
        {page ? <Page html={page.html} /> : !error && !checking && <p className="looking" role="status"><Spinner />Putting it together</p>}
      </div>
    </Dialog>
  );
}

/** The page as it will be saved, kept apart from the styles of this window. */
function Page({ html }: { html: string }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = host.current!, root = el.shadowRoot ?? el.attachShadow({ mode: "open" }), doc = new DOMParser().parseFromString(html, "text/html");
    // Its links save files, which only the saved page can do.
    doc.querySelector(".files")?.remove();
    root.replaceChildren(...[doc.querySelector("style"), doc.querySelector(".page")].flatMap((n) => (n ? [document.adoptNode(n)] : [])));
  }, [html]);
  return <div className="report-page" tabIndex={0} role="region" aria-label="The report"><div ref={host} /></div>;
}
