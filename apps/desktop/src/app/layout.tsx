/**
 * @module app/layout
 * Khung cửa sổ: thanh điều hướng bên trái + vùng trang (`<Outlet />`). Đặt tiêu đề cửa sổ theo
 * tên sản phẩm (ADR-11) khi khởi động. Gắn hộp thoại Xuất và khung tiến độ xuất (module `export`)
 * để dùng được từ mọi màn.
 */
import { useEffect } from "react";
import { NavLink, Outlet } from "react-router";
import { brand } from "@/core/config";
import { setWindowTitle } from "@/core/ipc";
import { ExportDialog, ExportProgressDock } from "@/modules/export";

/** Các mục điều hướng chính. Thêm mục khi có route mới. */
const NAV = [
  { to: "/library", label: "Thư viện" },
  { to: "/export", label: "Xuất ảnh" },
  { to: "/settings", label: "Cài đặt" },
] as const;

/** Layout gốc cho mọi route. */
export function RootLayout() {
  useEffect(() => {
    setWindowTitle(brand.productName).catch(() => {
      // Chạy trong trình duyệt thường (không có Tauri) thì bỏ qua.
    });
  }, []);

  return (
    <div className="flex h-full">
      <nav className="flex w-48 flex-col gap-1 border-r border-neutral-800 p-3">
        <div className="mb-4 px-2 font-semibold text-neutral-100">{brand.shortName}</div>
        {NAV.map((item) => (
          <NavLink
            key={item.to}
            to={item.to}
            className={({ isActive }) =>
              `rounded px-2 py-1.5 text-sm ${isActive ? "bg-neutral-800 text-neutral-100" : "text-neutral-400 hover:bg-neutral-800/60"}`
            }
          >
            {item.label}
          </NavLink>
        ))}
      </nav>
      <main className="flex-1 overflow-hidden">
        <Outlet />
      </main>
      {/* Xuất ảnh: hộp thoại mở từ mọi màn + khung tiến độ nổi khi đang xuất. */}
      <ExportDialog />
      <ExportProgressDock />
    </div>
  );
}
