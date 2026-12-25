import { useEffect, useRef, useState, type RefObject } from "react";
import { bin, call, type Check, type Machine, type Prefs, type Vec3 } from "./api";
import type { Ball, Paint } from "./plateview";
import type { Lists } from "@/components/PrintDialogs";
import { PLAIN, type Dab, type Extras, type TuneId } from "./printing";
import type { Viewport } from "./viewport";

export type Turn = [Vec3, Vec3, Vec3];
export type Choice = { copies: number; turn: Turn };
/** How the model is printed. It never touches the script. */
export type Plan = { pieces: Record<string, Choice>; scale: number; apart: boolean };
export type Spot = { body: number; x: number; y: number; quarter: boolean };
export type Body = { key: string; name: string; colors: Vec3[]; size: Vec3 | null; left: number; /** The names of the parts in it. */ parts: string[] };
export type Plate = { bodies: Body[]; check: Check; fits_at: number; spots: Spot[]; dabs: Ball[]; /** Copies on each plate it takes. */ sheets: number[] };
/** What a click on the bed leaves while painting. */
export type Brush = { what: Paint | "erase"; r: number; infill: number; walls: number; pattern: string };
export type Lay = "best" | { down: Vec3 } | { turn: [number, number] };
export const UPRIGHT: Turn = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const FRESH: Plan = { pieces: {}, scale: 1, apart: false };
export const upright = (t: Turn) => t.every((r, i) => r.every((v, j) => Math.abs(v - UPRIGHT[i][j]) < 1e-9));
/** Whether two lists of numbers or settings are the same. */
const mark = (...v: unknown[]) => JSON.stringify(v);

type Around = { rev: number; on: boolean; prefs: Prefs; machine: Machine | undefined; view: RefObject<Viewport | null>; say: (t: string, bad?: boolean) => void };

