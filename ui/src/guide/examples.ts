/** What each example is, in a line, and the words it is looked for by. The names are those of EXAMPLES in src/api.rs. */
export const ABOUT: Record<string, { about: string; words: string }> = {
  "Phone stand": { about: "One piece, prints without supports", words: "holder dock desk tablet charging mobile" },
  "Shelf bracket": { about: "Two of them hold 20 kg", words: "wall support mount angle books corner" },
  "Headphone hook": { about: "Hangs under a desk", words: "hanger holder headset wall coat key bag" },
  "Raspberry Pi case": { about: "Base and lid, with vents", words: "enclosure box computer board cover arduino electronics" },
  "Drawer bin": { about: "Rooms for small parts, 42 mm grid", words: "gridfinity storage box tray organiser organizer container screws divider" },
  "Vacuum hose adapter": { about: "Joins two sizes of hose", words: "pipe reducer coupling connector dust tube fitting nozzle" },
  "Bike light clamp": { about: "Two halves and two screws", words: "handlebar mount holder bicycle camera tube bar ring" },
  "LED heat sink": { about: "Fins sized by a heat check", words: "cooler cooling radiator lamp thermal aluminium" },
  "Crank press": { about: "A motor, a rod and a ram that move", words: "mechanism slider piston linkage motion engine machine" },
  "Electronics box": { about: "Screw posts and a lid", words: "enclosure case cover container project" },
  "Gear pair": { about: "Two spur gears that mesh", words: "cog wheel transmission teeth" },
  "Gyroid heat exchanger": { about: "Only a printer can make it", words: "lattice cooler pipe porous" },
  "Motor bracket": { about: "For a NEMA 17, with belt slots", words: "stepper mount plate holder" },
  "Bearing block": { about: "Seat for a 608 bearing", words: "pillow shaft support housing mount" },
  "Flanged pipe bend": { about: "DN50 flanges on a 90° elbow", words: "tube fitting plumbing elbow" },
  "Propeller": { about: "Three blades with a true pitch", words: "fan rotor drone boat screw blade" },
  "Aircraft wing": { about: "Both halves, and its figures", words: "plane airfoil glider spar" },
  "Wing section": { about: "For the wind tunnel", words: "airfoil aerofoil lift drag" },
  "Car body": { about: "Change the slopes, see the drag", words: "vehicle aerodynamics toy model" },
};
const all = import.meta.glob("./pictures/*.webp", { eager: true, query: "?url", import: "default" }) as Record<string, string>;
/** The address of a picture in this folder, by the name of an example or the id of a tool. */
export const pictureOf = (name: string): string | undefined => all[`./pictures/${name.toLowerCase().replace(/\W+/g, "-")}.webp`];
export const toolPicture = (id: string): string | undefined => all[`./pictures/tool-${id.toLowerCase()}.webp`];
