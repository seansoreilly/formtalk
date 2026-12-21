import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource/atkinson-hyperlegible/400.css";
import "@fontsource/atkinson-hyperlegible/700.css";
import "./styles.css";
import { App } from "./App";
import { Safety } from "./Safety";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Safety>
        <App />
      </Safety>
    </StrictMode>,
  );
}
