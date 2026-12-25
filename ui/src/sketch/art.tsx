/** The signs of the sketch: one path each, for the buttons, the lists and beside the lines. */
import type { ReactNode } from "react";
import { ART as DRAFT, svg } from "../draft/art";
import { RULES } from "./model.ts";

export const SIGNS: Record<string, string> = {
  coincident: "M4 20 11 13M13 11l7-7M9.500 12a2.500 2.500 0 1 0 5 0a2.500 2.500 0 1 0-5 0", horizontal: "M4 12h16M4 8v8M20 8v8", vertical: "M12 4v16M8 4h8M8 20h8", parallel: "M6 19 12 5M12 19l6-14", perpendicular: "M12 4v15M5 19h14M12 14h5v5",
  tangent: "M4 19h16M6 13a6 6 0 1 0 12 0a6 6 0 1 0-12 0", equal: "M5 9h14M5 15h14", concentric: "M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0M8.500 12a3.500 3.500 0 1 0 7 0a3.500 3.500 0 1 0-7 0", midpoint: "M3 18h18M12 7l4.500 8h-9z",
  symmetric: "M12 3v18M4 8l4 4-4 4M20 8l-4 4 4 4", collinear: "M3 12h7M14 12h7M12 12h.01", fixed: "M7 11h10v9H7zM9 11V8a3 3 0 0 1 6 0v3", on: "M4 18C8 6 16 6 20 18M12 9h.01", offset: "M5 19V9a4 4 0 0 1 4-4h10M11 19v-6a2 2 0 0 1 2-2h6", shifted: "M4 9h6v6H4zM14 9h6v6h-6z", turned: "M19 12a7 7 0 1 1-2.500-5.400M17 3v4h-4",
};
const D = DRAFT as Record<string, ReactNode>;
export const ART: Record<string, ReactNode> = {
  LINE: D.LINE, RECTANGLE: D.RECTANG, CIRCLE: D.CIRCLE, ARC: D.ARC, POLYGON: D.POLYGON, ELLIPSE: D.ELLIPSE, SPLINE: D.SPLINE, POINT: D.POINT, TRIM: D.TRIM, EXTEND: D.EXTEND, OFFSET: D.OFFSET, FILLET: D.FILLET, MIRROR: D.MIRROR, ROW: D.ARRAYRECT, AROUND: D.ARRAYPOLAR, ERASE: D.ERASE, DIMENSION: D.DIMALIGNED,
  SLOT: svg("M8 7h8a5 5 0 0 1 0 10H8A5 5 0 0 1 8 7z"), PROJECT: svg("m12 3 7 4v7l-7 4-7-4V7zM5 21h14"), INTERSECT: svg("M3 15 9 8h12l-6 7zM12 3v5M12 15v6"), IMPORT: svg("M13 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9zM13 3v6h6M12 11v6M9.500 14.500 12 17l2.500-2.500"), GUIDE: svg("M3 21l3.500-3.500M9 15l1.500-1.500M13 11l3.500-3.500M19 5l2-2"),
  ...Object.fromEntries(Object.entries(RULES).map(([id, r]) => [id, svg(SIGNS[r.ask])])),
};
export const sign = (ask: string) => svg(SIGNS[ask] ?? "M4 6v12M20 6v12M4 12h16M7 9.500 4 12l3 2.500M17 9.500l3 2.500-3 2.500");
