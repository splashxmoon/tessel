/** The board page's icons. */
import type { ReactNode } from "react";
import { dot, svg } from "@/draft/art";

export const ART: Record<string, ReactNode> = {
  select: svg("M6 4l12 7.500-5.200 1.300L10 18z"), measure: svg("M4 15 15 4l5 5L9 20zM8 11l2 2M11 8l2 2M14 5.500l1.500 1.500"),
  size: svg("M4 8h11v11H4zM4 4h11M4 3v2M15 3v2M19 8v11M18 8h2M18 19h2"), edge: svg("M5 6h9l5 5v7H5z", dot(5, 6) + dot(19, 11) + dot(5, 18)),
  cut: svg("M4 5h16v14H4zM9 9.500h6v5H9z"), hole: svg("M4 12a8 8 0 1 0 16 0a8 8 0 1 0-16 0M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0"),
  route: svg("M5 18h4l7-8h3", dot(5, 18, 2.4) + dot(19, 10, 2.4)), via: svg("M5 12a7 7 0 1 0 14 0a7 7 0 1 0-14 0M9.500 12a2.500 2.500 0 1 0 5 0a2.500 2.500 0 1 0-5 0M12 2v3M12 19v3"),
  zone: svg("M4 7l6-3 10 4-2 11H6zM7 15l7-8M10 18l7-8"), text: svg("M6 6h12M12 6v13M9 19h6"),
  turn: svg("M6 9a7 7 0 1 1-1 5M6 4v5h5"), flip: svg("M12 3v18M9 7 4 17h5zM15 7l5 10h-5z"), hold: svg("M7 11V8a5 5 0 0 1 10 0v3M6 11h12v8H6z"),
  lay: svg("M4 5h9v14H4zM16 6h4v4h-4zM16 14h4v4h-4z"), align: svg("M4 4v16M7 6h11v4H7zM7 14h7v4H7z"),
  place: svg("M4 5h6v5H4zM14 14h6v5h-6zM13 7h4v4M11 17H7v-4"), auto: svg("M4 18h4l4-5M12 13V6h7", dot(4, 18) + dot(19, 6) + dot(12, 13)),
  check: svg("M4 5h16v14H4zM8 12l3 3 5-6"), fit: svg("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"),
  left: svg("M4 4v16M7 6h11v4H7zM7 14h7v4H7z"), right: svg("M20 4v16M6 6h11v4H6zM10 14h7v4h-7z"), top: svg("M4 4h16M6 7h4v11H6zM14 7h4v7h-4z"), bottom: svg("M4 20h16M6 6h4v11H6zM14 10h4v7h-4z"),
  centre: svg("M12 3v18M6 6h12v4H6zM8 14h8v4H8z"), middle: svg("M3 12h18M6 6h4v12H6zM14 8h4v8h-4z"), across: svg("M4 4v16M20 4v16M9.500 7h5v10h-5z"), down: svg("M4 4h16M4 20h16M7 9.500h10v5H7z"),
  eye: svg("M3 12s3.500-6 9-6 9 6 9 6-3.500 6-9 6-9-6-9-6zM12 14.500a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5z"), shut: svg("M4 5l16 14M9.500 6.400A9 9 0 0 1 12 6c5.500 0 9 6 9 6a16 16 0 0 1-2.600 3.200M6.300 8.200A15 15 0 0 0 3 12s3.500 6 9 6a9 9 0 0 0 3-.5"),
};
