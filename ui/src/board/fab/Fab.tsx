import type { PageProps } from "../types";

export function Fab({ design }: PageProps) {
  return <p className="note">{design.name}</p>;
}
