/**
 * @module modules/develop/components/develop-toolbar
 * Thanh trên cùng của Develop: quay lại Thư viện, tên ảnh + vị trí trong cuộn phim,
 * Hoàn tác/Làm lại, ẩn/hiện panel trái · filmstrip · panel phải, xuất sidecar,
 * trạng thái lưu tự động và nút Xuất (mở hộp thoại Xuất, `Ctrl+Shift+E`).
 * Thông số chụp nằm dưới histogram; Trước/Sau và zoom nằm ở thanh dưới ảnh.
 */
import type { ReactNode } from "react";

/** Ẩn/hiện các vùng của workspace. */
export interface PanelVisibility {
  /** Panel trái (Preset, Lịch sử). */
  left: boolean;
  /** Panel phải (công cụ chỉnh). */
  right: boolean;
  /** Filmstrip dưới. */
  filmstrip: boolean;
}

/** Thuộc tính của {@link DevelopToolbar}. */
export interface DevelopToolbarProps {
  /** Tên file ảnh đang chỉnh. */
  fileName: string;
  /** Vị trí ảnh (1-based) trong danh sách filmstrip đang lọc, `null` nếu không có. */
  position: number | null;
  /** Tổng số ảnh trong danh sách filmstrip đang lọc. */
  total: number;
  /** Thông báo ngắn (toast) hiện tại. */
  toast: string | null;
  /** Có thay đổi chưa lưu. */
  dirty: boolean;
  /** Đang lưu. */
  saving: boolean;
  /** Có thể hoàn tác. */
  canUndo: boolean;
  /** Có thể làm lại. */
  canRedo: boolean;
  /** Trạng thái ẩn/hiện panel. */
  panels: PanelVisibility;
  /** Đang ghi sidecar. */
  sidecarBusy: boolean;
  /** Quay lại Thư viện. */
  onBack: () => void;
  /** Hoàn tác. */
  onUndo: () => void;
  /** Làm lại. */
  onRedo: () => void;
  /** Bật/tắt một panel. */
  onTogglePanel: (panel: keyof PanelVisibility) => void;
  /** Ghi `.pa.json` cạnh file gốc. */
  onSidecar: () => void;
  /** Lưu ngay. */
  onSave: () => void;
  /** Mở hộp thoại Xuất. */
  onExport: () => void;
}

