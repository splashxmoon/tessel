/** Geometric tolerances: what may be written in a feature control frame, and why some of it makes no sense.
 *  The rules follow ASME Y14.5-2018 and ISO 1101 in our own words. */
export type Rules = "asme" | "iso";
type Kind = { sign: string; name: string; also: string[]; /** Whether it refers to datums. */ datum: "never" | "may" | "must"; /** The zone can be round. */ round: "never" | "may" | "must"; /** Material modifiers make sense. */ mmc: boolean; /** So do they on its datums. */ datumMmc: boolean; form?: boolean; /** The gdt font letter other CAD programs use. */ font: string };
export const KINDS: Record<string, Kind> = {
  straightness: { sign: "⏤", name: "straightness", also: ["straight", "stra"], datum: "never", round: "may", mmc: true, datumMmc: false, form: true, font: "u" },
  flatness: { sign: "⏥", name: "flatness", also: ["flat"], datum: "never", round: "never", mmc: true, datumMmc: false, form: true, font: "c" },
  circularity: { sign: "○", name: "circularity", also: ["roundness", "circ"], datum: "never", round: "never", mmc: false, datumMmc: false, form: true, font: "e" },
  cylindricity: { sign: "⌭", name: "cylindricity", also: ["cyl"], datum: "never", round: "never", mmc: false, datumMmc: false, form: true, font: "g" },
  line: { sign: "⌒", name: "profile of a line", also: ["line profile", "profile line", "profline"], datum: "may", round: "never", mmc: false, datumMmc: true, font: "k" },
  surface: { sign: "⌓", name: "profile of a surface", also: ["surface profile", "profile surface", "profile"], datum: "may", round: "never", mmc: false, datumMmc: true, font: "d" },
  angularity: { sign: "∠", name: "angularity", also: ["angle", "ang"], datum: "must", round: "may", mmc: true, datumMmc: true, font: "a" },
  perpendicularity: { sign: "⟂", name: "perpendicularity", also: ["perpendicular", "squareness", "perp"], datum: "must", round: "may", mmc: true, datumMmc: true, font: "b" },
  parallelism: { sign: "∥", name: "parallelism", also: ["parallel", "para"], datum: "must", round: "may", mmc: true, datumMmc: true, font: "f" },
  position: { sign: "⌖", name: "position", also: ["true position", "pos"], datum: "must", round: "may", mmc: true, datumMmc: true, font: "j" },
  concentricity: { sign: "◎", name: "concentricity", also: ["coaxiality", "conc"], datum: "must", round: "must", mmc: false, datumMmc: false, font: "r" },
  symmetry: { sign: "⌯", name: "symmetry", also: ["sym"], datum: "must", round: "never", mmc: false, datumMmc: false, font: "i" },
  runout: { sign: "↗", name: "circular runout", also: ["runout", "run-out", "circular run-out"], datum: "must", round: "never", mmc: false, datumMmc: false, font: "h" },
  totalrunout: { sign: "⌰", name: "total runout", also: ["total run-out", "totalrunout"], datum: "must", round: "never", mmc: false, datumMmc: false, font: "t" },
};
const MODS: Record<string, string> = { M: "Ⓜ", L: "Ⓛ", F: "Ⓕ", P: "Ⓟ", T: "Ⓣ", U: "Ⓤ", S: "Ⓢ", E: "Ⓔ", R: "Ⓡ" }, UNMOD = Object.fromEntries(Object.entries(MODS).map(([k, v]) => [v, k]));
/** One row of a frame. Modifiers are capital letters; `more` is a number after P or U. */
export type Row = { kind: string; round: "" | "⌀" | "S⌀"; tol: number; said: string; mods: { m: string; more?: string }[]; /** Zones held together, as ISO writes it. */ cz: boolean; datums: { of: string; mods: string[] }[] };

