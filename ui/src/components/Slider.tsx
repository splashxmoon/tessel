import { useEffect, useRef, useState } from "react";
import { Tooltip } from "@/components/ui/tooltip";
import { Icons } from "./icons";

type Props = {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  disabled?: boolean;
  /** Where it began: offers the way back once it has moved. */
  origin?: number;
  id?: string;
  /** While dragging. */
  onLive?: (v: number) => void;
  /** When let go, or typed. */
  onCommit: (v: number) => void;
};

/** A dimension: drag it, use the arrow keys, or type the number. */
export function Slider({ label, value, min, max, step, unit, disabled, origin, id, onLive, onCommit }: Props) {
  const s = step ?? nice((max - min) / 200);
  const digits = Math.max(0, -Math.floor(Math.log10(s) + 1e-9));
  const [live, setLive] = useState(value);
  const [text, setText] = useState<string | null>(null);
  const held = useRef(false);
  const last = useRef(value);
  useEffect(() => {
    if (!held.current) setLive(value);
    last.current = value;
  }, [value]);
  const done = (v: number) => {
    held.current = false;
    if (v !== last.current) {
      last.current = v;
      onCommit(v);
    }
  };
  const typed = () => {
    const v = parseFloat((text ?? "").replace(",", "."));
    setText(null);
    if (!Number.isFinite(v)) return;
    const c = Math.min(max, Math.max(min, v));
    setLive(c);
    done(c);
  };
  return (
    <div className="slider" data-disabled={disabled || undefined}>
      <span className="slider-label">{label}</span>
      <span className="slider-value">
        {origin !== undefined && !disabled && Math.abs(origin - value) > s / 100 && (
          <Tooltip content={`Back to ${origin.toFixed(digits)}`}><button className="slider-back" aria-label={`Set ${label} back to ${origin}`} onClick={() => onCommit(origin)}>{Icons.undo}</button></Tooltip>
        )}
        <input
          id={id}
          aria-label={`${label} value`}
          value={text ?? live.toFixed(digits)}
          disabled={disabled}
          inputMode="decimal"
          onFocus={(e) => { setText(live.toFixed(digits)); requestAnimationFrame(() => e.target.select()); }}
          onChange={(e) => setText(e.target.value)}
          onBlur={typed}
          onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") setText(null); }}
          style={{ width: `${Math.max(2, (text ?? live.toFixed(digits)).length)}ch` }}
        />
        {unit && <i>{unit}</i>}
      </span>
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        step={s}
        value={live}
        disabled={disabled}
        style={{ "--at": `${((live - min) / Math.max(1e-9, max - min)) * 100}%` } as React.CSSProperties}
        onChange={(e) => { held.current = true; const v = +e.target.value; setLive(v); onLive?.(v); }}
        onPointerUp={(e) => done(+e.currentTarget.value)}
        onKeyUp={(e) => done(+e.currentTarget.value)}
        onBlur={(e) => held.current && done(+e.currentTarget.value)}
      />
    </div>
  );
}

function nice(x: number) {
  const p = 10 ** Math.floor(Math.log10(Math.max(x, 1e-6)));
  return [1, 2, 5, 10].map((k) => k * p).find((k) => k >= x * 0.999) ?? p;
}
