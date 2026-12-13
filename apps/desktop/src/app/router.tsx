/**
 * @module app/router
 * Bảng route của app. Dùng hash router: app desktop không có thanh địa chỉ, và hash không phụ
 * thuộc cách Tauri phục vụ file tĩnh khi build.
 *
 * Route dự kiến (01-architecture): `/library`, `/cull/:projectId`, `/develop/:photoId`,
 * `/export`, `/settings`. Chỉ thêm khi module tương ứng có.
 */
import { createHashRouter, Navigate } from "react-router";
import { RootLayout } from "./layout";
import { DevelopPage } from "./routes/develop-page";
import { ExportPage } from "./routes/export-page";
import { LibraryPage } from "./routes/library-page";
import { NotFoundPage } from "./routes/not-found-page";
import { SettingsPage } from "./routes/settings-page";

/** Router dùng cho `<RouterProvider>`. */
export const router = createHashRouter([
  {
    element: <RootLayout />,
    children: [
      { index: true, element: <Navigate to="/library" replace /> },
      { path: "library", element: <LibraryPage /> },
      { path: "develop/:photoId", element: <DevelopPage /> },
      { path: "export", element: <ExportPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <NotFoundPage /> },
    ],
  },
]);
