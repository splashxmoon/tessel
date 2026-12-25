import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Boundary, listen } from "./components/Problem";
import "./styles.css";
import "./print.css";
import "./design.css";
import "./history.css";
import "./chats.css";

// Development only: #hold keeps the page "loading" for a while, for pictures.
if (import.meta.env.DEV && location.hash.includes("hold")) {
  const i = new Image();
  i.src = "/api/hold/x";
  i.style.display = "none";
  document.body.append(i);
}

listen();
createRoot(document.getElementById("root")!).render(<Boundary><App /></Boundary>);
