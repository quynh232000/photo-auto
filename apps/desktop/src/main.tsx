/**
 * @module main
 * Điểm vào của UI: gắn `<App />` vào `#root`, nạp CSS toàn cục (Tailwind).
 * Không chứa logic: mọi thứ khác nằm trong `app/` (định tuyến, ghép module).
 */
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "@/app/app";
import "./styles.css";

const root = document.getElementById("root");
if (!root) throw new Error("Thiếu phần tử #root trong index.html");

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