const letters = (s: string): { rest: string; mods: { m: string; more?: string }[] } => { const mods: { m: string; more?: string }[] = []; const rest = s.replace(/\(([MLFPTUSER])\)\s*(\d*\.?\d+)?/gi, (_, m: string, n?: string) => { mods.push({ m: m.toUpperCase(), ...(n && /[PU]/i.test(m) ? { more: n } : {}) }); return n && !/[PU]/i.test(m) ? ` ${n}` : " "; }); return { rest: rest.trim(), mods }; };
/** Reads "position ⌀0.1 (M) A B(M) C", with words or symbols, and bars or spaces between. */
export function readRow(text: string): Row {
  const plain = text.replace(/[ⓂⓁⒻⓅⓉⓊⓈⒺⓇ]/g, (c) => `(${UNMOD[c]})`).replace(/\|/g, " ").replace(/\s+/g, " ").trim(), low = plain.toLowerCase();
  let kind = "", used = 0;
  for (const [k, x] of Object.entries(KINDS)) for (const w of [x.sign, k, x.name, ...x.also]) if (low.startsWith(w) && w.length > used && !/[a-z]/.test(/[a-z]$/.test(w) ? (low[w.length] ?? "") : "")) { kind = k; used = w.length; }
  if (!kind) throw new Error(`Start with what is controlled: ${Object.values(KINDS).map((k) => k.name).join(", ")}.`);
  const after = plain.slice(used).trim(), n = after.match(/^(s?\s*(?:⌀|Ø|dia\.?|%%c))?\s*(\d*\.?\d+)\s*(dia\.?(?=\s|\(|$)|⌀)?/i);
  if (!n) throw new Error(`Give ${KINDS[kind].name} a size for its zone, such as "${KINDS[kind].name} 0.1".`);
  const round = n[1] ? (/^s/i.test(n[1]) ? "S⌀" : "⌀") : n[3] ? "⌀" : ""; let rest = after.slice(n[0].length);
  // Everything before the first datum letter belongs to the tolerance.
  const cz = /\bCZ\b/.test(rest); rest = rest.replace(/\bCZ\b/g, " ");
  const head = rest.match(/^(?:\s*\([MLFPTUSER]\)\s*(?:\d*\.?\d+)?)*/i)![0], t = letters(head), datums: Row["datums"] = [];
  for (const m of rest.slice(head.length).trim().matchAll(/([A-Za-z]{1,2}(?:\s*-\s*[A-Za-z]{1,2})*)((?:\s*\([MLFPTUSER]\))*)|(\S+)/g)) { if (m[3]) throw new Error(`"${m[3]}" does not belong in a frame. After the size come modifiers in brackets, such as (M), then datum letters.`); datums.push({ of: m[1].replace(/\s/g, "").toUpperCase(), mods: letters(m[2]).mods.map((x) => x.m) }); }
  return { kind, round, tol: +n[2], said: n[2], mods: t.mods, cz, datums };
}
/** Rows of a frame, one to a line. A row that starts with a number carries on the one above, as in a composite frame. */
export function readFrame(text: string): Row[] { let before = ""; const rows = text.split(/\n|;/).map((s) => s.trim()).filter(Boolean).map((s) => { const r = readRow(/^(s?\s*⌀|s?\s*dia|\d|\.)/i.test(s) && before ? `${before} ${s}` : s); before = KINDS[r.kind].name; return r; }); if (!rows.length) throw new Error("Write what the frame says, such as: position ⌀0.1 (M) A B C."); return rows; }
/** The compartments of each row, in symbols. */
export const cells = (r: Row): string[] => [KINDS[r.kind].sign, `${r.round}${r.said}${r.mods.map((m) => MODS[m.m] + (m.more ?? "")).join("")}${r.cz ? " CZ" : ""}`, ...r.datums.map((d) => d.of + d.mods.map((m) => MODS[m]).join(""))];
/** How a frame is kept: one line for each row, bars between. */
export const writeFrame = (rows: Row[]) => rows.map((r) => cells(r).join("|")).join("\n");

export type Finding = { level: "wrong" | "note"; text: string };
const WHY: Record<string, string> = {
  straightness: "it only compares a line with a perfectly straight one", flatness: "it only compares a face with a perfectly flat one", circularity: "it only compares each slice with a true circle", cylindricity: "it only compares the surface with a true cylinder",
  angularity: "an angle has to be measured from something", perpendicularity: "square has to be square to something", parallelism: "parallel has to be parallel to something", position: "a place has to be measured from somewhere", concentricity: "a shared centre needs the other centre", symmetry: "it needs the middle plane it is even about", runout: "it needs the axis the part is spun on", totalrunout: "it needs the axis the part is spun on",
};
/** What is wrong with a frame, in plain words. `known` are the datum letters on the drawing, when that is to be checked. */
export function check(rows: Row[], rules: Rules, known?: string[]): Finding[] {
  const out: Finding[] = [], bad = (text: string) => out.push({ level: "wrong", text }), note = (text: string) => out.push({ level: "note", text });
  rows.forEach((r, i) => {
    const k = KINDS[r.kind], name = k.name, Name = name[0].toUpperCase() + name.slice(1), has = (m: string) => r.mods.some((x) => x.m === m), mat = has("M") || has("L");
    if (k.datum === "never" && r.datums.length) bad(`${Name} takes no datum: ${WHY[r.kind]}. Leave out ${r.datums.map((d) => d.of).join(", ")}, or use ${r.kind === "flatness" || r.kind === "straightness" ? "parallelism" : "runout"} if it must relate to a datum.`);
    if (k.datum === "must" && !r.datums.length && !(r.kind === "position" && r.cz && rules === "iso")) bad(`${Name} needs a datum: ${WHY[r.kind]}. Add at least one datum letter.${r.kind === "position" && rules === "iso" ? " Only a pattern held to itself goes without, marked CZ." : ""}`);
    if (r.tol === 0 && !mat) bad(`A zone of zero can never be met. Zero only works with (M) or (L), where the size of the feature gives room.`);
    if (r.round && k.round === "never") bad(`${Name} has no round zone: leave out the diameter sign.`);
    if (!r.round && k.round === "must") bad(`${Name} controls an axis, so its zone is round: put ⌀ before ${r.said}.`);
    if (r.round === "S⌀" && r.kind !== "position") bad(`A ball-shaped zone is only for the position of a point or the centre of a ball.`);
    if (mat && !k.mmc) bad(`${Name} cannot take (${has("M") ? "M" : "L"}): it looks at the surface itself, which has no size to trade against.`);
    if (has("M") && has("L")) bad("(M) and (L) say opposite things. Keep one.");
    if (mat && r.kind === "straightness" && !r.round) note("Straightness with (M) or (L) is about an axis, whose zone is usually round: put ⌀ before the size.");
    if (has("P") && k.form) bad(`${Name} is about the feature itself, so its zone cannot be carried past the part with (P).`);
    if (has("P") && !r.mods.find((m) => m.m === "P")!.more) note("Say how far the zone carries on past the part: write the height after (P), as in (P) 12, or show it on the drawing.");
    if (has("U") && r.kind !== "surface" && r.kind !== "line") bad(`(U) shifts the zone of a profile. ${Name} is not a profile.`);
    if (has("U") && rules === "iso") note("ISO writes an uneven zone as UZ with the shift, not (U).");
    if (has("T") && rules === "iso") note("(T) belongs to ASME. ISO writes a tangent feature its own way.");
    if (has("S") && rules === "asme") note("(S) is no longer written: without a modifier a tolerance already holds whatever the size.");
    if (has("E") && rules === "asme") note("(E) belongs to ISO. In ASME the envelope holds unless you say otherwise.");
    if (rules === "asme" && (r.kind === "concentricity" || r.kind === "symmetry")) note(`${Name} was taken out of ASME Y14.5 in 2018. Position, runout or profile says the same and can be measured.`);
    if (r.cz && rules === "asme") note("CZ belongs to ISO. ASME says it with SIM REQT or by the pattern's own frame.");
    if (r.datums.length > 3) bad("A frame has room for three datums. Three already hold a part completely.");
    const each = r.datums.flatMap((d) => d.of.split("-"));
    for (const d of new Set(each.filter((x, j) => each.indexOf(x) !== j))) bad(`Datum ${d} is there twice. The second one adds nothing.`);
    for (const d of new Set(each)) { if (rules === "asme" ? /[IOQ]/.test(d) : /[IOQX]/.test(d)) note(`Avoid the letter ${d} for a datum: it is easily read as something else.`); if (known && !known.includes(d)) bad(`The frame refers to datum ${d}, but no feature on the drawing is marked ${d}.`); }
    for (const d of r.datums) { if (d.mods.some((m) => m === "M" || m === "L") && k.datum !== "never" && !k.datumMmc) bad(`${Name} needs its datum held firmly, so ${d.of} cannot take a material modifier.`); if (d.mods.some((m) => !"MLSFR".includes(m))) bad(`(${d.mods.find((m) => !"MLSFR".includes(m))}) does not go on a datum.`); }
    if (i && rows[i - 1].kind === r.kind) {
      const up = rows[i - 1]; if (r.tol >= up.tol) bad(`Row ${i + 1} of the frame must be tighter than the row above, or it changes nothing: ${r.said} is not below ${up.said}.`);
      if (r.kind === "position" && r.datums.some((d, j) => up.datums[j]?.of !== d.of)) note(`The lower row usually repeats the datums of the upper one in the same order.`);
    }
  });
  return out;
}

// ---- The other symbols ----

/** Surface finish: "Ra 1.6 | milled | = | 0.4 | removed". Which way the metal went, a lay sign, an allowance. */
export type Finish = { value: string; process: string; lay: string; allowance: string; how: "any" | "removed" | "kept" };
export const LAYS = ["=", "⟂", "X", "M", "C", "R", "P"];
export function readFinish(text: string): Finish {
  const f: Finish = { value: "", process: "", lay: "", allowance: "", how: "removed" };
  for (const c of text.split("|").map((x) => x.trim()).filter(Boolean)) {
    if (/^(any|removed|kept)$/i.test(c)) f.how = c.toLowerCase() as "any"; else if (/^(lay\s*)?(=|⟂|X|M|C|R|P)$/.test(c)) f.lay = c.replace(/^lay\s*/, ""); else if (/^allow(ance)?\s*[\d.]+$/i.test(c)) f.allowance = c.replace(/^\D+/, "");
    else if (!f.value && /\d/.test(c)) f.value = /^[\d.]+$/.test(c) ? `Ra ${c}` : c; else f.process = c;
  }
  if (!f.value && !f.process && f.how === "any") throw new Error("Give a roughness, such as Ra 1.6.");
  if (/\d/.test(f.value) && !(parseFloat(f.value.replace(/^[^\d.]+/, "")) > 0)) throw new Error("A roughness must be above zero."); return f;
}
export const writeFinish = (f: Finish) => [f.value, f.process, f.lay && `lay ${f.lay}`, f.allowance && `allow ${f.allowance}`, f.how].filter(Boolean).join("|");

export const WELDS = ["fillet", "square", "v", "bevel", "u", "j", "plug", "spot", "seam"] as const;
export type WeldSide = { kind: (typeof WELDS)[number]; size: string; /** Length, or length-pitch. */ long: string };
/** "fillet 6 50-100 | other fillet 6 | around | field | tail GTAW". */
export type Weld = { near?: WeldSide; far?: WeldSide; around: boolean; field: boolean; tail: string };
export function readWeld(text: string): Weld {
  const w: Weld = { around: false, field: false, tail: "" };
  for (const c of text.split("|").map((x) => x.trim()).filter(Boolean)) {
    if (/^(all )?around$/i.test(c)) { w.around = true; continue; } if (/^(field|site)$/i.test(c)) { w.field = true; continue; } if (/^tail\s/i.test(c)) { w.tail = c.slice(5).trim(); continue; }
    const m = c.match(/^(arrow |near |other |far |both )?\s*([a-z]+)(?:\s+(\S+))?(?:\s+(\d[\d.]*(?:-\d[\d.]*)?))?$/i), kind = WELDS.find((k) => m && k === m[2].toLowerCase()); if (!m || !kind) throw new Error(`"${c}" is not a weld. Write a kind (${WELDS.join(", ")}), a size and a length, as in "fillet 6 50-100".`);
    const s: WeldSide = { kind, size: m[3] ?? "", long: m[4] ?? "" }, side = (m[1] ?? "").trim().toLowerCase(); if (side === "both") w.near = w.far = s; else if (side === "other" || side === "far") w.far = s; else w.near = s;
  }
  if (!w.near && !w.far) throw new Error(`Say what weld it is: ${WELDS.join(", ")}.`);
  for (const s of [w.near, w.far]) { const p = s?.long.split("-").map(Number); if (p?.length === 2 && p[1] <= p[0]) throw new Error(`Welds ${p[0]} long cannot repeat every ${p[1]}: the pitch is from middle to middle, so it must be longer than the weld.`); if (s?.kind === "fillet" && !s.size) throw new Error("A fillet weld needs its size, such as fillet 6."); }
  return w;
}
