import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./ui/eden.css";

// Dev-only: the import is dead code in production builds, so the specimen never ships.
const Specimen = import.meta.env.DEV ? React.lazy(() => import("./ui/Specimen")) : null;

const specimen = import.meta.env.DEV && location.hash === "#specimen";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {specimen && Specimen ? (
      <React.Suspense fallback={null}><Specimen /></React.Suspense>
    ) : (
      <App />
    )}
  </React.StrictMode>
);
