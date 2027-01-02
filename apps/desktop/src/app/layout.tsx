/**
 * @module app/layout
 * Khung cửa sổ: thanh điều hướng hẹp bên trái + vùng trang (`<Outlet />`). Đặt tiêu đề cửa sổ
 * theo tên sản phẩm (ADR-11) khi khởi động. Gắn hộp thoại Xuất, bảng phím tắt và cột thẻ nổi (kết quả áp chỉnh
 * sửa và chỉnh da hàng loạt, tiến độ xuất) để dùng được từ mọi màn.
 */
import { type ReactNode, useEffect, useState } from "react";
import { NavLink, Outlet, useLocation } from "react-router";
import { brand } from "@/core/config";
import { useKeyHints } from "@/core/hotkeys";
import { setWindowTitle } from "@/core/ipc";
import { Icon, type IconName } from "@/core/ui";
import { BatchEditDock } from "@/modules/batch-edit";
import { ExportDialog, ExportProgressDock } from "@/modules/export";
import { LIBRARY_COMMANDS } from "@/modules/library";
import { SkinBatchDock } from "@/modules/skin-batch";
import { useShortcutsStore } from "./shortcuts/shortcuts.store";
import { ShortcutsDialog } from "./shortcuts/shortcuts-dialog";

/** Layout gốc cho mọi route. */
export function RootLayout() {
  const { pathname } = useLocation();
  const openShortcuts = useShortcutsStore((s) => s.setOpen);
  const { hint } = useKeyHints();
  /** Ảnh chỉnh gần nhất trong phiên, để mục "Chỉnh màu" quay lại đúng ảnh đó. */
  const [lastDevelop, setLastDevelop] = useState<string | null>(null);
  if (pathname.startsWith("/develop/") && pathname !== lastDevelop) setLastDevelop(pathname);

  useEffect(() => {
    setWindowTitle(brand.productName).catch(() => {
      // Chạy trong trình duyệt thường (không có Tauri) thì bỏ qua.
    });
  }, []);

  return (
    <div className="flex h-full">
      <nav
        aria-label="Điều hướng chính"
        className="bg-well flex w-[76px] shrink-0 flex-col items-center gap-1 px-1.5 py-3"
      >
        <div
          title={brand.productName}
          className="text-lamp-400 mb-3 text-[13px] font-semibold tracking-tight"
        >
          {brand.shortName}
        </div>
        <RailLink to="/library" icon="grid" label="Thư viện" />
        <RailLink to="/normalize" icon="scene" label="Cảnh" />
        {lastDevelop ? (
          <RailLink to={lastDevelop} icon="sliders" label="Chỉnh màu" />
        ) : (
          <span
            title={hint("Chọn một ảnh ở Thư viện rồi mở để chỉnh màu", LIBRARY_COMMANDS.develop)}
            className={`${RAIL_ITEM} text-neutral-600`}
          >
            <RailContent icon="sliders">Chỉnh màu</RailContent>
          </span>
        )}
        <RailLink to="/delivery" icon="inspect" label="Soát lỗi" />
        <RailLink to="/export" icon="export" label="Xuất ảnh" />
        <div className="flex-1" />
        <button
          type="button"
          title="Xem phím tắt (? hoặc F1)"
          onClick={() => openShortcuts(true)}
          className={`${RAIL_ITEM} ${RAIL_IDLE}`}
        >
          <RailContent icon="keyboard">Phím tắt</RailContent>
        </button>
        <RailLink to="/settings" icon="settings" label="Cài đặt" />
      </nav>
      <main className="min-w-0 flex-1 overflow-hidden">
        <Outlet />
      </main>
      <ExportDialog />
      {/* Cột thẻ nổi: chỗ trống giữa các thẻ không chặn chuột của màn bên dưới, và đứng tránh các panel mà màn đó đã
          báo (`useCardInset`). */}
      <div className="pointer-events-none fixed right-[calc(1rem+var(--card-right,0px))] bottom-[calc(1rem+var(--card-bottom,0px))] z-40 flex max-h-[80vh] flex-col items-end gap-2">
        <BatchEditDock />
        <SkinBatchDock />
        <ExportProgressDock />
      </div>
      <ShortcutsDialog />
    </div>
  );
}

const RAIL_ITEM =
  "flex w-full flex-col items-center gap-1 rounded-lg py-2 text-[11px] leading-none transition-colors";
const RAIL_IDLE = "text-neutral-400 hover:bg-panel hover:text-neutral-100";

/** Biểu tượng trên, chữ dưới. */
function RailContent({ icon, children }: { icon: IconName; children: ReactNode }) {
  return (
    <>
      <Icon name={icon} className="h-5 w-5" />
      <span>{children}</span>
    </>
  );
}

/** Mục điều hướng tới một route. */
function RailLink({ to, icon, label }: { to: string; icon: IconName; label: string }) {
  return (
    <NavLink
      to={to}
      className={({ isActive }) =>
        `${RAIL_ITEM} ${isActive ? "bg-raised text-neutral-50 [&_svg]:text-lamp-400" : RAIL_IDLE}`
      }
    >
      <RailContent icon={icon}>{label}</RailContent>
    </NavLink>
  );
}
