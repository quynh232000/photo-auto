/**
 * @module modules/skin-batch/components/dialog-shell
 * Khung chung của các hộp thoại chỉnh da: nền mờ, tiêu đề, nút đóng; Esc hoặc bấm ra ngoài thì đóng. Phím tắt của màn
 * bên dưới không chạy khi hộp thoại đang mở.
 */
import { type KeyboardEvent, type ReactNode, useEffect, useId, useRef } from "react";
import { IconButton } from "@/core/ui";

/** Thuộc tính của {@link DialogShell}. */
export interface DialogShellProps {
  /** Tiêu đề. */
  title: string;
  /** Lớp Tailwind đặt bề rộng, vd. `w-[380px]`. */
  width: string;
  /** Đóng hộp thoại. */
  onClose: () => void;
  /** Nội dung. */
  children: ReactNode;
}

/** Hộp thoại; gắn vào cây khi mở, gỡ ra khi đóng. */
export function DialogShell({ title, width, onClose, children }: DialogShellProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Bấm vào chỗ trống của hộp thoại thì focus về `body`: phím tắt của màn bên dưới vẫn không được chạy.
    const swallow = (e: globalThis.KeyboardEvent) => {
      if (!dialog?.contains(e.target as Node)) e.stopPropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e: KeyboardEvent) => e.nativeEvent.stopPropagation()}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className={`m-auto rounded-xl bg-transparent p-0 text-neutral-200 opacity-100 transition-opacity duration-150 backdrop:bg-black/50 starting:opacity-0 ${width}`}
    >
      <div className="bg-panel rounded-xl border border-neutral-700/60">
        <header className="flex items-center justify-between pt-3 pr-2.5 pl-5">
          <h2 id={titleId} className="text-[15px] font-medium text-neutral-50">
            {title}
          </h2>
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </header>
        <div className="px-5 pt-2 pb-4">{children}</div>
      </div>
    </dialog>
  );
}
