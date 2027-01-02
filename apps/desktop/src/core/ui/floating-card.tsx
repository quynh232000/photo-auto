/**
 * @module core/ui/floating-card
 * Thẻ báo kết quả của một việc chạy hàng loạt ({@link FloatingCard}), xếp trong cột thẻ nổi ở góc dưới phải mà layout gốc
 * đặt. Màn có panel ở góc đó thì báo bằng {@link useCardInset} để cột đứng tránh ra.
 */
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";

/**
 * Chừa chỗ cho các thanh và panel cố định của màn đang mở, để thẻ nổi không che chúng. Layout gốc đọc hai số này qua
 * biến CSS `--card-right`, `--card-bottom`; rời màn thì cột về lại góc cửa sổ.
 * @param right bề rộng đã chiếm ở mép phải (px)
 * @param bottom chiều cao đã chiếm ở mép dưới (px)
 */
export function useCardInset(right: number, bottom: number): void {
  useLayoutEffect(() => {
    const { style } = document.documentElement;
    style.setProperty("--card-right", `${right}px`);
    style.setProperty("--card-bottom", `${bottom}px`);
    return () => {
      style.removeProperty("--card-right");
      style.removeProperty("--card-bottom");
    };
  }, [right, bottom]);
}

/** Thuộc tính của {@link FloatingCard}. */
export interface FloatingCardProps {
  /** Ở lại chừng này rồi tự ẩn (ms); `null` = ở lại tới khi người dùng đóng. */
  lingerMs: number | null;
  /** Hết giờ. */
  onExpire: () => void;
  /** Nội dung thẻ. */
  children: ReactNode;
}

/** Thẻ nổi tự ẩn. Chuột đang ở trên thẻ thì nó không ẩn. */
export function FloatingCard({ lingerMs, onExpire, children }: FloatingCardProps) {
  const [hovered, setHovered] = useState(false);
  const expire = useRef(onExpire);
  expire.current = onExpire;
  useEffect(() => {
    if (lingerMs === null || hovered) return;
    const timer = window.setTimeout(() => expire.current(), lingerMs);
    return () => window.clearTimeout(timer);
  }, [lingerMs, hovered]);

  return (
    <div
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      className="bg-bar pointer-events-auto w-[320px] shrink-0 rounded-lg border border-neutral-700/70 px-3.5 py-3 shadow-[0_12px_32px_rgba(0,0,0,0.5)] transition-opacity duration-200 starting:opacity-0"
    >
      {children}
    </div>
  );
}
