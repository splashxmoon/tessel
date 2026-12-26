/** What a control is for, in plain words, by the name it has for a screen reader. */
import { LOOKS, TOOLS, type Need } from "../lib/tools.ts";

export type Help = { name: string; about: string; /** What to do with it. */ how?: string; keys?: string; /** The tool whose picture shows it. */ tool?: string };
/** Name, what it does, keys, and a tool's picture. */
const CONTROLS: Record<string, [about: string, keys?: string, tool?: string]> = {
  "Sketch": ["Draw a flat outline on a plane or a face, then pull it up into a solid.", "SK", "SKETCH"],
  "Choose parts": ["Clicks choose whole parts, to move, copy or join them."], "Choose pieces": ["Clicks choose one of the shapes a part was made of, such as a hole, to change or remove it.", "C"],
  "Choose faces": ["Clicks choose a face, to pull it, drill into it or sketch on it.", "A"], "Choose edges": ["Clicks choose edges, to round or bevel them.", "E"], "Choose corners": ["Clicks choose corners, middles and centres.", "K"],
  "Undo": ["Takes the last change back. All versions are kept under Versions.", "⌘Z"], "Redo": ["Puts back what undo took away.", "⇧⌘Z"],
  "Search everything": ["Finds any tool, size, file or example. The names used in Fusion, SolidWorks, Onshape and AutoCAD work too.", "⌘K"],
  "Settings": ["Light or dark, inches or millimetres, simple or full layout, keys and accounts."], "Side panel": ["Shows or hides the panel at the right, for more room.", "⌥⌘B"],
  "Show the agent": ["Shows the agent, who can build and change the model for you when you are signed in.", "⌘B"], "Hide the agent": ["Hides the agent, for more room. It keeps working.", "⌘B"],
  "Draft": ["Flat drawings with lines, dimensions and sheets, to print or send as DXF.", "⌘1"], "Design": ["The model in 3D: shapes, sizes and every step it was made by.", "⌘2"], "Electronics": ["Circuits and their boards: draw, lay out, test and make them.", "⌘3"], "Print": ["Lays the parts on the printer's bed, checks them and slices them into layers.", "⌘4"], "Simulate": ["Tests the design before it is made: strength, heat, movement and airflow.", "⌘5"],
  "Model": ["The sizes, parts and steps of the model."], "Script": ["The model as text. Whatever you do by hand is written here too."], "Versions": ["Every change so far, with a picture. Choose one to go back to it."], "Help": ["All words of the script language, to look up."],
  "Diagram": ["The circuit as a diagram: parts, and what is joined to what."], "Board": ["Where the parts stand on the board, and the copper between them."], "Test": ["Works out voltages and currents before anything is made."], "3D": ["The finished board as a solid, to build a case around."], "Make": ["The files a board maker asks for, and what to buy."],
  "Goals": ["What the design must do, such as its weight or how much it may bend, and whether it does."], "Motion": ["Moves the joints and says what each motor must give, and what collides."], "Airflow": ["Blows air or water past the model and works out the push on it."], "Engine": ["Estimates what a jet engine or a ducted fan gives, from its shape."], "Stress": ["Holds the part, pushes on it and shows where it is worked hardest."], "Explore": ["Tries many sets of sizes and keeps the best that meet your goals."],
  "Measure": ["Click two points, faces or edges to see how far apart they are.", "M"], "Look inside": ["Cuts the view open. The model itself is not changed.", "X", "SECTION"], "Overall sizes": ["Shows how wide, deep and high it is.", "D"], "Configurations": ["Sets of sizes for one model, such as small and large."],
  "Command": ["Type a tool by its name or its short form and press Return, such as BOX 40,30,10.", "/"], "Attach files": ["Gives the agent a picture, a drawing or a data sheet to work from."], "Slice": ["Works out the layers. Nothing is sent to a printer by this."],
  "Fit in view": ["Shows everything at once.", "F"], "Front": ["Looks from the front.", "1"], "Top": ["Looks from above.", "3"], "Right": ["Looks from the right.", "2"], "Style": ["How the model is drawn: with edges, plain, or see-through."], "Views": ["More sides to look from, and the views you saved."],
};
const NEEDS: Record<Need, string> = { none: "", part: "Click the part first, or after.", parts: "Click each of the parts.", face: "Click a face of the model.", edge: "Click one edge or several.", corner: "Click the corners.", place: "Click where it goes, or leave it where it stands." };
/** By what kind of control it is, for those that have no line of their own. */
const KINDS: Record<string, string> = {
  slider: "Drag it, use the arrow keys, or click the number and type one.", switch: "On or off, at once.", checkbox: "On or off, at once.", radio: "Choose one of these.", combobox: "Opens a list to choose from.", textbox: "Type a value and press Return.", separator: "Drag it, or use the arrow keys. Double-click for the usual width.", tab: "Shows this side of it.",
};
export type Seen = { name: string; role: string; /** Its own longer text: a title, or the text that describes it. */ said: string; off: boolean };

export function helpFor(c: Seen): Help | null {
  // "Press or pull: move a face in or out" is the name with its line; the name alone finds it.
  const name = c.name.split(/[:(]/)[0].trim();
  if (!name) return null;
  const off = c.off ? " It cannot be used right now." : "", t = TOOLS.find((x) => x.label === name);
  const own = CONTROLS[name];
  if (t && !(own && c.role === "radio")) return { name: t.label, about: `${t.about}.${off}`, how: `${NEEDS[t.need]}${t.need === "none" ? "" : " "}Return finishes it.`, keys: t.short[0] ?? t.id, tool: t.id };
  if (own) return { name, about: own[0] + off, keys: own[1], tool: own[2] };
  const l = LOOKS.find((x) => x.label === name && x.about);
  if (l) return { name, about: `${l.about}.${off}`, keys: l.short[0] };
  const said = c.said && c.said !== c.name ? c.said.replace(/([^.!?])$/, "$1.") : "";
  const about = [said, KINDS[c.role] ?? ""].filter(Boolean).join(" ");
  return { name: c.name, about: (about || "Click it, or press Return while it has the ring around it.") + off };
}
