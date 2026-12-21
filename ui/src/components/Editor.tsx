import { useMemo, useRef } from "react";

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
export function Editor({ value, onChange, line, readOnly }: { value: string; onChange: (v: string) => void; line: number | null; readOnly?: boolean }) {
  const back = useRef<HTMLDivElement>(null);
  const html = useMemo(() => paint(value), [value]);
  const lines = value.split("\n").length;
  return (
    <div className="editor">
      <div className="editor-back" ref={back} aria-hidden="true">
        <div className="editor-lines">
          {Array.from({ length: lines }, (_, i) => <span key={i} data-bad={line === i + 1 || undefined}>{i + 1}</span>)}
        </div>
        <pre dangerouslySetInnerHTML={{ __html: html }} />
      </div>
      <textarea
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
          if (e.key === "Escape") e.currentTarget.blur();
        }}
      />
    </div>
  );
}
