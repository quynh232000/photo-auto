/**
 * @module modules/library/components/photo-grid
 * Lưới ảnh ảo hoá (chỉ dựng các hàng đang nằm trong khung nhìn + vùng đệm) để duyệt mượt
 * hàng nghìn ảnh RAW ở 60 fps.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { basename, colorLabelBarClass } from "../lib/format";
import { useLibraryStore } from "../store/library.store";
import type { Photo } from "../types";

/** Khoảng cách giữa các ô ảnh (px). */
const GAP = 10;
/** Chiều cao phần chân thẻ (tên file + sao) (px). */
const FOOTER_HEIGHT = 28;
/** Số hàng đệm dựng thêm phía trên và phía dưới vùng nhìn thấy. */
const OVERSCAN_ROWS = 3;

/** Thuộc tính của {@link PhotoGrid}. */
export interface PhotoGridProps {
  /** Danh sách ảnh đã lọc. */
  photos: Photo[];
  /** Báo số cột hiện tại lên component cha (cho phím mũi tên lên/xuống). */
  onColumnsChange?: (columns: number) => void;
}

/** Lưới ảnh ảo hoá hỗ trợ chọn đơn, Ctrl/Cmd-click, Shift-click và nhấp đúp mở xem lớn. */
export function PhotoGrid({ photos, onColumnsChange }: PhotoGridProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [viewport, setViewport] = useState({ width: 960, height: 640 });
  const [scrollTop, setScrollTop] = useState(0);

  const tileSize = useLibraryStore((s) => s.tileSize);
  const selectedIds = useLibraryStore((s) => s.selectedIds);
  const activeId = useLibraryStore((s) => s.activeId);
  const selectSingle = useLibraryStore((s) => s.selectSingle);
  const toggleSelect = useLibraryStore((s) => s.toggleSelect);
  const selectRange = useLibraryStore((s) => s.selectRange);
  const setLoupePhotoId = useLibraryStore((s) => s.setLoupePhotoId);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => setViewport({ width: el.clientWidth, height: el.clientHeight });
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const innerWidth = Math.max(200, viewport.width - 32);
  const columns = Math.max(1, Math.floor((innerWidth + GAP) / (tileSize + GAP)));
  const cellWidth = Math.floor((innerWidth - GAP * (columns - 1)) / columns);
  const thumbHeight = Math.round(cellWidth * 0.72);
  const rowHeight = thumbHeight + FOOTER_HEIGHT + GAP;

  useEffect(() => {
    onColumnsChange?.(columns);
  }, [columns, onColumnsChange]);

  const orderedIds = useMemo(() => photos.map((p) => p.id), [photos]);
  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const totalRows = Math.ceil(photos.length / columns);
  const totalHeight = Math.max(0, totalRows * rowHeight - GAP);

  const startRow = Math.max(0, Math.floor(scrollTop / rowHeight) - OVERSCAN_ROWS);
  const endRow = Math.min(
    totalRows,
    Math.ceil((scrollTop + viewport.height) / rowHeight) + OVERSCAN_ROWS,
  );

  const visiblePhotos = useMemo(() => {
    const result: Array<{ photo: Photo; row: number; col: number }> = [];
    for (let r = startRow; r < endRow; r++) {
      for (let c = 0; c < columns; c++) {
        const idx = r * columns + c;
        const photo = photos[idx];
        if (!photo) break;
        result.push({ photo, row: r, col: c });
      }
    }
    return result;
  }, [photos, startRow, endRow, columns]);

  const handleTileClick = (e: React.MouseEvent, id: number) => {
    if (e.shiftKey) {
      selectRange(orderedIds, id);
    } else if (e.ctrlKey || e.metaKey) {
      toggleSelect(id);
    } else {
      selectSingle(id);
    }
  };

  return (
    <div
      ref={containerRef}
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      className="flex-1 overflow-auto p-4"
    >
      <div className="relative w-full" style={{ height: `${totalHeight}px` }}>
        {visiblePhotos.map(({ photo, row, col }) => {
          const isSelected = selectedSet.has(photo.id);
          const isActive = activeId === photo.id;
          const labelBar = colorLabelBarClass(photo.colorLabel);
          const isRejected = photo.flag === "reject";

          return (
            <button
              key={photo.id}
              type="button"
              onClick={(e) => handleTileClick(e, photo.id)}
              onDoubleClick={() => {
                selectSingle(photo.id);
                setLoupePhotoId(photo.id);
              }}
              style={{
                position: "absolute",
                top: `${row * rowHeight}px`,
                left: `${col * (cellWidth + GAP)}px`,
                width: `${cellWidth}px`,
                height: `${thumbHeight + FOOTER_HEIGHT}px`,
              }}
              className={`group flex flex-col overflow-hidden rounded border text-left transition-colors ${
                isSelected
                  ? isActive
                    ? "border-sky-400 bg-neutral-800/90 ring-1 ring-sky-400/60"
                    : "border-sky-500/80 bg-neutral-800/80"
                  : "border-neutral-800 bg-neutral-900/70 hover:border-neutral-700"
              }`}
            >
              <div
                className="relative flex w-full items-center justify-center overflow-hidden bg-neutral-950"
                style={{ height: `${thumbHeight}px` }}
              >
                <img
                  src={paAssetUrl("thumbs", photo.fileHash)}
                  alt={basename(photo.sourcePath)}
                  loading="lazy"
                  decoding="async"
                  draggable={false}
                  className={`h-full w-full object-contain ${isRejected ? "opacity-40 grayscale" : ""}`}
                />

                {/* Huy hiệu cờ */}
                {photo.flag === "pick" && (
                  <span className="absolute top-1.5 left-1.5 rounded bg-emerald-600/90 px-1.5 py-0.5 text-[10px] font-semibold text-white">
                    P
                  </span>
                )}
                {photo.flag === "reject" && (
                  <span className="absolute top-1.5 left-1.5 rounded bg-red-600/90 px-1.5 py-0.5 text-[10px] font-semibold text-white">
                    X
                  </span>
                )}

                {photo.decodeSupport === "preview_only" && (
                  <span
                    title="Chỉ có ảnh nhúng/JPEG"
                    className="absolute top-1.5 right-1.5 rounded bg-neutral-900/80 px-1 py-0.5 text-[10px] text-neutral-300"
                  >
                    JPG
                  </span>
                )}

                {labelBar && (
                  <span className={`absolute right-0 bottom-0 left-0 h-1 ${labelBar}`} />
                )}
              </div>

              <div className="flex h-7 items-center justify-between gap-2 px-2 text-[11px]">
                <span className="truncate text-neutral-300">{basename(photo.sourcePath)}</span>
                {photo.rating > 0 && (
                  <span className="shrink-0 text-amber-400">{"★".repeat(photo.rating)}</span>
                )}
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}
