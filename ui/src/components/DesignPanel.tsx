import { useState } from "react";
import { SegmentedControl } from "@/components/ui/segmented-control";
import type { ModelInfo, Param } from "@/lib/api";
import { Editor } from "./Editor";
import { Slider } from "./Slider";

type Props = {
  model: ModelInfo | null;
  script: string;
  error: string | null;
  locked: boolean;
  language: string;
  onScript: (s: string) => void;
  onLive: (p: Param, v: number) => void;
  onCommit: (p: Param, v: number) => void;
};

export function DesignPanel({ model, script, error, locked, language, onScript, onLive, onCommit }: Props) {
  const [tab, setTab] = useState<"sizes" | "script" | "help">("sizes");
  const line = error?.match(/line (\d+)/)?.[1];
  const size = model && model.max.map((v, i) => v - model.min[i]);
  return (
    <section className="panel side" data-wide={tab !== "sizes" || undefined} aria-label="Design">
      <header className="panel-head" data-tauri-drag-region="deep">
        <SegmentedControl aria-label="Design view" size="sm" fullWidth value={tab} onChange={setTab}
          options={[{ value: "sizes", label: "Sizes" }, { value: "script", label: "Script" }, { value: "help", label: "Reference" }]} />
      </header>
      {tab === "sizes" && (
        <div className="panel-body">
          {locked && <p className="note">The agent is working. You can look around; editing opens again when it is done.</p>}
          {model?.params.length ? (
            <div className="group">
              {model.params.map((p) => (
                <Slider key={p.name} label={cap(p.name)} value={p.value} min={p.min} max={p.max} step={p.whole ? 1 : undefined} disabled={locked}
                  onLive={(v) => onLive(p, v)} onCommit={(v) => onCommit(p, v)} />
              ))}
            </div>
          ) : model && (
            <p className="note">This model has no adjustable sizes. Ask the agent to add some, or write <code>param("width", 40.0, 10.0, 90.0)</code> in the script.</p>
          )}
          {model && size && (
            <>
              <h3>Model</h3>
              <dl className="facts">
                <div><dt>Size</dt><dd>{size.map((v) => v.toFixed(1)).join(" × ")} mm</dd></div>
                <div><dt>Volume</dt><dd>{(model.volume / 1000).toFixed(1)} cm³</dd></div>
                {model.parts.map((p) => (
                  <div key={p.name}><dt><i className="swatch" style={{ background: `rgb(${p.color.join(" ")})` }} />{cap(p.name)}</dt><dd>{p.triangles.toLocaleString()} faces</dd></div>
                ))}
              </dl>
              {model.log.length > 0 && <pre className="log">{model.log.join("\n")}</pre>}
            </>
          )}
        </div>
      )}
      {tab === "script" && <Editor value={script} onChange={onScript} line={line ? +line : null} readOnly={locked} />}
      {tab === "help" && <pre className="panel-body reference">{language}</pre>}
    </section>
  );
}
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
