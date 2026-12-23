/**
 * @module core/ui/use-virtual-grid
 * Lưới các ô cùng cỡ chỉ dựng những hàng đang nhìn thấy (cộng vài hàng đệm), cho danh sách hàng
 * nghìn ảnh. Hook tính vị trí ô và theo dõi cuộn; component tự vẽ khung cuộn và từng ô:
 *
 * ```tsx
 * <div ref={grid.containerRef} onScroll={grid.onScroll} className="overflow-auto">
 *   <div className="relative" style={{ height: grid.totalHeight }}>
 *     {grid.tiles.map(({ index, left, top }) => <Tile key={…} style={{ left, top }} />)}
 * ```
 *
 * Đặt `tileWidth: Number.POSITIVE_INFINITY` để có danh sách một cột.
 */
import { type RefObject, type UIEvent, useCallback, useEffect, useRef, useState } from "react";

/** Tham số của {@link useVirtualGrid}. */
export interface VirtualGridOptions {
  /** Số ô. */
  count: number;
  /** Bề rộng mong muốn của một ô (px). Bề rộng thật nới ra để lấp kín hàng. */
  tileWidth: number;
  /** Chiều cao một ô (px) theo bề rộng thật của nó. */
  tileHeight: (width: number) => number;
  /** Khoảng cách giữa các ô (px). */
  gap: number;
  /** Tổng lề trái và phải của khung cuộn (px). */
  paddingX: number;
  /** Khoảng chừa ở đáy khi cuộn tới một ô (px), vd. chỗ của thanh thao tác nổi. */
  bottomPad?: number;
  /** Số hàng dựng thêm ở mỗi đầu (mặc định 3). */
  overscan?: number;
}

/** Vị trí một ô cần dựng. */
export interface VirtualTile {
  /** Thứ tự trong danh sách. */
  index: number;
  /** Khoảng cách tới mép trái của lưới (px). */
  left: number;
  /** Khoảng cách tới mép trên của lưới (px). */
  top: number;
}

/** Kết quả của {@link useVirtualGrid}. */
export interface VirtualGrid {
  /** Gắn vào khung cuộn. */
  containerRef: RefObject<HTMLDivElement | null>;
  /** Gắn vào `onScroll` của khung cuộn. */
  onScroll: (e: UIEvent<HTMLElement>) => void;
  /** Số cột. */
  columns: number;
  /** Bề rộng thật của một ô (px). */
  tileWidth: number;
  /** Chiều cao thật của một ô (px). */
  tileHeight: number;
  /** Chiều cao cả lưới (px). */
  totalHeight: number;
  /** Các ô cần dựng lúc này. */
  tiles: ReadonlyArray<VirtualTile>;
  /** Cuộn vừa đủ để thấy trọn ô thứ `index`. */
  reveal: (index: number) => void;
}

/** Cỡ khung cuộn trước lần đo đầu tiên (px). */
const INITIAL_VIEWPORT = { width: 960, height: 640 };
/** Bề rộng nhỏ nhất của phần chứa ô (px). */
const MIN_INNER_WIDTH = 200;

/** Tính lưới ảo hoá; chạy lại mỗi khi cuộn, nên không cấp phát gì ngoài các ô đang nhìn thấy. */
export function useVirtualGrid({
  count,
  tileWidth: wanted,
  tileHeight: heightOf,
  gap,
  paddingX,
  bottomPad = 0,
  overscan = 3,
}: VirtualGridOptions): VirtualGrid {
  const containerRef = useRef<HTMLDivElement>(null);
  const [viewport, setViewport] = useState(INITIAL_VIEWPORT);
  const [scrollTop, setScrollTop] = useState(0);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => setViewport({ width: el.clientWidth, height: el.clientHeight });
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const inner = Math.max(MIN_INNER_WIDTH, viewport.width - paddingX);
  const columns = Math.max(1, Math.floor((inner + gap) / (wanted + gap)));
  const tileWidth = Math.floor((inner - gap * (columns - 1)) / columns);
  const tileHeight = heightOf(tileWidth);
  const rowHeight = tileHeight + gap;
  const rows = Math.ceil(count / columns);

  const firstRow = Math.max(0, Math.floor(scrollTop / rowHeight) - overscan);
  const endRow = Math.min(rows, Math.ceil((scrollTop + viewport.height) / rowHeight) + overscan);
  const tiles: VirtualTile[] = [];
  for (let index = firstRow * columns; index < Math.min(count, endRow * columns); index++) {
    tiles.push({
      index,
      left: (index % columns) * (tileWidth + gap),
      top: Math.floor(index / columns) * rowHeight,
    });
  }

  const reveal = useCallback(
    (index: number) => {
      const el = containerRef.current;
      if (!el || index < 0) return;
      const top = Math.floor(index / columns) * rowHeight;
      const bottom = top + rowHeight + bottomPad;
      if (top < el.scrollTop) el.scrollTop = top;
      else if (bottom > el.scrollTop + el.clientHeight) el.scrollTop = bottom - el.clientHeight;
    },
    [columns, rowHeight, bottomPad],
  );

  return {
    containerRef,
    onScroll: useCallback((e: UIEvent<HTMLElement>) => setScrollTop(e.currentTarget.scrollTop), []),
    columns,
    tileWidth,
    tileHeight,
    totalHeight: Math.max(0, rows * rowHeight - gap),
    tiles,
    reveal,
  };
}
