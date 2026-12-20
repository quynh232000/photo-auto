/**
 * @module modules/develop/components/compare-split
 * Lớp so sánh Trước/Sau dạng thanh quét, đặt chồng đúng lên canvas WebGL2 của Develop.
 * Bên trái thanh là ảnh "Trước" (canvas 2D chụp sẵn một lần mỗi ảnh, xem `develop-canvas`),
 * bên phải là ảnh "Sau" (canvas WebGL2 bên dưới, cập nhật real-time).
 *
 * Kéo tay cầm (hoặc đường kẻ) để quét; dùng phím `←`/`→` khi tay cầm đang focus.
 * Chế độ tự động quét qua lại theo hình sin (chu kỳ {@link AUTO_PERIOD_MS}), dừng ngay khi
 * người dùng kéo. Vị trí thanh được ghi thẳng vào DOM (không qua React state) để kéo/quét
 * mượt 60 fps mà không render lại cây component.
 */
import {
  type PointerEvent,
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
} from "react";

/** Thuộc tính của {@link CompareSplit}. */
export interface CompareSplitProps {
  /** Ref tới canvas 2D chứa ảnh "Trước"; component cha vẽ vào đây. */
  beforeCanvasRef: RefObject<HTMLCanvasElement | null>;
  /** Hiện lớp so sánh hay không (canvas vẫn được giữ để không phải chụp lại). */
  visible: boolean;
  /** Bật chế độ tự động quét. */
  auto: boolean;
  /** Gọi khi người dùng tự kéo trong lúc đang tự động quét (để cha tắt `auto`). */
  onAutoStop: () => void;
}

/** Chu kỳ một lượt quét qua lại của chế độ tự động (ms). */
export const AUTO_PERIOD_MS = 5000;
/** Biên độ quét tự động quanh giữa ảnh (0.42 → quét từ 8% tới 92%). */
const AUTO_AMPLITUDE = 0.42;

/** Kẹp vào `[0, 1]`. */
function clamp01(v: number): number {
  return Math.min(1, Math.max(0, v));
}

/** Lớp thanh quét Trước/Sau đặt chồng lên ảnh. */
export function CompareSplit({ beforeCanvasRef, visible, auto, onAutoStop }: CompareSplitProps) {
  const rootRef = useRef<HTMLDivElement>(null);
  const dividerRef = useRef<HTMLDivElement>(null);
  const posRef = useRef(0.5);
  const draggingRef = useRef(false);

  /** Ghi vị trí thanh (0..1 theo chiều ngang ảnh) vào DOM. */
  const applyPos = useCallback(
    (pos: number) => {
      posRef.current = clamp01(pos);
      const pct = posRef.current * 100;
      const before = beforeCanvasRef.current;
      if (before) before.style.clipPath = `inset(0 ${100 - pct}% 0 0)`;
      const divider = dividerRef.current;
      if (divider) {
        divider.style.left = `${pct}%`;
        divider.setAttribute("aria-valuenow", String(Math.round(pct)));
      }
    },
    [beforeCanvasRef],
  );

  useLayoutEffect(() => {
    applyPos(posRef.current);
  }, [applyPos]);

  // Tự động quét: tiếp tục từ vị trí hiện tại (tính pha bằng arcsin) để không bị giật.
  useEffect(() => {
    if (!auto || !visible) return;
    const start = performance.now();
    const ratio = Math.max(-1, Math.min(1, (posRef.current - 0.5) / AUTO_AMPLITUDE));
    const phase0 = Math.asin(ratio);
    let raf = 0;
    const tick = (now: number) => {
      if (!draggingRef.current) {
        const phase = phase0 + ((now - start) / AUTO_PERIOD_MS) * Math.PI * 2;
        applyPos(0.5 + AUTO_AMPLITUDE * Math.sin(phase));
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [auto, visible, applyPos]);

  /** Đổi toạ độ chuột sang vị trí 0..1 theo chiều ngang ảnh. */
  const posFromEvent = (e: PointerEvent): number => {
    const rect = rootRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return posRef.current;
    return (e.clientX - rect.left) / rect.width;
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    // Không để vùng xem hiểu nhầm là thao tác kéo di chuyển ảnh.
    e.stopPropagation();
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    draggingRef.current = true;
    if (auto) onAutoStop();
    applyPos(posFromEvent(e));
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current) return;
    applyPos(posFromEvent(e));
  };

  const handlePointerUp = (e: PointerEvent<HTMLDivElement>) => {
    draggingRef.current = false;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    // Chặn để phím mũi tên không chuyển sang ảnh khác.
    e.preventDefault();
    e.stopPropagation();
    if (auto) onAutoStop();
    const step = e.shiftKey ? 0.1 : 0.02;
    applyPos(posRef.current + (e.key === "ArrowLeft" ? -step : step));
  };

  return (
    <div
      ref={rootRef}
      className={`pointer-events-none absolute inset-0 ${visible ? "" : "invisible"}`}
    >
      <canvas ref={beforeCanvasRef} className="absolute inset-0 h-full w-full" />

      <div
        ref={dividerRef}
        role="slider"
        tabIndex={visible ? 0 : -1}
        aria-label="Vị trí thanh so sánh Trước/Sau"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={50}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        onKeyDown={handleKeyDown}
        className="group/split pointer-events-auto absolute top-0 bottom-0 w-6 -translate-x-1/2 cursor-ew-resize touch-none outline-none"
      >
        {/* Đường kẻ */}
        <div className="absolute top-0 bottom-0 left-1/2 w-px -translate-x-1/2 bg-white/90 shadow-[0_0_4px_rgba(0,0,0,0.6)]" />
        {/* Tay cầm */}
        <div className="group-focus-visible/split:ring-lamp-400 absolute top-1/2 left-1/2 flex h-8 w-8 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-white/80 bg-black/55 text-white shadow-lg backdrop-blur-sm transition-transform group-hover/split:scale-110 group-focus-visible/split:ring-2">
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
            <path d="M6 4L2 8l4 4M10 4l4 4-4 4" />
          </svg>
        </div>
      </div>
    </div>
  );
}
