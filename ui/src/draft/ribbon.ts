/** Where each command sits in the ribbon: the buttons on show, then the rest behind "More". */
import { COMMANDS } from "./commands.ts";

export const SHOWN: [title: string, groups: string[], buttons: string[]][] = [
  ["Draw", ["Draw"], ["LINE", "PLINE", "CIRCLE", "ARC", "RECTANG", "POLYGON", "ELLIPSE", "SPLINE", "XLINE", "HATCH"]],
  ["Modify", ["Modify"], ["MOVE", "COPY", "ROTATE", "SCALE", "MIRROR", "STRETCH", "TRIM", "EXTEND", "OFFSET", "FILLET", "CHAMFER", "ARRAY", "JOIN", "BREAK", "EXPLODE", "ERASE"]],
  ["Annotate", ["Annotate", "Tolerances", "Tables"], ["TEXT", "MTEXT", "LEADER", "DIM", "DIMLINEAR", "DIMRADIUS", "DIMTOL", "TOLERANCE", "AUTODIM"]],
  ["Layers", ["Layers"], ["LAYISO", "LAYOFF", "LAYMCUR", "MATCHPROP"]],
  ["Block", ["Block"], ["BLOCK", "INSERT"]],
  ["Tools", ["Inquiry", "Edit"], ["DIST", "AREA", "QSELECT", "SELECTSIMILAR"]],
  ["Sheet", ["Sheet", "File", "View", "Settings"], ["MAKEDRAWING", "LAYOUT", "PLOT"]],
  ["3D", ["Model views", "3D"], ["VIEWBASE", "VIEWSECTION", "EXTRUDE", "REVOLVE"]],
];
/** Commands behind a panel's More button, by group. */
export const more = (title: string): [string, string[]][] => { const [, groups, buttons] = SHOWN.find((s) => s[0] === title)!, seen = new Set(SHOWN.flatMap((s) => s[2])); return groups.map((g) => [g, Object.keys(COMMANDS).filter((n) => COMMANDS[n][1] === g && !buttons.includes(n) && !seen.has(n))] as [string, string[]]).filter(([, l]) => l.length); };
export const RIBBON = SHOWN.map(([title, , buttons]) => ({ title, buttons, more: more(title) }));
