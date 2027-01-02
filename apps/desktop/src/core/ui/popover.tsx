/**
 * @module core/ui/popover
 * Bảng nhỏ mở ra phía trên một nút, đóng khi bấm ra ngoài, bấm lại nút hoặc bấm `Esc`.
 */
import { type ReactNode, useEffect, useRef, useState } from "react";

/** Thuộc tính của {@link Popover}. */
export interface PopoverProps {
  /**
   * Nút mở bảng.
   * @param toggle gắn vào `onClick` của nút
   * @param open bảng đang mở
   */
  trigger: (toggle: () => void, open: boolean) => ReactNode;
  /** Tên bảng cho trình đọc màn hình. */
  label: string;
  /** Mép bảng thẳng hàng với mép nào của nút. */
  align?: "left" | "right";
  /** Lớp Tailwind của bảng, thường để đặt bề rộng. */
  className?: string;
  /** Nội dung bảng. */
  children: ReactNode;
}

/** Nút kèm bảng nhỏ. */
export function Popover({
  trigger,
  label,
  align = "left",
  className = "",
  children,
}: PopoverProps) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    // Bắt ở pha capture: `Esc` chỉ đóng bảng, không tới phím tắt của màn bên dưới.
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      setOpen(false);
    };
    window.addEventListener("pointerdown", onPointerDown, { capture: true });
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, { capture: true });
      window.removeEventListener("keydown", onKeyDown, { capture: true });
    };
  }, [open]);

  return (
    <div ref={root} className="relative inline-flex">
      {trigger(() => setOpen((v) => !v), open)}
      {open ? (
        <div
          role="dialog"
          aria-label={label}
          className={`bg-bar absolute bottom-full z-30 mb-1.5 rounded-lg border border-neutral-700/70 shadow-[0_12px_32px_rgba(0,0,0,0.5)] ${
            align === "left" ? "left-0" : "right-0"
          } ${className}`}
        >
          {children}
        </div>
      ) : null}
    </div>
  );
}
