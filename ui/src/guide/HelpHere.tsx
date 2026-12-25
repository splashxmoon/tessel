import { useEffect, useRef, useState } from "react";
import { Kbd } from "@/components/ui/kbd";
import { toolPicture } from "./examples.ts";
import { helpFor, type Help } from "./help.ts";

const CONTROL = "button, a[href], input, select, textarea, [role=button], [role=radio], [role=option], [role=slider], [role=switch], [role=combobox], [role=separator], [role=tab], [role=menuitem]";
const text = (id: string | null) => (id ?? "").split(/\s+/).map((i) => (i && document.getElementById(i)?.textContent?.trim()) || "").filter(Boolean).join(" ");
function read(el: HTMLElement) {
  const i = el as HTMLInputElement, label = i.labels?.[0]?.textContent?.trim();
  const role = el.getAttribute("role") ?? (el.tagName === "INPUT" ? { range: "slider", checkbox: "checkbox", radio: "radio" }[i.type] ?? "textbox" : el.tagName === "SELECT" ? "combobox" : el.tagName === "TEXTAREA" ? "textbox" : "button");
  // The line under a setting says more than its name.
  return { name: el.getAttribute("aria-label") || text(el.getAttribute("aria-labelledby")) || label || el.textContent?.trim().slice(0, 60) || i.placeholder || "", role, said: text(el.getAttribute("aria-describedby")) || el.title || "", off: i.disabled || el.getAttribute("aria-disabled") === "true" };
}

/** Point at anything and press ?, or hold it: what the thing does, in place. */
export function HelpHere({ onKeys }: { onKeys: () => void }) {
  const [on, setOn] = useState<{ help: Help; at: DOMRect } | null>(null), box = useRef<HTMLDivElement>(null), live = useRef({ on, onKeys });
  live.current = { on, onKeys };
  useEffect(() => {
    let mouse: Element | null = null, since = 0, byKey = false;
    const move = (e: PointerEvent) => { mouse = e.target as Element; byKey = false; };
    const typing = (el: Element | null) => !!el && (/TEXTAREA|SELECT/.test(el.tagName) || (el.tagName === "INPUT" && !/range|checkbox|radio/.test((el as HTMLInputElement).type)) || (el as HTMLElement).isContentEditable);
    const down = (e: KeyboardEvent) => {
      if (live.current.on && e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); return setOn(null); }
      const ask = e.key === "F1" || (e.key === "?" && !e.metaKey && !e.ctrlKey && !typing(document.activeElement));
      if (!ask) { if (e.key === "Tab") { byKey = true; setOn(null); } return; }
      if (e.repeat) { if (live.current.on) { e.preventDefault(); e.stopImmediatePropagation(); } return; }
      if (live.current.on) { e.preventDefault(); e.stopImmediatePropagation(); return setOn(null); }
      const own = document.activeElement?.closest?.<HTMLElement>(CONTROL) ?? null, under = mouse?.isConnected ? mouse.closest<HTMLElement>(CONTROL) ?? mouse.closest("label")?.querySelector<HTMLElement>(CONTROL) ?? null : null;
      const el = byKey ? own ?? under : under ?? (e.key === "F1" ? own : null), help = el && helpFor(read(el));
      if (!el || !help) { if (e.key === "F1") { e.preventDefault(); live.current.onKeys(); } return; }
      e.preventDefault(); e.stopImmediatePropagation();
      since = performance.now();
      setOn({ help, at: (el.closest("label") ?? el).getBoundingClientRect() });
    };
    // Held, it goes when the key does; tapped, it stays.
    const up = (e: KeyboardEvent) => { if (since && (e.key === "?" || e.key === "F1" || e.key === "/" || e.key === "Shift")) { if (performance.now() - since > 450) setOn(null); since = 0; } };
    const press = () => setOn(null);
    addEventListener("pointermove", move, true); addEventListener("keydown", down, true); addEventListener("keyup", up, true); addEventListener("pointerdown", press, true); addEventListener("resize", press);
    return () => { removeEventListener("pointermove", move, true); removeEventListener("keydown", down, true); removeEventListener("keyup", up, true); removeEventListener("pointerdown", press, true); removeEventListener("resize", press); };
  }, []);
  // Above everything, also above an open window.
  useEffect(() => { const b = box.current; if (on && b?.showPopover && !b.matches(":popover-open")) try { b.showPopover(); } catch { /* it still shows, only not over a window */ } }, [on]);
  if (!on) return null;
  const { help, at } = on, wide = 268, left = Math.max(12, Math.min(innerWidth - wide - 12, at.left + at.width / 2 - wide / 2)), below = at.bottom + 250 < innerHeight, pic = help.tool && toolPicture(help.tool);
  return (
    <div ref={box} popover="manual" className="help-here" role="status" style={{ left, width: wide, ...(below ? { top: at.bottom + 8 } : { bottom: innerHeight - at.top + 8 }) }}>
      {pic && <img src={pic} alt="" />}
      <p><b>{help.name}</b>{help.keys && <Kbd keys={help.keys} />}</p>
      <p>{help.about}</p>
      {help.how && <p>{help.how}</p>}
    </div>
  );
}
