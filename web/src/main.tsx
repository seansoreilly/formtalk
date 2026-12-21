import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/atkinson-hyperlegible/400.css";
import "@fontsource/atkinson-hyperlegible/700.css";
import "./index.css";
import { App } from "./App";
import { Privacy } from "./Privacy";
import { Safety } from "./Safety";

// Two pages don't need a router. The server sends every address here.
const privacy = location.pathname.replace(/\/+$/, "") === "/privacy";
const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Safety>{privacy ? <Privacy /> : <App />}</Safety>
    </StrictMode>,
  );
}
