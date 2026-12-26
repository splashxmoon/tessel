import { useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent as Point } from "react";
import { Icons } from "@/components/icons";
import { Section } from "@/components/Section";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { IconButton } from "@/components/ui/icon-button";
import { SegmentedControl } from "@/components/ui/segmented-control";
import { Select } from "@/components/ui/select";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { call, keep, openUrl, pickOpen, pickSave, recall } from "@/lib/api";
import { ask, type Design, type Finding, type P, type PageProps } from "../types";
import * as F from "./shop";
import "./fab.css";

type Side = "front" | "back" | "layer";
/** Colours for single layers, easy to tell apart on light and dark. */
const COLOURS: Record<F.Kind, string> = { copper: "#d9822b", mask: "#2f9e6e", paste: "#8a8f98", silk: "#7a6ff0", edge: "#d6409f", plated: "#2a7de1", bare: "#00a2a2", table: "transparent" };
const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** The files a board shop takes: checked against a shop's own figures, seen as the shop will see them, and saved. */
export function Fab({ design, change, setPick, inset, side, locked, say }: PageProps) {
  const [shops, setShops] = useState<F.Shop[]>([]), [shopId, setShopId] = useState(() => recall("fab:shop", "jlcpcb")), [vias, setVias] = useState(() => recall("fab:vias", false));
  const [got, setGot] = useState<{ of: unknown[]; look: F.Look } | null>(null), [error, setError] = useState<string | null>(null), [again, setAgain] = useState(0);
  const [seen, setSeen] = useState<Side>("front"), [one, setOne] = useState<string | null>(null), [spot, setSpot] = useState<{ key: string; at: P } | null>(null);
  const [busy, setBusy] = useState(""), [lost, setLost] = useState<{ title: string; list: F.Lost } | null>(null);
  const layers = design.board.layers, shop = shops.find((s) => s.id === shopId) ?? shops[0], none = design.board.outline.length === 0;

  useEffect(() => { ask<F.Shop[]>("fab", "shops", null).then(setShops, (e) => setError((e as Error).message)); }, []);
  useEffect(() => {
    if (none) { setGot(null); setError(null); return; }
    let on = true;
    // After the last change, not at each step of a drag.
    const t = setTimeout(() => ask<F.Look>("fab", "look", design, { shop: shopId, open_vias: vias }, true)
      .then((look) => { if (on) { setGot({ of: [design, shopId, vias], look }); setError(null); } }, (e) => { if (on) { setGot(null); setError((e as Error).message); } }), 200);
    return () => { on = false; clearTimeout(t); };
  }, [design, shopId, vias, none, again]);
  useEffect(() => setSpot(null), [design, shopId]);

  const look = got?.look ?? null, stale = !!got && [design, shopId, vias].some((x, i) => x !== got.of[i]), file = look?.files.find((f) => f.name === one) ?? look?.files.find((f) => f.kind === "copper") ?? null;
  const name = shop?.name ?? "The shop";
  const attempt = async (what: string, job: () => Promise<void>) => {
    setBusy(what);
    try { await job(); } catch (e) { say((e as Error).message, true); } finally { setBusy(""); }
  };
  const save = () => attempt("save", async () => {
    const zip = await ask<{ name: string; bytes: string }>("fab", "zip", design, { shop: shopId, open_vias: vias });
    const to = await pickSave(zip.name);
    if (!to) return;
    await call("save", { path: to, kind: "bytes", text: zip.bytes });
    say(`Saved ${fileName(to)}`);
  });
  const toKicad = () => attempt("kicad", async () => {
    const k = await ask<{ name: string; text: string; lost: F.Lost }>("fab", "kicad", design);
    const to = await pickSave(k.name);
    if (!to) return;
    await call("save", { path: to, kind: "text", text: k.text });
    setLost({ title: `Not in ${fileName(to)}`, list: k.lost });
    say(`Saved ${fileName(to)}`);
  });
  const open = () => attempt("open", async () => {
    const path = await pickOpen("board");
    if (!path) return;
    const k = await ask<{ design: Design; lost: F.Lost }>("fab", "open", null, { path });
    change(k.design, `Opened ${fileName(path)}`);
    setLost({ title: `Not brought over from ${fileName(path)}`, list: k.lost });
    say(F.empty(design) ? `Opened ${fileName(path)}` : `Opened ${fileName(path)}. Undo brings back the board you had.`);
  });
  const show = (f: Finding, key: string) => {
    if (spot?.key === key) { setSpot(null); return; }
    setPick({ parts: f.parts, nets: f.nets });
    if (!f.at) return;
    setSpot({ key, at: f.at });
    if (f.layer !== null && look) {
      const l = look.files.find((x) => x.kind === "copper" && x.layer === f.layer);
      if (l && l.back === null && f.layer > 0) { setSeen("layer"); setOne(l.name); } else setSeen(f.layer === 0 ? "front" : f.layer === layers - 1 ? "back" : "layer");
      if (l && f.layer > 0 && f.layer < layers - 1) { setSeen("layer"); setOne(l.name); }
    }
  };
  const openButton = <Button size="sm" variant="secondary" icon={Icons.open} loading={busy === "open"} disabled={locked || !!busy} onClick={() => void open()}>Open a KiCad board</Button>;

  return (
    <div className="fab">
      {look && <Picture look={look} seen={seen} file={file} flip={seen === "back"} inset={inset} stale={stale} spot={spot} />}
      {look && (
        <div className="fab-bar" style={{ left: inset.left, right: inset.right }}>
          <div className="fab-tools">
            <SegmentedControl aria-label="What to look at" size="sm" value={seen} onChange={(v) => setSeen(v as Side)} options={[{ value: "front", label: "Front" }, { value: "back", label: "Back" }, { value: "layer", label: "One file" }]} />
            {seen === "layer" && file && <Select size="sm" aria-label="File" value={file.name} onChange={setOne} options={look.files.filter((f) => f.path || f.kind !== "table").map((f) => ({ value: f.name, label: f.title }))} />}
            {stale && <Spinner />}
          </div>
        </div>
      )}
      {!look && (
        <div className="fab-none" style={{ left: inset.left, right: inset.right }}>
          {none ? <EmptyState bare icon={Icons.file} title="No board to make yet" text="Draw the board's edge on the Board page, or bring in a board from KiCad." action={openButton} />
            : error ? <EmptyState bare icon={Icons.warn} title="The files could not be made" text={error} action={<Button size="sm" variant="secondary" onClick={() => { setError(null); setAgain(again + 1); }}>Try again</Button>} />
              : <p className="looking" role="status"><Spinner />Making the files</p>}
        </div>
      )}

      {side && (
        <aside className="panel side" aria-label="Board shop" aria-busy={stale || undefined}>
          <div className="panel-body">
            <Section id="fab-shop" title="Board shop" summary={shop?.name}>
              {shops.length > 0 && <Select aria-label="Board shop" value={shop?.id} onChange={(v) => { setShopId(v); keep("fab:shop", v); }} options={shops.map((s) => ({ value: s.id, label: s.name }))} />}
              {shop && <p className="note">{shop.about}</p>}
              <Switch size="sm" label="Leave vias free of solder mask" checked={vias} onChange={(e) => { setVias(e.target.checked); keep("fab:vias", e.target.checked); }} />
            </Section>
            {look && shop && (
              <Section id="fab-found" title={`What ${name} would say`} summary={F.verdict(look.findings, name)}>
                <p className="well" role="status"><span className="issue-icon" style={look.findings.length ? { background: "var(--warn-soft)", color: "var(--warn)" } : undefined}>{look.findings.length ? Icons.warn : Icons.check}</span><span>{F.verdict(look.findings, name)}</span></p>
                {look.findings.length > 0 && <ul className="issues">{look.findings.map((f, i) => {
                  const key = `${f.rule} ${i}`, on = spot?.key === key;
                  return (
                    <li key={key} data-level={f.bad ? "stop" : undefined}>
                      <span className="issue-icon">{Icons.warn}</span>
                      <div><strong>{F.ruleName(f.rule)}</strong><p>{f.says}</p>
                        {f.at && <div className="row"><button className="link quiet show" aria-pressed={on} onClick={() => show(f, key)}>{on ? "Hide" : "Show where"}</button></div>}</div>
                    </li>
                  );
                })}</ul>}
                <p className="note">You can save the files either way. Not checked: thin necks in filled areas, gaps inside one net, and copper beside holes without copper.</p>
              </Section>
            )}
            {look && (
              <Section id="fab-files" title="In the zip" summary={`${look.files.length} files`}>
                {look.notes.map((n) => <p key={n} className="note warned">{n}</p>)}
                <ul className="fab-files">{look.files.map((f) => {
                  const on = seen === "layer" && file?.name === f.name;
                  const words = <><b>{f.title}</b><small>{f.name}</small></>;
                  return (
                    <li key={f.name} data-on={on || undefined}>
                      <span className="swatch" style={{ background: COLOURS[f.kind] }} />
                      <button className="names" title={f.about} aria-pressed={on} onClick={() => { setSeen("layer"); setOne(f.name); }}>{words}</button>
                      <span className="size">{F.size(f.bytes)}</span>
                    </li>
                  );
                })}</ul>
                {file && seen === "layer" && <p className="note">{file.about}.</p>}
                {file?.kind === "table" && seen === "layer" && <pre className="fab-table" tabIndex={0} aria-label={file.title}>{file.text}</pre>}
                <p className="note">The picture is drawn from these files, read again, so it is what the shop gets. Check it once more in the shop's own viewer, above all how parts are turned.</p>
              </Section>
            )}
            {shop && (
              <Section id="fab-limits" title={`What ${name} can make`} closed summary="Its own figures, with where they are from">
                <dl className="facts fab-limits">{F.limits(shop, layers).map((l) => <div key={l.label}><dt>{l.label}</dt><dd>{l.value}<IconButton size="sm" icon={Icons.globe} label={`Where this is from: ${l.date}`} onClick={() => void openUrl(l.from)} /></dd></div>)}</dl>
                <p className="note">For {layers > 2 ? "more than two layers" : "one or two layers"} and 1 oz copper. Shops change these, so look again before you order.</p>
              </Section>
            )}
            <Section id="fab-kicad" title="KiCad" summary="Bring a board in, or take this one there">
              <div className="row">
                {openButton}
                <Button size="sm" variant="secondary" icon={Icons.save} loading={busy === "kicad"} disabled={none || !!busy} onClick={() => void toKicad()}>Save for KiCad</Button>
              </div>
              {lost ? <>
                <strong>{lost.title}</strong>
                <ul className="fab-lost">{lost.list.map((l) => <li key={l.says}>{F.lostLine(l)}</li>)}</ul>
              </> : <p className="note">For KiCad 6 and later. A diagram beside the board, under the same name, comes with it.</p>}
            </Section>
          </div>
          <div className="panel-foot">
            <Button icon={Icons.save} loading={busy === "save"} disabled={!look || stale || !!busy} onClick={() => void save()}>Save the files</Button>
            <p className="note small">Saved on this computer. Nothing is sent or ordered.</p>
          </div>
        </aside>
      )}
    </div>
  );
}

