import { useEffect, useState } from "react";
import { call } from "./api";
import type { SimId, SimPoll } from "./sim";

/** The last report of a test, fetched once when a new one is in. Null while there is none. */
export function useSim<T>(kind: SimId, sim: SimPoll | undefined, read: (report: never) => T | Promise<T>): T | null {
  const [got, setGot] = useState<{ rev: number; data: T } | null>(null), rev = sim?.done ? sim.rev : 0;
  useEffect(() => {
    if (!rev) return setGot(null);
    let off = false;
    void call<never>("sim_report", { kind }).then(read).then((data) => { if (!off) setGot({ rev, data }); }, () => { if (!off) setGot(null); });
    return () => { off = true; };
  }, [kind, rev]); // eslint-disable-line react-hooks/exhaustive-deps
  // The one before this is not this one's answer.
  return got && got.rev === rev ? got.data : null;
}
