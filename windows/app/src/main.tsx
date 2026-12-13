import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { ErrorBoundary } from "@/components/ui/ErrorBoundary";
import { App } from "./App";

const rootEl = document.getElementById("root");
if (rootEl) {
  createRoot(rootEl).render(
    <StrictMode>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </StrictMode>,
  );
}