/** The files, drawn: a side of the board as it will look, or one file by itself. */
function Picture({ look, seen, file, flip, inset, stale, spot }: { look: F.Look; seen: Side; file: F.File | null; flip: boolean; inset: { left: number; right: number }; stale: boolean; spot: { key: string; at: P } | null }) {
  const svg = useRef<SVGSVGElement>(null), [room, setRoom] = useState<P>([0, 0]), [own, setOwn] = useState<F.View | null>(null), hold = useRef<P | null>(null), id = useId().replace(/:/g, "");
  const fitted = F.fit(look.box, room[0], room[1], inset, flip), v = own ?? fitted, now = useRef(v);
  now.current = v;
  useEffect(() => {
    const el = svg.current!, o = new ResizeObserver(() => setRoom([el.clientWidth, el.clientHeight]));
    o.observe(el);
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const b = el.getBoundingClientRect();
      setOwn(F.zoom(now.current, Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.002)), [e.clientX - b.left, e.clientY - b.top]));
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => { o.disconnect(); el.removeEventListener("wheel", wheel); };
  }, []);
  useEffect(() => setOwn(null), [flip, look.box.join()]); // eslint-disable-line
  useEffect(() => { if (spot && room[0]) setOwn(F.centre(F.fit(look.box, room[0], room[1], inset, flip), spot.at, room[0], room[1], inset, flip)); }, [spot, flip]); // eslint-disable-line
  const move = (e: Point) => {
    if (!hold.current) return;
    const [x, y] = hold.current;
    hold.current = [e.clientX, e.clientY];
    setOwn({ ...now.current, x: now.current.x + e.clientX - x, y: now.current.y + e.clientY - y });
  };
  const keys = (e: KeyboardEvent) => {
    const mid: P = [room[0] / 2, room[1] / 2], by: Record<string, P> = { ArrowLeft: [60, 0], ArrowRight: [-60, 0], ArrowUp: [0, 60], ArrowDown: [0, -60] };
    if (e.key === "+" || e.key === "=") setOwn(F.zoom(v, 1.4, mid));
    else if (e.key === "-") setOwn(F.zoom(v, 1 / 1.4, mid));
    else if (e.key === "0") setOwn(null);
    else if (by[e.key]) setOwn({ ...v, x: v.x + by[e.key][0], y: v.y + by[e.key][1] });
    else return;
    e.preventDefault();
  };
  const of = (kind: F.Kind) => look.files.filter((f) => f.kind === kind && (f.back === null || f.back === flip)).map((f) => f.path).join("");
  // The outer sides only: the middle layers have no side.
  const copper = look.files.filter((f) => f.kind === "copper" && f.back === flip && (flip || f.layer === 0)).map((f) => f.path).join("");
  const holes = look.files.filter((f) => f.kind === "plated" || f.kind === "bare").map((f) => <path key={f.name} className="hole" d={f.path} />);
  const what = seen === "layer" ? file?.title ?? "" : `The ${seen} of the board`;
  return (
    <svg ref={svg} className="fab-view" data-stale={stale || undefined} role="img" aria-label={`${what}, as in the files. Drag to move, scroll to zoom, 0 for the whole board.`} tabIndex={0} onKeyDown={keys} onDoubleClick={() => setOwn(null)}
      onPointerDown={(e) => { hold.current = [e.clientX, e.clientY]; e.currentTarget.setPointerCapture(e.pointerId); }} onPointerMove={move} onPointerUp={() => { hold.current = null; }} onPointerCancel={() => { hold.current = null; }}>
      {room[0] > 0 && <g transform={`translate(${v.x} ${v.y}) scale(${flip ? -v.k : v.k} ${v.k})`}>
        {seen === "layer" ? <>
          <path d={look.edge} fill="var(--aui-ink)" fillOpacity={0.06} />
          {file && file.kind !== "table" && <path d={file.path} fill={COLOURS[file.kind]} />}
        </> : <>
          <defs>
            <mask id={`${id}m`} maskUnits="userSpaceOnUse" x={look.box[0][0] - 5} y={-look.box[1][1] - 5} width={look.box[1][0] - look.box[0][0] + 10} height={look.box[1][1] - look.box[0][1] + 10}>
              <path d={look.edge} fill="#fff" /><path d={of("mask")} fill="#000" />
            </mask>
          </defs>
          <path d={look.edge} fill="var(--fab-board)" />
          <path d={copper} fill="var(--fab-copper)" />
          <path d={look.edge} fill="var(--fab-mask)" fillOpacity={0.74} mask={`url(#${id}m)`} />
          <path d={of("silk")} fill="var(--fab-silk)" />
          {holes}
        </>}
        {spot && <circle className="spot" cx={spot.at[0]} cy={-spot.at[1]} r={14 / v.k} />}
      </g>}
    </svg>
  );
}
