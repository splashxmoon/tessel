import { useEffect, useState, useSyncExternalStore } from "react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { call } from "@/lib/api";
import { lasted, SLOW, waiting } from "./waiting.ts";

/** Says that the model is being built once that takes longer than a moment, and lets a person stop it. */
export function Waiting() {
  const since = useSyncExternalStore(waiting.subscribe, waiting.get), [now, setNow] = useState(0);
  useEffect(() => {
    if (since === null) return;
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, [since]);
  if (since === null || now - since < SLOW) return null;
  return (
    <div className="waiting">
      <Spinner size={16} /><p role="status">Building the model</p><time>{lasted(now - since)}</time>
      <Button size="sm" variant="secondary" onClick={() => { waiting.halt(); void call("build_stop"); }}>Stop</Button>
    </div>
  );
}
