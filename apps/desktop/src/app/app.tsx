/**
 * @module app/app
 * Gốc của cây React: provider + router.
 */
import { RouterProvider } from "react-router";
import { Providers } from "./providers";
import { router } from "./router";

/** Component gốc, được `main.tsx` gắn vào DOM. */
export function App() {
  return (
    <Providers>
      <RouterProvider router={router} />
    </Providers>
  );
}