/** The bed: what is on it, how it lies, and whether the slice still matches. */
export function usePlate({ rev, on, prefs, machine: known, view, say }: Around) {
  /** The printers and filaments there are, once asked for: the person's own come and go. */
  const [lists, setLists] = useState<Lists | null>(null);
  const machine = lists?.machines.find((m) => m.name === prefs.machine) ?? known ?? lists?.machines[0];
  useEffect(() => { if (on && !lists) call<Lists>("print_profiles").then(setLists, () => {}); }, [on, lists]);
  const wide = mark(machine?.bed);
  useEffect(() => { if (on && machine) view.current?.setBed(machine.bed); }, [on, wide]); // eslint-disable-line
  const [plan, setPlan] = useState<Plan>(FRESH);
  const [plate, setPlate] = useState<Plate | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [chosen, setChosen] = useState(-1);
  const [picking, setPicking] = useState(false);
  const [sliced, setSliced] = useState("");
  /** The pieces are on show, not the layers they were sliced into. */
  const [solid, setSolid] = useState(false);
  const [extras, setExtras] = useState<Extras>(PLAIN);
  const [sheet, setSheet] = useState(0);
  const [brush, setBrush] = useState<Brush | null>(null);
  /** A tuning print is being made instead of the model. */
  const [tune, setTune] = useState<TuneId | null>(null);
  const turn = useRef(0);
  const ask = { plan, machine: prefs.machine, material: prefs.material, settings: prefs.slice, extras, sheet };
  // What moves plastic about, and what only changes how it is laid down.
  const where = mark(rev, plan, prefs.machine, sheet, tune, tune && chosen, machine?.bed, machine?.nozzle), all = mark(where, prefs.material, prefs.slice, extras);
  const { supports, brim, raft, bridge, layer, walls } = prefs.slice;

  useEffect(() => {
    if (!on || !rev || !machine) return;
    const me = ++turn.current;
    const t = setTimeout(async () => {
      try {
        const p = await call<Plate>("plate", ask);
        const data = p.spots.length ? await bin("plate") : null;
        if (me !== turn.current) return;
        setPlate(p);
        setError(null);
        view.current?.setPlate(data, p.spots, machine.bed);
        view.current?.plate.setBalls(p.dabs);
        // Fewer copies can need fewer plates than the one on show.
        if (sheet >= p.sheets.length) setSheet(Math.max(0, p.sheets.length - 1));
        if (p.bodies.length === 1) setChosen(0);
        else setChosen((c) => (c < p.bodies.length ? c : -1));
      } catch (e) {
        if (me !== turn.current) return;
        setPlate(null);
        setError((e as Error).message);
        view.current?.setPlate(null, [], machine.bed);
      }
    }, 60);
    return () => clearTimeout(t);
  }, [on, where, prefs.material, supports, brim, raft, bridge, layer, walls, mark(extras.dabs)]); // eslint-disable-line
  const several = (plate?.bodies.length ?? 0) > 1;
  useEffect(() => { view.current?.plate.choose(several ? chosen : -1); }, [chosen, several, plate]); // eslint-disable-line
  useEffect(() => { view.current?.plate.pick(picking && on); }, [picking, on]); // eslint-disable-line
  useEffect(() => { if (!on) { setPicking(false); setBrush(null); } }, [on]);
  useEffect(() => { view.current?.plate.paint(on ? brush : null); }, [brush, on]); // eslint-disable-line
  // While painting, Escape stops and undo takes back the last place, not the last change to the design.
  useEffect(() => {
    if (!brush) return;
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest?.("input:not([type=range]):not([type=checkbox]), textarea, dialog")) return;
      const back = (e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "z";
      if (e.key !== "Escape" && !back) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      if (back) setExtras((x) => ({ ...x, dabs: x.dabs.slice(0, -1) })); else setBrush(null);
    };
    addEventListener("keydown", key, true);
    return () => removeEventListener("keydown", key, true);
  }, [brush]);
  useEffect(() => { view.current?.showPieces(solid); }, [solid]); // eslint-disable-line
  // Escape gives up on picking a face.
  useEffect(() => {
    if (!picking) return;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") { e.preventDefault(); setPicking(false); } };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, [picking]);

  const choice = (key: string): Choice => plan.pieces[key] ?? { copies: 1, turn: UPRIGHT };
  const put = (key: string, c: Partial<Choice>) => setPlan((p) => ({ ...p, pieces: { ...p.pieces, [key]: { ...(p.pieces[key] ?? { copies: 1, turn: UPRIGHT }), ...c } } }));
  const lay = async (piece: number, how: Lay) => {
    const b = plate?.bodies[piece];
    if (!b) return;
    try {
      const t = await call<Turn>("lay", { plan, machine: prefs.machine, piece, how });
      if (how === "best" && mark(t) === mark(choice(b.key).turn)) say("It already lies on its best side.");
      else put(b.key, { turn: t });
      setPicking(false);
    } catch (e) { say((e as Error).message, true); }
  };
  useEffect(() => {
    const v = view.current?.plate;
    if (!v) return;
    v.onPick = setChosen;
    v.onErase = (dab) => setExtras((x) => ({ ...x, dabs: x.dabs.filter((_, i) => i !== dab) }));
    v.onPaint = async (piece, at) => {
      if (!brush || brush.what === "erase") return;
      const { what, r } = brush;
      try {
        const spot = await call<Pick<Dab, "body" | "at">>("print_spot", { ...ask, piece, at });
        const inside = what === "inside" ? { infill: brush.infill, walls: brush.walls, pattern: brush.pattern } : {};
        setExtras((x) => ({ ...x, dabs: [...x.dabs, { ...spot, what, r, ...inside }] }));
      } catch (e) { say((e as Error).message, true); }
    };
    v.onFace = (body, down) => { setChosen(body); void lay(body, { down }); };
  });
  /** What a slice is asked for: the plate, or a tuning print made from a piece of it. */
  const job = tune ? { ...ask, tune, ...(chosen >= 0 && { piece: chosen }) } : ask;
  return {
    lists, setLists: (l: Lists) => setLists(l), job, plan, plate, error, chosen, picking, solid, setSolid, choice, put, lay, ask,
    extras, setExtras: (v: Partial<Extras>) => setExtras((x) => ({ ...x, ...v })),
    sheet, setSheet: (n: number) => { setSheet(n); setSolid(true); },
    brush, setBrush: (b: Brush | null) => { setBrush(b); if (b) { setPicking(false); setSolid(true); } },
    tune, setTune,
    // Choosing and picking happen on the pieces, so those have to be on show.
    setChosen: (i: number) => { setChosen(i); if (i >= 0) setSolid(true); },
    setPicking: (now: boolean) => { setPicking(now); if (now) { setBrush(null); setSolid(true); } },
    setScale: (scale: number) => setPlan((p) => ({ ...p, scale })),
    setApart: (apart: boolean) => { setChosen(-1); setPlan((p) => ({ ...p, apart })); },
    /** Leave out the copies that found no room. */
    onlyWhatFits: () => plate?.bodies.forEach((b) => { if (b.left) put(b.key, { copies: choice(b.key).copies - b.left }); }),
    /** A new model starts with nothing chosen. */
    reset: () => { setPlan(FRESH); setChosen(-1); setPicking(false); setExtras(PLAIN); setSheet(0); setBrush(null); setTune(null); },
    /** How a saved project was laid out. Anything it does not know yet gets its plain value. */
    take: (p: Plan, x?: Partial<Extras>) => { setPlan({ ...FRESH, ...p }); setExtras({ ...PLAIN, ...x }); setChosen(-1); setPicking(false); setSheet(0); setBrush(null); setTune(null); },
    /** Call as a slice starts; `moved` and `stale` then say whether it still counts. */
    began: () => { setSliced(`${where}\n${all}`); setSolid(false); setPicking(false); setBrush(null); },
    moved: !sliced.startsWith(where + "\n"),
    stale: sliced !== `${where}\n${all}`,
  };
}
export type Bed = ReturnType<typeof usePlate>;
