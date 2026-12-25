/** What agents write, taken apart: just the Markdown they use, never HTML. */
export type Block =
  | { kind: "p" | "h" | "quote"; text: string }
  | { kind: "list"; start: number | null; items: { text: string; deep: number }[] }
  | { kind: "code"; lang: string; text: string }
  | { kind: "table"; head: string[]; rows: string[][] }
  | { kind: "line" };
export type Bit = { kind: "text" | "b" | "i" | "code"; text: string } | { kind: "link"; text: string; url: string } | /** A place on the model or a size, which only Tessel can follow. */ { kind: "place"; text: string; url: string };

const cells = (l: string) => l.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
const RULE = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

export function blocks(text: string): Block[] {
  const out: Block[] = [], lines = text.replace(/\r/g, "").split("\n");
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i], fence = l.match(/^\s*(`{3,}|~{3,})\s*([\w+-]*)/);
    if (fence) {
      const body: string[] = [];
      // One that is still being written runs to the end.
      while (++i < lines.length && !lines[i].trim().startsWith(fence[1])) body.push(lines[i]);
      out.push({ kind: "code", lang: fence[2], text: body.join("\n") });
      continue;
    }
    if (!l.trim()) continue;
    if (l.includes("|") && lines[i + 1]?.includes("-") && lines[i + 1].includes("|") && RULE.test(lines[i + 1])) {
      const head = cells(l), rows: string[][] = [];
      for (i++; lines[i + 1]?.includes("|"); ) rows.push(cells(lines[++i]));
      out.push({ kind: "table", head, rows: rows.map((r) => head.map((_, k) => r[k] ?? "")) });
      continue;
    }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(l)) { out.push({ kind: "line" }); continue; }
    const head = l.match(/^\s*#{1,6}\s+(.*)/), quote = l.match(/^\s*>\s?(.*)/), item = l.match(/^(\s*)(?:[-*•]|(\d+)[.)])\s+(.*)/);
    if (head) { out.push({ kind: "h", text: head[1].replace(/\s#+$/, "") }); continue; }
    if (quote) { out.push({ kind: "quote", text: quote[1] }); continue; }
    if (item) {
      const deep = Math.min(2, Math.floor(item[1].length / 2)), start = item[2] ? +item[2] : null, last = out.at(-1);
      // Points under a numbered step belong to that step's list.
      if (last?.kind === "list" && ((last.start === null) === (start === null) || deep > 0)) last.items.push({ text: item[3], deep });
      else out.push({ kind: "list", start, items: [{ text: item[3], deep: 0 }] });
      continue;
    }
    const last = out.at(-1);
    if (last?.kind === "list" && /^\s{2,}/.test(l) && lines[i - 1]?.trim()) last.items.at(-1)!.text += ` ${l.trim()}`;
    else out.push({ kind: "p", text: l.trim() });
  }
  return out;
}

const BITS = /(`[^`]+`)|(\*\*[^*]+\*\*)|\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s<>"]+)|((?<![\w*])\*[^*\s](?:[^*]*[^*\s])?\*(?![\w*]))|\[([^\]]+)\]\(((?:place|size):[^)\n]+)\)/g;
export function bits(text: string): Bit[] {
  const out: Bit[] = [];
  let at = 0;
  const plain = (t: string) => { if (t) out.push({ kind: "text", text: t }); };
  for (const m of text.matchAll(BITS)) {
    let len = m[0].length;
    plain(text.slice(at, m.index));
    if (m[1]) out.push({ kind: "code", text: m[1].slice(1, -1) });
    else if (m[2]) out.push({ kind: "b", text: m[2].slice(2, -2) });
    else if (m[4]) out.push({ kind: "link", text: m[3], url: m[4] });
    else if (m[8]) out.push({ kind: "place", text: m[7], url: m[8] });
    else if (m[5]) {
      // The full stop after an address is the sentence's.
      const url = m[5].replace(/[.,;:!?)*]+$/, "");
      len = url.length;
      out.push({ kind: "link", text: url.replace(/^https?:\/\/(www\.)?/, ""), url });
    } else out.push({ kind: "i", text: m[6].slice(1, -1) });
    at = m.index + len;
  }
  plain(text.slice(at));
  return out;
}
