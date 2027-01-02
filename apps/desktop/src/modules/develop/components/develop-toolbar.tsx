/**
 * @module modules/develop/components/develop-toolbar
 * Thanh trên cùng của Develop: quay lại màn trước, tên ảnh + vị trí trong cuộn phim,
 * Hoàn tác/Làm lại, ẩn/hiện panel trái · filmstrip · panel phải, xuất sidecar,
 * trạng thái lưu tự động và nút Xuất (mở hộp thoại Xuất, `Ctrl+Shift+E`).
 * Thông số chụp nằm dưới histogram; Trước/Sau và zoom nằm ở thanh dưới ảnh.
 */
import type { ReactNode } from "react";
import { useKeyHints } from "@/core/hotkeys";
import { DEVELOP_COMMANDS } from "../lib/shortcuts";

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
  /** Tên màn sẽ quay lại, vd. `Thư viện`. */
  backLabel: string;
  /** Quay lại màn trước. */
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
  backLabel,
  onBack,
  onUndo,
  onRedo,
  onTogglePanel,
  onSidecar,
  onSave,
  onExport,
}: DevelopToolbarProps) {
  const { hint } = useKeyHints();
  return (
    <header className="bg-bar flex h-11 shrink-0 items-center gap-2 border-b border-black/50 px-2 text-[12.5px]">
      {/* Trái: quay lại + tên ảnh */}
      <ToolBtn onClick={onBack} title={`Quay lại ${backLabel} (Esc)`}>
        <path d="M10 3L5 8l5 5" />
      </ToolBtn>
      <div className="h-4 w-px bg-neutral-700/60" />
      <span className="truncate text-[13.5px] font-medium text-neutral-100" title={fileName}>
        {fileName}
      </span>
      {position !== null && total > 0 && (
        <span className="shrink-0 text-[11px] text-neutral-500 tabular-nums">
          {position}/{total}
        </span>
      )}

      <div className="flex-1" />

      {toast && (
        <span
          title={toast}
          className="mr-1 truncate rounded bg-emerald-500/10 px-2 py-0.5 text-emerald-400"
        >
          {toast}
        </span>
      )}

      {/* Hoàn tác / Làm lại */}
      <ToolBtn onClick={onUndo} disabled={!canUndo} title={hint("Hoàn tác", DEVELOP_COMMANDS.undo)}>
        <path d="M4 6h6a3 3 0 010 6H7" />
        <path d="M6 4L4 6l2 2" />
      </ToolBtn>
      <ToolBtn onClick={onRedo} disabled={!canRedo} title={hint("Làm lại", DEVELOP_COMMANDS.redo)}>
        <path d="M12 6H6a3 3 0 000 6h3" />
        <path d="M10 4l2 2-2 2" />
      </ToolBtn>

      <div className="mx-1 h-4 w-px bg-neutral-700/60" />

      {/* Bố cục: panel trái / filmstrip / panel phải */}
      <ToolBtn
        onClick={() => onTogglePanel("left")}
        active={panels.left}
        title={hint("Panel trái: Preset, Lịch sử", DEVELOP_COMMANDS.leftPanel)}
      >
        <rect x="2" y="3" width="12" height="10" rx="1" />
        <path d="M6 3v10" />
      </ToolBtn>
      <ToolBtn
        onClick={() => onTogglePanel("filmstrip")}
        active={panels.filmstrip}
        title={hint("Filmstrip", DEVELOP_COMMANDS.filmstrip)}
      >
        <rect x="2" y="3" width="12" height="10" rx="1" />
        <path d="M2 10h12" />
      </ToolBtn>
      <ToolBtn
        onClick={() => onTogglePanel("right")}
        active={panels.right}
        title={hint("Panel phải: công cụ chỉnh", DEVELOP_COMMANDS.rightPanel)}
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
        className="flex min-w-[72px] items-center justify-center gap-1.5 rounded px-2 py-1 text-[12px] text-neutral-400 transition-colors enabled:hover:bg-neutral-800 enabled:hover:text-neutral-100"
      >
        <span
          className={`h-1.5 w-1.5 rounded-full ${
            saving ? "bg-lamp-400 animate-pulse" : dirty ? "bg-amber-400" : "bg-emerald-500"
          }`}
        />
        {saving ? "Đang lưu" : dirty ? "Chưa lưu" : "Đã lưu"}
      </button>

      <button
        type="button"
        onClick={onExport}
        title={hint("Xuất ảnh", DEVELOP_COMMANDS.export)}
        className="bg-lamp-400 hover:bg-lamp-300 flex items-center gap-1.5 rounded-md px-3 py-1 text-[12.5px] font-medium text-neutral-950 transition-colors"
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
      className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-md transition-colors ${
        active ? "text-neutral-100" : "text-neutral-500 hover:text-neutral-200"
      } hover:bg-neutral-800 disabled:opacity-30 disabled:hover:bg-transparent`}
    >
      <svg
        className="h-4 w-4"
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
