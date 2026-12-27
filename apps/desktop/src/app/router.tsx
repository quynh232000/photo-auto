/**
 * @module app/router
 * Bảng route của app. Dùng hash router: app desktop không có thanh địa chỉ, và hash không phụ
 * thuộc cách Tauri phục vụ file tĩnh khi build.
 *
 * Thứ tự theo luồng làm việc: chọn ảnh (`/library`), cân theo cảnh (`/normalize`), chỉnh từng ảnh
 * (`/develop/:photoId`), soát lỗi (`/delivery`), xuất (`/export`).
 */
import { createHashRouter, Navigate } from "react-router";
import { RootLayout } from "./layout";
import { DeliveryPage } from "./routes/delivery-page";
import { DevelopPage } from "./routes/develop-page";
import { ExportPage } from "./routes/export-page";
import { LibraryPage } from "./routes/library-page";
import { NormalizePage } from "./routes/normalize-page";
import { NotFoundPage } from "./routes/not-found-page";
import { SettingsPage } from "./routes/settings-page";

/** Router dùng cho `<RouterProvider>`. */
export const router = createHashRouter([
  {
    element: <RootLayout />,
    children: [
      { index: true, element: <Navigate to="/library" replace /> },
      { path: "library", element: <LibraryPage /> },
      { path: "normalize", element: <NormalizePage /> },
      { path: "develop/:photoId", element: <DevelopPage /> },
      { path: "delivery", element: <DeliveryPage /> },
      { path: "export", element: <ExportPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <NotFoundPage /> },
    ],
  },
]);
