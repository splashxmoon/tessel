import type { PageProps } from "../types";

export function Layout({ design }: PageProps) {
  return <p className="note">{design.name}</p>;
}
