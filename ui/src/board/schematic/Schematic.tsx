import type { PageProps } from "../types";

export function Schematic({ design }: PageProps) {
  return <p className="note">{design.name}</p>;
}
