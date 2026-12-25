import { useEffect, useRef, useState, type RefObject } from "react";
import { bin, call, type Check, type Machine, type Prefs, type Vec3 } from "./api";
import type { Viewport } from "./viewport";

export type Turn = [Vec3, Vec3, Vec3];
export type Choice = { copies: number; turn: Turn };
/** How the model is printed. It never touches the script. */
export type Plan = { pieces: Record<string, Choice>; scale: number; apart: boolean };
export type Spot = { body: number; x: number; y: number; quarter: boolean };
export type Body = { key: string; name: string; colors: Vec3[]; size: Vec3 | null; left: number };
export type Plate = { bodies: Body[]; check: Check; fits_at: number; spots: Spot[] };
export type Lay = "best" | { down: Vec3 } | { turn: [number, number] };
export const UPRIGHT: Turn = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const FRESH: Plan = { pieces: {}, scale: 1, apart: false };
export const upright = (t: Turn) => t.every((r, i) => r.every((v, j) => Math.abs(v - UPRIGHT[i][j]) < 1e-9));
/** Whether two lists of numbers or settings are the same. */
const mark = (...v: unknown[]) => JSON.stringify(v);

type Around = { rev: number; on: boolean; prefs: Prefs; machine: Machine | undefined; view: RefObject<Viewport | null>; say: (t: string, bad?: boolean) => void };

/** The bed: what is on it, how it lies, and whether the slice still matches. */
export function usePlate({ rev, on, prefs, machine, view, say }: Around) {
  const [plan, setPlan] = useState<Plan>(FRESH);
  const [plate, setPlate] = useState<Plate | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [chosen, setChosen] = useState(-1);
  const [picking, setPicking] = useState(false);
  const [sliced, setSliced] = useState("");
  /** The pieces are on show, not the layers they were sliced into. */
  const [solid, setSolid] = useState(false);
  const turn = useRef(0);
  const ask = { plan, machine: prefs.machine, material: prefs.material, settings: prefs.slice };
  // What moves plastic about, and what only changes how it is laid down.
  const where = mark(rev, plan, prefs.machine), all = mark(where, prefs.material, prefs.slice);
  const { supports, brim } = prefs.slice;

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
  }, [on, where, prefs.material, supports, brim]); // eslint-disable-line
  const several = (plate?.bodies.length ?? 0) > 1;
  useEffect(() => { view.current?.plate.choose(several ? chosen : -1); }, [chosen, several, plate]); // eslint-disable-line
  useEffect(() => { view.current?.plate.pick(picking && on); }, [picking, on]); // eslint-disable-line
  useEffect(() => { if (!on) setPicking(false); }, [on]);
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
    v.onFace = (body, down) => { setChosen(body); void lay(body, { down }); };
  });
  return {
    plan, plate, error, chosen, picking, solid, setSolid, choice, put, lay, ask,
    // Choosing and picking happen on the pieces, so those have to be on show.
    setChosen: (i: number) => { setChosen(i); if (i >= 0) setSolid(true); },
    setPicking: (now: boolean) => { setPicking(now); if (now) setSolid(true); },
    setScale: (scale: number) => setPlan((p) => ({ ...p, scale })),
    setApart: (apart: boolean) => { setChosen(-1); setPlan((p) => ({ ...p, apart })); },
    /** Leave out the copies that found no room. */
    onlyWhatFits: () => plate?.bodies.forEach((b) => { if (b.left) put(b.key, { copies: choice(b.key).copies - b.left }); }),
    /** A new model starts with nothing chosen. */
    reset: () => { setPlan(FRESH); setChosen(-1); setPicking(false); },
    /** The way a project was last laid out. */
    take: setPlan,
    /** Call as a slice starts; `moved` and `stale` then say whether it still counts. */
    began: () => { setSliced(`${where}\n${all}`); setSolid(false); setPicking(false); },
    moved: !sliced.startsWith(where + "\n"),
    stale: sliced !== `${where}\n${all}`,
  };
}
export type Bed = ReturnType<typeof usePlate>;
