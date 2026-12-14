/**
 * @module modules/export/components/export-dialog
 * Hộp thoại Xuất dạng modal, mở chồng lên màn đang dùng (Develop, Thư viện) bằng
 * {@link openExportDialog}. Gắn một lần ở layout gốc của app.
 *
 * Khi mở: nhấn `Esc` hoặc bấm nền tối để đóng; mọi phím tắt của màn bên dưới (mũi tên, `Z`,
 * `Y`, `\`…) bị chặn để gõ trong form không làm đổi ảnh. Sau khi bấm Xuất, hộp thoại tự đóng và
 * tiến độ hiện ở {@link ExportProgressDock}, nên vẫn chỉnh ảnh tiếp được trong lúc xuất.
 */
import { useEffect } from "react";
import { useExportStore } from "../store/export.store";
import { ExportForm } from "./export-form";

/** Hộp thoại Xuất (không hiện gì khi đang đóng). */
export function ExportDialog() {
  const open = useExportStore((s) => s.open);
  const context = useExportStore((s) => s.context);
  const close = useExportStore((s) => s.closeDialog);

  useEffect(() => {
    if (!open) return;
    // Bắt ở pha capture của window: chạy trước các phím tắt của màn bên dưới và chặn chúng.
    // Chỉ chặn lan truyền, không chặn hành vi mặc định, nên gõ chữ / Tab / Enter vẫn chạy.
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      }
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [open, close]);

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-6">
      <button
        type="button"
        aria-label="Đóng hộp thoại Xuất"
        onClick={close}
        className="absolute inset-0 cursor-default bg-black/60 backdrop-blur-[2px]"
      />
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Xuất ảnh"
        className="relative flex h-[min(640px,88vh)] w-[min(860px,94vw)] flex-col overflow-hidden rounded-xl border border-neutral-700/60 bg-[#1b1b1f] text-neutral-200 shadow-[0_24px_64px_rgba(0,0,0,0.6)]"
      >
        <header className="flex h-11 shrink-0 items-center justify-between border-b border-black/50 bg-[#202024] px-4">
          <div className="flex items-center gap-2">
            <svg
              className="h-4 w-4 text-sky-400"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="M8 10V2M5 5l3-3 3 3M3 10v3.5h10V10" />
            </svg>
            <span className="text-[13px] font-medium text-neutral-100">Xuất ảnh</span>
          </div>
          <button
            type="button"
            onClick={close}
            title="Đóng (Esc)"
            className="flex h-7 w-7 items-center justify-center rounded text-neutral-400 transition-colors hover:bg-neutral-800 hover:text-neutral-100"
          >
            ✕
          </button>
        </header>
        <ExportForm context={context} onStarted={close} onCancel={close} />
      </div>
    </div>
  );
}
