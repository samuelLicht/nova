import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { CoreWindow } from "./components/CoreWindow";
import "./styles/index.css";

// La misma página sirve a la ventana principal y al núcleo flotante.
const view = new URLSearchParams(window.location.search).get("view");

createRoot(document.getElementById("root")!).render(
  <StrictMode>{view === "core" ? <CoreWindow /> : <App />}</StrictMode>,
);