/** Thanh công cụ trên cùng của Develop. */
export function DevelopToolbar({
  fileName,
  position,
  total,
  toast,
  dirty,
  saving,
  canUndo,
  canRedo,
  panels,
  sidecarBusy,
  onBack,
  onUndo,
  onRedo,
  onTogglePanel,
  onSidecar,
  onSave,
  onExport,
}: DevelopToolbarProps) {
  return (
    <header className="flex h-10 shrink-0 items-center gap-2 border-b border-black/50 bg-[#202024] px-2 text-[11px]">
      {/* Trái: quay lại + tên ảnh */}
      <ToolBtn onClick={onBack} title="Quay lại Thư viện (Esc)">
        <path d="M10 3L5 8l5 5" />
      </ToolBtn>
      <div className="h-4 w-px bg-neutral-700/60" />
      <span className="text-[10px] font-semibold tracking-wider text-neutral-500 uppercase">
        Develop
      </span>
      <span className="truncate font-medium text-neutral-100" title={fileName}>
        {fileName}
      </span>
      {position !== null && total > 0 && (
        <span className="shrink-0 font-mono text-[10px] text-neutral-500">
          {position}/{total}
        </span>
      )}

      <div className="flex-1" />

      {toast && (
        <span className="mr-1 truncate rounded bg-emerald-500/10 px-2 py-0.5 text-emerald-400">
          {toast}
        </span>
      )}

      {/* Hoàn tác / Làm lại */}
      <ToolBtn onClick={onUndo} disabled={!canUndo} title="Hoàn tác (Ctrl+Z)">
        <path d="M4 6h6a3 3 0 010 6H7" />
        <path d="M6 4L4 6l2 2" />
      </ToolBtn>
      <ToolBtn onClick={onRedo} disabled={!canRedo} title="Làm lại (Ctrl+Y)">
        <path d="M12 6H6a3 3 0 000 6h3" />
        <path d="M10 4l2 2-2 2" />
      </ToolBtn>

      <div className="mx-1 h-4 w-px bg-neutral-700/60" />

      {/* Bố cục: panel trái / filmstrip / panel phải */}
      <ToolBtn
        onClick={() => onTogglePanel("left")}
        active={panels.left}
        title="Panel trái: Preset, Lịch sử (F7)"
      >
        <rect x="2" y="3" width="12" height="10" rx="1" />
        <path d="M6 3v10" />
      </ToolBtn>
      <ToolBtn
        onClick={() => onTogglePanel("filmstrip")}
        active={panels.filmstrip}
        title="Filmstrip (F6)"
      >
        <rect x="2" y="3" width="12" height="10" rx="1" />
        <path d="M2 10h12" />
      </ToolBtn>
      <ToolBtn
        onClick={() => onTogglePanel("right")}
        active={panels.right}
        title="Panel phải: công cụ chỉnh (F8)"
      >
        <rect x="2" y="3" width="12" height="10" rx="1" />
        <path d="M10 3v10" />
      </ToolBtn>

      <div className="mx-1 h-4 w-px bg-neutral-700/60" />

      <ToolBtn
        onClick={onSidecar}
        disabled={sidecarBusy}
        title="Ghi sidecar .pa.json cạnh file gốc"
      >
        <path d="M4 2h5l3 3v9H4z" />
        <path d="M9 2v3h3M6 9h4M6 11h3" />
      </ToolBtn>

      {/* Trạng thái lưu (tự động lưu; bấm để lưu ngay) */}
      <button
        type="button"
        onClick={onSave}
        disabled={!dirty || saving}
        title={dirty ? "Lưu ngay (tự động lưu sau khi ngừng chỉnh)" : "Mọi thay đổi đã được lưu"}
        className="flex min-w-[72px] items-center justify-center gap-1.5 rounded px-2 py-1 text-[10.5px] text-neutral-400 transition-colors enabled:hover:bg-neutral-800 enabled:hover:text-neutral-100"
      >
        <span
          className={`h-1.5 w-1.5 rounded-full ${
            saving ? "animate-pulse bg-sky-400" : dirty ? "bg-amber-400" : "bg-emerald-500"
          }`}
        />
        {saving ? "Đang lưu" : dirty ? "Chưa lưu" : "Đã lưu"}
      </button>

      <button
        type="button"
        onClick={onExport}
        title="Xuất ảnh (Ctrl+Shift+E)"
        className="flex items-center gap-1.5 rounded-md bg-sky-600 px-3 py-1 text-[11px] font-medium text-white transition-colors hover:bg-sky-500"
      >
        <svg
          className="h-3.5 w-3.5"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinecap="round"
          strokeLinejoin="round"
          aria-hidden="true"
        >
          <path d="M8 10V2M5 5l3-3 3 3M3 10v3.5h10V10" />
        </svg>
        Xuất…
      </button>
    </header>
  );
}

/** Nút biểu tượng trên toolbar (vẽ `children` là các phần tử SVG 16×16). */
function ToolBtn({
  children,
  onClick,
  disabled,
  active,
  title,
}: {
  children: ReactNode;
  onClick: () => void;
  disabled?: boolean;
  active?: boolean;
  title: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={title}
      className={`flex h-7 w-7 shrink-0 items-center justify-center rounded transition-colors ${
        active ? "text-neutral-100" : "text-neutral-500 hover:text-neutral-200"
      } hover:bg-neutral-800 disabled:opacity-30 disabled:hover:bg-transparent`}
    >
      <svg
        className="h-3.5 w-3.5"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {children}
      </svg>
    </button>
  );
}
