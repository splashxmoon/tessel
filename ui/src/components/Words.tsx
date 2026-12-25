import { createContext, Fragment, memo, useContext, useState } from "react";
import { CodeBlock } from "@/components/ui/code-block";
import { openUrl } from "@/lib/api";
import { bits, blocks } from "@/lib/words";

/** Lights up what an agent points at. */
export const Point = createContext<(url: string) => void>(() => {});
function Spot({ text, url }: { text: string; url: string }) {
  const point = useContext(Point);
  return <button type="button" className="say-place" title="Show this on the model" onClick={() => point(url)}>{text}</button>;
}

const Line = ({ text }: { text: string }) => bits(text).map((b, i) =>
  b.kind === "b" ? <strong key={i}>{b.text}</strong> : b.kind === "i" ? <em key={i}>{b.text}</em> : b.kind === "code" ? <code key={i}>{b.text}</code>
    : b.kind === "place" ? <Spot key={i} text={b.text} url={b.url} />
    : b.kind === "link" ? <a key={i} href={b.url} title={b.url} onClick={(e) => { e.preventDefault(); void openUrl(b.url); }}>{b.text}</a> : <Fragment key={i}>{b.text}</Fragment>);

/** Just enough formatting for what agents write. */
export const Words = memo(function Words({ text }: { text: string }) {
  return blocks(text).map((b, i) => {
    switch (b.kind) {
      case "code": return <CodeBlock key={i} code={b.text} language={b.lang || undefined} filename={/^(rhai|tessel)$/.test(b.lang) ? "Script" : undefined} maxHeight={300} />;
      case "table": return <div key={i} className="say-table" tabIndex={0} role="group" aria-label="Table"><table><thead><tr>{b.head.map((c, k) => <th key={k}><Line text={c} /></th>)}</tr></thead><tbody>{b.rows.map((r, n) => <tr key={n}>{r.map((c, k) => <td key={k}><Line text={c} /></td>)}</tr>)}</tbody></table></div>;
      case "list": {
        const items = b.items.map((x, k) => <li key={k} data-deep={x.deep || undefined}><Line text={x.text} /></li>);
        return b.start === null ? <ul key={i}>{items}</ul> : <ol key={i} start={b.start}>{items}</ol>;
      }
      case "h": return <h3 key={i}><Line text={b.text} /></h3>;
      case "quote": return <blockquote key={i}><Line text={b.text} /></blockquote>;
      case "line": return <hr key={i} />;
      default: return <p key={i}><Line text={b.text} /></p>;
    }
  });
});

/** What the person wrote, as they wrote it. A long one is folded. */
export function Mine({ text }: { text: string }) {
  const [all, setAll] = useState(false), long = text.length > 420 || text.split("\n").length > 9;
  return <>
    <p className="say-mine" data-folded={(long && !all) || undefined}>{text}</p>
    {long && <button className="link say-more" aria-expanded={all} onClick={() => setAll(!all)}>{all ? "Show less" : "Show all"}</button>}
  </>;
}
