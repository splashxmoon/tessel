import { useEffect, useState } from "react";
import { Dialog } from "@/components/ui/dialog";
import { Spinner } from "@/components/ui/spinner";
import type { Attached } from "@/lib/api";
import { picture, words } from "@/lib/attach";
import { Icons } from "./icons";

/** What came or goes with a message. */
export function Files({ files, adding = 0, onOpen, onRemove }: { files: Attached[]; adding?: number; onOpen: (f: Attached) => void; onRemove?: (id: string) => void }) {
  if (!files.length && !adding) return null;
  return (
    <ul className="files" aria-label="Attached files">
      {files.map((f) => (
        <li key={f.id} data-picture={!!f.thumb || undefined}>
          <button className="file" title={f.about ? `${f.name}\n${f.about}` : f.name} aria-label={f.kind === "pdf" ? f.name : `Look at ${f.name}`} disabled={f.kind === "pdf"} onClick={() => onOpen(f)}>
            {f.thumb ? <img src={f.thumb} alt="" /> : <>{Icons.file}<span>{f.name}</span></>}
          </button>
          {onRemove && <button className="file-off" aria-label={`Remove ${f.name}`} onClick={() => onRemove(f.id)}>{Icons.close}</button>}
        </li>
      ))}
      {Array.from({ length: adding }, (_, i) => <li key={i} className="file-wait" aria-label="Adding a file" />)}
    </ul>
  );
}

/** One file, large. */
export function FileView({ file, onClose }: { file: Attached | null; onClose: () => void }) {
  const [is, setIs] = useState<{ url?: string; text?: string; bad?: string }>({});
  useEffect(() => {
    if (!file) return;
    let url = "", gone = false;
    setIs({});
    (file.kind === "text" ? words(file.id).then((text) => ({ text: text.slice(0, 200_000) })) : picture(file.id).then((u) => { url = u; return { url: u }; }))
      .then((x) => { if (gone) URL.revokeObjectURL(url); else setIs(x); }, (e) => { if (!gone) setIs({ bad: (e as Error).message }); });
    return () => { gone = true; if (url) URL.revokeObjectURL(url); };
  }, [file]);
  return (
    <Dialog open={!!file} onOpenChange={(o) => { if (!o) onClose(); }} title={file?.name ?? ""} description={file?.about || undefined} size="lg">
      <div className="file-view">
        {is.url && <img src={is.url} alt={file?.name ?? ""} />}
        {is.text !== undefined && <pre>{is.text}</pre>}
        {is.bad && <p className="note bad" role="alert">{is.bad}</p>}
        {!is.url && is.text === undefined && !is.bad && <Spinner />}
      </div>
    </Dialog>
  );
}
