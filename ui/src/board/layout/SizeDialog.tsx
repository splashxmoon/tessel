import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { TextField } from "@/components/ui/text-field";
import type { Design } from "../types";
import * as E from "./edits";
import { boxOf, read, show, type Unit } from "./geom";
import type { Shapes } from "./world";

/** The board as a rectangle: its size, its corners and a screw hole in each. */
export function SizeDialog({ open, onClose, design, shapes, unit, onDone }: { open: boolean; onClose: () => void; design: Design; shapes: Shapes; unit: Unit; onDone: (d: Design, label: string) => void }) {
  const [f, setF] = useState({ wide: "", high: "", corner: "", holes: false, across: "", room: "" }), ring = design.board.outline[0], own = !!ring && !E.cornerOf(design);
  useEffect(() => { if (!open) return; const b = ring && boxOf(ring), s = (n: number) => show(n, unit, 2); setF({ wide: s(b ? b[2] - b[0] : 50), high: s(b ? b[3] - b[1] : 40), corner: s(b ? (E.cornerOf(design)?.corner ?? 0) : 2), holes: false, across: s(3.2), room: s(4) }); }, [open]); // eslint-disable-line
  const mm = (k: "wide" | "high" | "corner" | "across" | "room") => read(f[k], unit), good = mm("wide") > 0 && mm("high") > 0 && mm("corner") >= 0 && (!f.holes || (mm("across") > 0 && mm("room") > 0));
  const done = () => { if (!good) return; let d = E.resize(design, mm("wide"), mm("high"), mm("corner")); if (f.holes) d = E.corners(d, mm("across"), mm("room")); onDone(d, ring ? "Changed the size of the board" : "Set the size of the board"); };
  const field = (k: "wide" | "high" | "corner" | "across" | "room", label: string) => <TextField label={`${label} (${unit})`} value={f[k]} inputMode="decimal" onChange={(e) => setF({ ...f, [k]: e.target.value })} onKeyDown={(e) => { if (e.key === "Enter") done(); }} />;
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title="Size of the board" size="sm" footer={<>{design.parts.some((p) => p.place) && <Button variant="secondary" onClick={() => onDone(E.wrap(design, shapes, 2, Math.max(0, mm("corner") || 0)), "Fitted the board to its parts")}>Fit to the parts</Button>}<Button disabled={!good} onClick={done}>Set the size</Button></>}>
      <div className="board-form">
        {field("wide", "Width")}{field("high", "Height")}{field("corner", "Corner radius")}<span />
        <Switch label="A screw hole in each corner" checked={f.holes} onChange={(e) => setF({ ...f, holes: e.target.checked })} />
        {f.holes && <>{field("across", "Hole across")}{field("room", "In from each side")}</>}
        {own && <p className="note small">The edge was drawn by hand. Setting a size makes it a rectangle.</p>}
      </div>
    </Dialog>
  );
}
