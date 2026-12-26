/** The diagram's icons. */
const svg = (d: string, fill = "") => <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={d} />{fill && <path d={fill} fill="currentColor" stroke="none" />}</svg>;
const dot = (x: number, y: number, r = 1.9) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
export const ART = {
  part: svg("M2 12h4M18 12h4M6 8h12v8H6z"), wire: svg("M4 18h8V6h8", dot(4, 18) + dot(20, 6)), label: svg("M3 12l4-5h14v10H7zM11 12h6"), supply: svg("M12 20V8M6 8h12M9.500 4h5"), ground: svg("M12 3v9M5 12h14M8 16h8M10.500 20h3"),
  note: svg("M5 6h14M5 11h14M5 16h8"), turn: svg("M19 12a7 7 0 1 1-2.500-5.400M17 3v4h-4"), mirror: svg("M12 3v18M9 7 3 18h6zM15 7l6 11h-6z"), move: svg("M12 3v18M3 12h18M9.500 5.500 12 3l2.500 2.500M9.500 18.500 12 21l2.500-2.500M5.500 9.500 3 12l2.500 2.500M18.500 9.500 21 12l-2.500 2.500"),
  copy: svg("M9 9h11v11H9zM15 9V4H4v11h5"), trash: svg("M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"), layout: svg("M3 5h6v5H3zM15 4h6v5h-6zM15 15h6v5h-6zM9 7h6M12 7v10.500h3"), number: svg("M9 4 7 20M17 4l-2 16M4 9h16M3.500 15h16"),
  fit: svg("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"), plus: svg("M12 6v12M6 12h12"), minus: svg("M6 12h12"), more: svg("", dot(6, 12, 1.4) + dot(12, 12, 1.4) + dot(18, 12, 1.4)), warn: svg("M12 4 2.500 20h19zM12 10v4.500", dot(12, 17.300, 1)),
};
