import type { ReactNode } from "react";

const icon = (d: ReactNode) => (
  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{d}</svg>
);
export const Icons = {
  pen: icon(<><path d="M4 20l1.200-4.800L16.500 4a2 2 0 0 1 2.800 0l.7.7a2 2 0 0 1 0 2.800L8.800 18.800z" /><path d="m14.500 6 3.500 3.500" /></>),
  cube: icon(<><path d="m12 3 8 4.5v9L12 21l-8-4.5v-9z" /><path d="m4 7.5 8 4.5 8-4.5M12 12v9" /></>),
  layers: icon(<><path d="m12 4 9 4.5-9 4.5-9-4.5z" /><path d="m3 12.5 9 4.5 9-4.5M3 16.5 12 21l9-4.5" /></>),
  wind: icon(<><path d="M3 8h11a2.5 2.5 0 1 0-2.4-3.2M3 12h16a2.5 2.5 0 1 1-2.4 3.2M3 16h8a2.3 2.3 0 1 1-2.2 3" /></>),
  file: icon(<><path d="M13 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9z" /><path d="M13 3v6h6" /></>),
  open: icon(<path d="M4 19V6a2 2 0 0 1 2-2h3l2 2.5h7a2 2 0 0 1 2 2V10M4 19l2.4-7.2A2 2 0 0 1 8.300 10.400H20.500a1.500 1.500 0 0 1 1.400 2L20 18a2 2 0 0 1-1.900 1.300z" />),
  save: icon(<><path d="M12 4v11m0 0 4-4m-4 4-4-4" /><path d="M5 19h14" /></>),
  undo: icon(<path d="M8 5 4 9l4 4M4 9h10a5.500 5.500 0 0 1 0 11h-3" />),
  redo: icon(<path d="m16 5 4 4-4 4M20 9H10a5.500 5.500 0 0 0 0 11h3" />),
  home: icon(<><path d="m12 3 8 4.500v9L12 21l-8-4.500v-9z" /></>),
  front: icon(<><rect x="4" y="7" width="13" height="13" rx="1.500" fill="currentColor" fillOpacity=".55" /><path d="m4 7 3-3h13l-3 3M20 4v13l-3 3" /></>),
  right: icon(<><rect x="4" y="7" width="13" height="13" rx="1.500" /><path d="m4 7 3-3h13l-3 3" /><path d="M20 4v13l-3 3V7z" fill="currentColor" fillOpacity=".55" /></>),
  top: icon(<><rect x="4" y="7" width="13" height="13" rx="1.500" /><path d="m4 7 3-3h13l-3 3z" fill="currentColor" fillOpacity=".55" /><path d="M20 4v13l-3 3" /></>),
  cut: icon(<><path d="M12 3v18" strokeDasharray="2.500 2.500" /><path d="M9 6H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h3" /><path d="M15 6h3a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-3" opacity=".45" /></>),
  sun: icon(<><circle cx="12" cy="12" r="4" /><path d="M12 3v1.500M12 19.500V21M3 12h1.500M19.500 12H21M5.600 5.600l1.100 1.100M17.300 17.300l1.100 1.100M5.600 18.400l1.100-1.100M17.300 6.700l1.100-1.100" /></>),
  moon: icon(<path d="M20 14.500A8 8 0 0 1 9.500 4a8 8 0 1 0 10.500 10.500z" />),
  send: icon(<path d="M12 19V5m0 0-6 6m6-6 6 6" />),
  stop: icon(<rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor" />),
  spark: icon(<path d="M12 4c.6 4.400 3.600 7.400 8 8-4.400.6-7.400 3.600-8 8-.6-4.400-3.600-7.400-8-8 4.400-.6 7.400-3.600 8-8z" />),
  trash: icon(<path d="M5 7h14M10 7V5h4v2M7 7l1 13h8l1-13" />),
  person: icon(<><circle cx="12" cy="8.500" r="3.500" /><path d="M5 20c.8-3.600 3.500-5.500 7-5.500s6.200 1.900 7 5.500" /></>),
  printer: icon(<><rect x="4" y="4" width="16" height="16" rx="2.500" /><path d="M4 8h16M12 8v4m-2 0h4l-1 2.500h-2zM8 17h8" /></>),
  refresh: icon(<path d="M19 12a7 7 0 1 1-2-4.900M19 4v4h-4" />),
  check: icon(<path d="m5 12.500 4.500 4.500L19 7.500" />),
  warn: icon(<path d="M12 9v4.500m0 3v.1M12 4 2.800 19.500h18.400z" />),
};
