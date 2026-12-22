import { useEffect, useRef, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { AlertDialog, Dialog } from "@/components/ui/dialog";
import { NumberTicker } from "@/components/ui/number-ticker";
import { Select } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { TextField } from "@/components/ui/text-field";
import { call, openUrl, type Check, type Machine, type Material, type Poll, type Prefs, type PrinterState } from "@/lib/api";
import { PATH_COLORS, PATH_NAMES } from "@/lib/viewport";
import { Icons } from "./icons";
import { Section } from "./Section";
import { Slider } from "./Slider";

type Props = {
  check: Check | null;
  prefs: Prefs;
  setPrefs: (p: Partial<Prefs>) => void;
  machines: Machine[];
  materials: Material[];
  poll: Poll | null;
  printer: PrinterState | null;
  slicer: string | null;
  layers: number;
  onSlice: () => void;
  onExport: (kind: "gcode" | "3mf") => void;
  onOpenInSlicer: () => void;
  say: (text: string, bad?: boolean) => void;
};

/** Whole recipes, for when the sliders are too much. */
const RECIPES: [string, string, Partial<Prefs["slice"]>][] = [
  ["Fast", "Rough, to try the fit", { layer: 0.28, walls: 2, infill: 10, shells: 3 }],
  ["Normal", "Good for most things", { layer: 0.2, walls: 3, infill: 15, shells: 4 }],
  ["Fine", "Smooth, twice as slow", { layer: 0.12, walls: 3, infill: 15, shells: 6 }],
  ["Strong", "Thick walls for loads", { layer: 0.2, walls: 6, infill: 40, shells: 6 }],
];
const time = (m: number) => (m >= 60 ? `${Math.floor(m / 60)} h ${Math.round(m % 60)} min` : `${Math.round(m)} min`);

export function PrintPanel(p: Props) {
  const { check, prefs, setPrefs, machines, materials, poll, layers } = p;
  const s = prefs.slice;
  const set = (v: Partial<typeof s>) => setPrefs({ slice: { ...s, ...v } });
  const machine = machines.find((m) => m.name === prefs.machine) ?? machines[0];
  const sum = poll?.slice.summary;
  const result = useRef<HTMLDivElement>(null);
  useEffect(() => { if (layers) result.current?.scrollIntoView({ block: "nearest", behavior: "smooth" }); }, [layers]);
  return (
    <section className="panel side" aria-label="Print">
      <div className="panel-body">
        <Section id="setup" title="Setup">
        <Select label="Printer" value={prefs.machine} onChange={(v) => setPrefs({ machine: v })}
          options={machines.map((m) => ({ value: m.name, label: m.name, description: m.bed.join(" × ") + " mm" }))} />
        <Select label="Material" value={prefs.material} onChange={(v) => setPrefs({ material: v })}
          options={materials.map((m) => ({ value: m.name, label: m.name, description: `Nozzle ${m.nozzle}°, bed ${m.bed}°` }))} />
        </Section>
        {check && (
          <Section id="check" title="Will it print?"><ul className="issues">
            {check.issues.map((i) => (
              <li key={i.title} data-level={i.level}>
                <span className="issue-icon">{i.level === "ok" ? Icons.check : Icons.warn}</span>
                <div><strong>{i.title}</strong><p>{i.detail}</p></div>
              </li>
            ))}
          </ul></Section>
        )}
        {machine.bambu && <Bambu {...p} />}
        <Section id="slice" title={machine.bambu ? "Layer preview" : "Slice"}>
        <div className="recipes" role="group" aria-label="Quality">{RECIPES.map(([n, about, v]) => <button key={n} title={about} aria-pressed={Object.entries(v).every(([k, x]) => s[k as "layer"] === x)} onClick={() => set(v)}>{n}</button>)}</div>
        <div className="group">
          <Slider label="Layer height" unit="mm" value={s.layer} min={0.08} max={0.32} step={0.02} onCommit={(v) => set({ layer: v })} />
          <Slider label="Walls" value={s.walls} min={1} max={8} step={1} onCommit={(v) => set({ walls: v })} />
          <Slider label="Infill" unit="%" value={s.infill} min={0} max={100} step={5} onCommit={(v) => set({ infill: v })} />
        </div>
        <Switch label="Supports" description="Props under steep overhangs" placement="end" size="sm" checked={s.supports} onChange={(e) => set({ supports: e.target.checked })} />
        <Switch label="Brim" description="A thin rim that holds the part down" placement="end" size="sm" checked={s.brim} onChange={(e) => set({ brim: e.target.checked })} />
        <Button variant={machine.bambu ? "secondary" : "primary"} loading={poll?.slice.running} onClick={p.onSlice}>{layers ? "Slice again" : "Slice"}</Button>
        </Section>
        {sum && layers > 0 && (
          <div className="result" ref={result}>
            <div className="stats">
              <div><b>{time(sum.minutes)}</b><span>about</span></div>
              <div><b><NumberTicker value={sum.grams} format={{ maximumFractionDigits: 1 }} /> g</b><span>{sum.metres.toFixed(1)} m of filament</span></div>
            </div>
            <ul className="legend">{PATH_NAMES.map((n, i) => <li key={n}><i style={{ background: PATH_COLORS[i] }} />{n}</li>)}</ul>
            {machine.bambu
              ? <p className="note">This preview and its time are Tessel's own estimate. The real print uses Bambu's profile.</p>
              : <>
                  <Button variant="secondary" icon={Icons.save} onClick={() => p.onExport("gcode")}>Save G-code</Button>
                  <p className="note">Tessel's slicer is new. Watch the first layer of your first print.</p>
                </>}
          </div>
        )}
      </div>
    </section>
  );
}

const BLANK = { name: "", ip: "", serial: "", model: "A1", access_code: "" };

function Bambu({ printer: st, slicer, prefs, setPrefs, machines, check, onExport, onOpenInSlicer, say }: Props) {
  const [adding, setAdding] = useState(false);
  const [form, setForm] = useState(BLANK);
  const [found, setFound] = useState<(typeof BLANK)[] | null>(null);
  const [busy, setBusy] = useState<"" | "find" | "join">("");
  const [trust, setTrust] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [asking, setAsking] = useState<"" | "print" | "stop">("");
  const [slot, setSlot] = useState("none");
  const s = st?.status, own = st?.printer;
  const live = !!s?.online;
  const active = ["preparing", "printing", "paused"].includes(s?.state ?? "");
  const paused = s?.state === "paused";

  const join = async (printer: typeof BLANK | null) => {
    setBusy("join");
    setErr(null);
    try {
      await call("printer_connect", { printer, trust_again: trust });
      setAdding(false);
      setTrust(false);
      // Check and slice for the printer that is really there.
      const its = `Bambu Lab ${printer?.model ?? own?.model}`;
      const same = machines.find((m) => m.name === its) ?? machines.find((m) => its.startsWith("Bambu Lab X1") && m.name.startsWith("Bambu Lab X1"));
      if (same) setPrefs({ machine: same.name });
      say("Printer connected");
    } catch (e) {
      const m = (e as Error).message;
      setErr(m);
      if (!adding) { setForm({ ...BLANK, ...own }); setAdding(true); }
    } finally { setBusy(""); }
  };
  const find = async () => {
    setBusy("find");
    setErr(null);
    try { setFound(await call("printer_find")); } catch (e) { setErr((e as Error).message); } finally { setBusy(""); }
  };
  const act = (what: string) => call("printer_do", { what }).catch((e) => say(e.message, true));
  const send = async (start: boolean) => {
    await call("printer_send", { material: prefs.material, start, slot: slot === "none" ? null : +slot, name: "tessel" }).catch((e) => say(e.message, true));
  };
  const changed = /certificate|fingerprint|identity/i.test(err ?? "");

  return (
    <div className="card">
      <div className="card-head">
        <span>{Icons.printer}</span>
        <strong>{own ? own.name || own.model : "Your Bambu printer"}</strong>
        {own && <Badge tone={live ? "success" : "neutral"} dot live={live && active} size="sm">{live ? cap(s!.state || "ready") : "Offline"}</Badge>}
      </div>
      {!own && <><p className="note">Connect over your own network to send prints and watch them from here.</p><Button variant="secondary" onClick={() => { setAdding(true); void find(); }}>Connect printer</Button></>}
      {own && !live && <div className="row"><Button size="sm" loading={busy === "join"} onClick={() => join(null)}>Reconnect</Button><Button size="sm" variant="ghost" onClick={() => { setForm({ ...BLANK, ...own }); setAdding(true); }}>Settings</Button></div>}
      {live && s && (
        <>
          <div className="temps"><span>Nozzle <b>{Math.round(s.nozzle)}°</b></span><span>Bed <b>{Math.round(s.bed)}°</b></span>{active && <span>Layer <b>{s.layer}/{s.layers}</b></span>}</div>
          {active && <><div className="bar" role="progressbar" aria-valuenow={s.percent}><i style={{ width: `${s.percent}%` }} /></div><p className="note">{s.percent}% done, {time(s.minutes_left)} left{s.file && ` · ${s.file}`}</p>
            <div className="row"><Button size="sm" variant="secondary" onClick={() => act(paused ? "resume" : "pause")}>{paused ? "Resume" : "Pause"}</Button><Button size="sm" variant="ghost" onClick={() => setAsking("stop")}>Stop print</Button></div></>}
          {s.error && <p className="note bad">{s.error}</p>}
        </>
      )}
      {own && (slicer ? (
        <>
          {!!s?.ams.length && <Select size="sm" label="Filament" value={slot} onChange={setSlot}
            options={[{ value: "none", label: "External spool" }, ...s.ams.map((t) => ({ value: String(t.slot), label: `Slot ${t.slot + 1}, ${t.material || "empty"}`, icon: <i className="swatch" style={{ background: t.color }} /> }))]} />}
          <div className="row">
            <Button size="sm" disabled={!live || active || !!st?.busy || check?.issues.some((i) => i.level === "stop")} loading={!!st?.busy} onClick={() => setAsking("print")}>{st?.busy || "Print"}</Button>
            <Button size="sm" variant="secondary" disabled={!live || !!st?.busy} onClick={() => send(false)}>Send only</Button>
          </div>
        </>
      ) : null)}
      {!slicer && <p className="note">Printing from here also needs Bambu Studio on this Mac: Tessel uses its slicing profiles. <button className="link" onClick={() => openUrl("https://bambulab.com/en/download/studio")}>Get Bambu Studio</button></p>}
      {st?.error && <p className="note bad" role="alert">{st.error}</p>}
      <div className="row">
        {slicer && <Button size="sm" variant="ghost" onClick={onOpenInSlicer}>Open in Bambu Studio</Button>}
        <Button size="sm" variant="ghost" icon={Icons.save} onClick={() => onExport("3mf")}>Save 3MF</Button>
      </div>

      <Dialog open={adding} onOpenChange={setAdding} title="Connect your Bambu printer" size="md"
        description="On the printer's screen open Settings, then Network (WLAN). The IP address and access code are there. To send prints, turn on LAN Only Mode and Developer Mode."
        footer={<><Button variant="secondary" onClick={() => setAdding(false)}>Cancel</Button><Button loading={busy === "join"} disabled={!form.ip || !form.serial} onClick={() => join(form)}>Connect</Button></>}>
        <div className="form">
          <div className="found">
            {busy === "find" ? <p className="note">Looking on your network…</p> : found?.length ? found.map((f) => (
              <button key={f.serial} data-on={f.serial === form.serial || undefined} onClick={() => setForm({ ...form, name: f.name, ip: f.ip, serial: f.serial, model: f.model })}><strong>{f.name || f.model}</strong><span>{f.model} · {f.ip}</span></button>
            )) : found && <p className="note">No printer answered. Check that it is on and on the same network, or fill in the details.</p>}
            <Button size="sm" variant="ghost" icon={Icons.refresh} disabled={busy === "find"} onClick={find}>Search again</Button>
          </div>
          <TextField label="IP address" placeholder="192.168.1.50" value={form.ip} onChange={(e) => setForm({ ...form, ip: e.target.value })} />
          <TextField label="Serial number" value={form.serial} onChange={(e) => setForm({ ...form, serial: e.target.value })} />
          <Select label="Model" value={form.model} onChange={(v) => setForm({ ...form, model: v })} options={["A1", "A1 mini", "P1S", "P1P", "X1 Carbon"].map((m) => ({ value: m, label: m }))} />
          <TextField label="Access code" type="password" autoComplete="off" hint={own?.has_code ? "Leave empty to keep the saved one." : "Kept in your Mac's keychain."} value={form.access_code} onChange={(e) => setForm({ ...form, access_code: e.target.value })} />
          {err && <p className="note bad" role="alert">{err}</p>}
          {changed && <Switch size="sm" label="This is my printer, trust it again" description="Only if you reset or updated it yourself." checked={trust} onChange={(e) => setTrust(e.target.checked)} />}
        </div>
      </Dialog>
      <AlertDialog open={asking === "print"} onOpenChange={(o) => !o && setAsking("")} title="Start this print?" confirmLabel="Start printing"
        description={`${own?.name || own?.model} will heat up and start with ${prefs.material}. Check that the bed is clear and the right filament is loaded.`}
        onConfirm={() => { setAsking(""); void send(true); }} />
      <AlertDialog open={asking === "stop"} onOpenChange={(o) => !o && setAsking("")} title="Stop the print?" danger confirmLabel="Stop print"
        description="A stopped print cannot be continued." onConfirm={() => { setAsking(""); void act("stop"); }} />
    </div>
  );
}
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).toLowerCase();
