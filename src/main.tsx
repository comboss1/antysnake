import "./styles.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import Page from "@/app/page";
import { ClientProviders } from "@/components/client-providers";

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root element");

createRoot(root).render(
  <StrictMode>
    <ClientProviders>
      <Page />
    </ClientProviders>
  </StrictMode>,
);
