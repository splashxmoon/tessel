/** What differs between a Mac and other computers in the words and keys of the window. */
type Nav = { platform?: string; userAgent?: string; userAgentData?: { platform?: string } };
const nav = (globalThis as { navigator?: Nav }).navigator;
export const isMac = !nav || /mac|iphone|ipad/i.test(nav.userAgentData?.platform || nav.platform || nav.userAgent || "mac");
/** "this Mac" there, "this computer" elsewhere. */
export const COMPUTER = isMac ? "Mac" : "computer";

const SIGNS: [string, string][] = [["⌃", "Ctrl"], ["⌘", "Ctrl"], ["⌥", "Alt"], ["⇧", "Shift"]];
/** Keys as this computer has them: "⇧⌘S" is "Ctrl+Shift+S" on Windows and Linux. */
export function keysOf(s: string, mac = isMac): string {
  if (mac) return s;
  return s.replace(/[⌃⌘⌥⇧]+[\u2011-]?\s?/g, (run, at: number) => {
    const names = [...new Set(SIGNS.filter(([c]) => run.includes(c)).map(([, n]) => n))].join("+");
    // "⇧-click" and "⇧ two fingers" are said, "⇧S" is pressed.
    const end = run.match(/[\u2011-]|\s/)?.[0] ?? (at + run.length < s.length ? "+" : "");
    return names + end;
  }).replace(/⌫/g, "Backspace").replace(/↵/g, "Enter");
}

type Listen = { event: { listen<T>(name: string, f: (e: { payload: T }) => void): Promise<() => void> } };
/** Hears from the program around the window: a choice in its menu, a file opened from the Finder. */
export function hear<T>(name: string, f: (v: T) => void): () => void {
  const t = (globalThis as unknown as { __TAURI__?: Listen }).__TAURI__;
  let off = () => {}, gone = false;
  void t?.event?.listen<T>(name, (e) => f(e.payload)).then((o) => { if (gone) o(); else off = o; }, () => {});
  return () => { gone = true; off(); };
}
