import type { PageProps } from "../types";

export function Scope({ design }: PageProps) {
  return <p className="note">{design.name}</p>;
}
