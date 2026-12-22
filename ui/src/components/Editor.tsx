import { useEffect, useMemo, useRef } from "react";

const TOKENS = /(\/\/[^\n]*)|("(?:[^"\\\n]|\\.)*"?)|\b(let|fn|for|in|if|else|while|return|const|true|false)\b|\b(\d+(?:\.\d+)?)\b|\b([a-z_]\w*)(?=\s*\()/g;
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");

function paint(src: string) {
  let out = "", at = 0;
  for (const m of src.matchAll(TOKENS)) {
    const kind = m[1] ? "c" : m[2] ? "s" : m[3] ? "k" : m[4] ? "n" : "f";
    out += esc(src.slice(at, m.index)) + `<b class="${kind}">${esc(m[0])}</b>`;
    at = m.index + m[0].length;
  }
  return out + esc(src.slice(at)) + "\n";
}

/** A small script editor: colours behind a plain text box. */
export function Editor({ value, onChange, line, readOnly, follow }: { value: string; onChange: (v: string) => void; line: number | null; readOnly?: boolean; /** The line an agent is on: kept in view. */ follow?: number | null }) {
  const back = useRef<HTMLDivElement>(null);
  const html = useMemo(() => paint(value), [value]);
  const box = useRef<HTMLTextAreaElement>(null);
  const lines = value.split("\n").length;
  const to = follow ?? line;
  useEffect(() => {
    const b = box.current;
    if (!b || !to) return;
    const y = (to - 1) * 19 + 10;
    if (y < b.scrollTop + 40 || y > b.scrollTop + b.clientHeight - 60) b.scrollTo({ top: y - b.clientHeight * 0.6, behavior: follow ? "auto" : "smooth" });
  }, [to, follow]);
  return (
    <div className="editor">
      <div className="editor-back" ref={back} aria-hidden="true">
        {to ? <i className="editor-now" data-bad={!follow || undefined} style={{ top: (to - 1) * 19 + 10 }} /> : null}
        <div className="editor-lines">
          {Array.from({ length: lines }, (_, i) => <span key={i} data-bad={line === i + 1 || undefined}>{i + 1}</span>)}
        </div>
        <pre dangerouslySetInnerHTML={{ __html: html }} />
      </div>
      <textarea
        ref={box}
        aria-label="Model script"
        value={value}
        readOnly={readOnly}
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        wrap="off"
        onChange={(e) => onChange(e.target.value)}
        onScroll={(e) => { back.current!.style.transform = `translate(${-e.currentTarget.scrollLeft}px, ${-e.currentTarget.scrollTop}px)`; }}
        onKeyDown={(e) => {
          if (e.key === "Tab" && !e.shiftKey) {
            e.preventDefault();
            // Keeps the browser's own undo history.
            document.execCommand("insertText", false, "    ");
          }
          const b = e.currentTarget, at = b.selectionStart, from = b.value.lastIndexOf("\n", at - 1) + 1;
          if (e.key === "Enter" && !e.metaKey && !e.nativeEvent.isComposing) {
            // The next line starts where this one does, one step in after a brace.
            const row = b.value.slice(from, at), pad = row.match(/^\s*/)![0] + (/[{([]\s*$/.test(row) ? "    " : "");
            if (pad) { e.preventDefault(); document.execCommand("insertText", false, `\n${pad}`); }
          }
          if (e.key === "/" && (e.metaKey || e.ctrlKey) && !readOnly) {
            e.preventDefault();
            const end = b.value.indexOf("\n", b.selectionEnd), last = end < 0 ? b.value.length : end;
            const rows = b.value.slice(from, last).split("\n"), off = rows.every((r) => !r.trim() || /^\s*\/\//.test(r));
            b.setSelectionRange(from, last);
            document.execCommand("insertText", false, rows.map((r) => (off ? r.replace(/^(\s*)\/\/ ?/, "$1") : r.trim() ? `// ${r}` : r)).join("\n"));
          }
          if (e.key === "Escape") e.currentTarget.blur();
        }}
      />
    </div>
  );
}
