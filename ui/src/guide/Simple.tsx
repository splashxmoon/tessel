import { Icons } from "@/components/icons";
import { RibbonBar } from "@/components/RibbonBar";
import { Tooltip } from "@/components/ui/tooltip";
import type { Tools } from "@/components/Tools";
import { toolOf } from "@/lib/tools";
import { guide } from "./store.ts";

/** The tools that cover most parts. A short name under each, so nobody has to guess an icon. */
const GROUPS: [string, [id: string, short: string][]][] = [
  ["Create", [["SKETCH", "Sketch"], ["BOX", "Box"], ["CYLINDER", "Cylinder"]]],
  ["Shape", [["PRESSPULL", "Pull"], ["HOLE", "Hole"], ["FILLET", "Round"], ["SHELL", "Shell"]]],
  ["Combine", [["UNION", "Join"], ["SUBTRACT", "Cut"]]],
  ["Arrange", [["MOVE", "Move"], ["COPY", "Copy"]]],
];
/** Few tools with their names. The rest are one click away, and a tool started from the search still works. */
export function SimpleRibbon({ t, locked }: { t: Tools; locked: boolean }) {
  return (
    <RibbonBar label="Tools" counts={[...GROUPS.map(([, l]) => l.length * 3), 3]}>
      {GROUPS.map(([g, l]) => <div key={g} role="group" aria-label={g} className="simple-group">{l.map(([id, short]) => {
        const x = toolOf(id), label = x?.label ?? "Sketch";
        return <Tooltip key={id} content={x ? x.about : "Draw on a plane or a flat face"} shortcut={x ? x.short[0] ?? id : "SK"}>
          <button className="simple-tool" aria-label={label} aria-pressed={x ? t.tool?.id === id : undefined} disabled={locked} onClick={() => (x && t.tool?.id === id ? t.close() : t.start(id))}><i aria-hidden="true">{x ? Icons[x.icon as "cube"] : Icons.pen}</i><span>{short}</span></button>
        </Tooltip>;
      })}</div>)}
      <div role="group" aria-label="Layout" className="simple-group"><Tooltip content="Show every tool. Settings brings this short row back"><button className="simple-tool" aria-label="All tools" onClick={() => guide.set({ layout: "full" })}><i aria-hidden="true">{Icons.more}</i><span>All</span></button></Tooltip></div>
    </RibbonBar>
  );
}
