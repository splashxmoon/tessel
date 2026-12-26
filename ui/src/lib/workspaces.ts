/** The places to work in, as the menu at the top lists them. "sim" stands for whichever test was open last. */
export const WORKSPACES = [
  { value: "draft", label: "Draft", about: "2D drawings for the workshop", icon: "pen", shortcut: "⌘1" },
  { value: "design", label: "Design", about: "Model parts in 3D", icon: "cube", shortcut: "⌘2" },
  { value: "electronics", label: "Electronics", about: "Circuits and boards", icon: "circuit", shortcut: "⌘3" },
  { value: "print", label: "Print", about: "Slice and send to a printer", icon: "layers", shortcut: "⌘4" },
  { value: "sim", label: "Simulate", about: "Air, stress, motion and heat", icon: "test", shortcut: "⌘5" },
] as const;
