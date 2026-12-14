/**
 * @module modules/export/components/export-workspace
 * Trang Xuất (`/export`, mở từ thanh điều hướng): cùng form với hộp thoại Xuất
 * ({@link ExportForm}), đặt trong một khung giữa trang. Tiến độ lượt xuất hiện ở
 * {@link ExportProgressDock} (gắn ở layout gốc), giống khi xuất từ Develop.
 */
import { ExportForm } from "./export-form";

/** Trang cấu hình xuất ảnh hàng loạt. */
export function ExportWorkspace() {
  return (
    <div className="flex h-full items-center justify-center overflow-auto bg-[#121214] p-6">
      <div className="flex h-[min(640px,100%)] w-[min(860px,100%)] flex-col overflow-hidden rounded-xl border border-neutral-700/60 bg-[#1b1b1f] text-neutral-200 shadow-[0_24px_64px_rgba(0,0,0,0.45)]">
        <header className="flex h-11 shrink-0 items-center border-b border-black/50 bg-[#202024] px-4 text-[13px] font-medium text-neutral-100">
          Xuất ảnh
        </header>
        <ExportForm context={{}} />
      </div>
    </div>
  );
}
