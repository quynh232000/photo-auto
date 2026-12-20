/**
 * @module modules/library/components/photo-grid
 * Lưới ảnh ảo hoá (chỉ dựng các hàng đang nằm trong khung nhìn + vùng đệm) để duyệt mượt
 * hàng nghìn ảnh RAW ở 60 fps. Ảnh đã lọc tự động có thêm điểm AI và nút mở nhóm chụp liên tiếp.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { Icon } from "@/core/ui";
import {
  explainParts,
  explainSuggestion,
  FlagBadge,
  type PhotoScore,
  scorePoints,
} from "@/modules/culling";
import { useSetFlag } from "../hooks/use-library";
import { basename, colorLabelBarClass } from "../lib/format";
import { useLibraryStore } from "../store/library.store";
import type { Flag, Photo } from "../types";

/** Khoảng cách giữa các ô ảnh (px). */
const GAP = 14;
/** Chiều cao phần chân thẻ (tên file + sao) (px). */
const FOOTER_HEIGHT = 28;
/** Khoảng trống dưới cùng để thanh thao tác nổi không che hàng cuối (px). */
const BOTTOM_PAD = 84;
/** Số hàng đệm dựng thêm phía trên và phía dưới vùng nhìn thấy. */
const OVERSCAN_ROWS = 3;

/** Thuộc tính của {@link PhotoGrid}. */
export interface PhotoGridProps {
  /** Danh sách ảnh đã lọc. */
  photos: Photo[];
  /** Điểm AI theo id ảnh (rỗng khi chưa lọc tự động). */
  scores: ReadonlyMap<number, PhotoScore>;
  /** Báo số cột hiện tại lên component cha (cho phím mũi tên lên/xuống). */
  onColumnsChange?: (columns: number) => void;
}

/** Lưới ảnh ảo hoá hỗ trợ chọn đơn, Ctrl/Cmd-click, Shift-click và nhấp đúp mở xem lớn. */
export function PhotoGrid({ photos, scores, onColumnsChange }: PhotoGridProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  /** Ảnh đang trỏ vừa đổi do bấm chuột. */
  const pointerRef = useRef(false);
  const setFlag = useSetFlag();
  const [viewport, setViewport] = useState({ width: 960, height: 640 });
  const [scrollTop, setScrollTop] = useState(0);

  const tileSize = useLibraryStore((s) => s.tileSize);
  const selectedIds = useLibraryStore((s) => s.selectedIds);
  const activeId = useLibraryStore((s) => s.activeId);
  const selectSingle = useLibraryStore((s) => s.selectSingle);
  const toggleSelect = useLibraryStore((s) => s.toggleSelect);
  const selectRange = useLibraryStore((s) => s.selectRange);
  const setBurstReviewId = useLibraryStore((s) => s.setBurstReviewId);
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

  // Di chuyển bằng phím thì cuộn theo ảnh đang trỏ. Bấm chuột thì không: lưới nhảy giữa hai lần
  // bấm sẽ làm hỏng thao tác nhấp đúp.
  const activeIndex = activeId === null ? -1 : orderedIds.indexOf(activeId);
  useEffect(() => {
    const el = containerRef.current;
    const byPointer = pointerRef.current;
    pointerRef.current = false;
    if (!el || activeIndex < 0 || byPointer) return;
    const top = Math.floor(activeIndex / columns) * rowHeight;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + rowHeight + BOTTOM_PAD > el.scrollTop + el.clientHeight) {
      el.scrollTop = top + rowHeight + BOTTOM_PAD - el.clientHeight;
    }
  }, [activeIndex, columns, rowHeight]);

  const handleTileClick = (e: React.MouseEvent, id: number) => {
    pointerRef.current = id !== activeId;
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
      className="min-h-0 flex-1 overflow-auto px-4 pt-4"
      style={{ paddingBottom: BOTTOM_PAD }}
    >
      <div className="relative w-full" style={{ height: `${totalHeight}px` }}>
        {visiblePhotos.map(({ photo, row, col }) => {
          const isSelected = selectedSet.has(photo.id);
          const isActive = activeId === photo.id;
          const labelBar = colorLabelBarClass(photo.colorLabel);
          const isRejected = photo.flag === "reject";
          const score = scores.get(photo.id);
          const burstId = score?.burstId ?? null;
          const byAi = photo.flagSource === "ai";

          const quickFlag = (flag: Flag) =>
            setFlag.mutate({ ids: [photo.id], flag: photo.flag === flag && !byAi ? "none" : flag });

          return (
            <div
              key={photo.id}
              className="group absolute"
              style={{
                top: `${row * rowHeight}px`,
                left: `${col * (cellWidth + GAP)}px`,
                width: `${cellWidth}px`,
                height: `${thumbHeight + FOOTER_HEIGHT}px`,
              }}
            >
              {/* Ảnh đại diện nhóm: hai mép ảnh ló phía sau, như một xấp ảnh. */}
              {score?.isBest && burstId !== null ? (
                <>
                  <span className="absolute inset-x-4 -top-1.5 h-4 rounded-t-md bg-neutral-800" />
                  <span className="absolute inset-x-2 -top-[3px] h-4 rounded-t-md bg-neutral-700" />
                </>
              ) : null}
              <button
                type="button"
                onClick={(e) => handleTileClick(e, photo.id)}
                onDoubleClick={() => {
                  selectSingle(photo.id);
                  setLoupePhotoId(photo.id);
                }}
                className={`relative flex h-full w-full flex-col overflow-hidden rounded-md text-left transition-colors ${
                  isSelected
                    ? `bg-neutral-700 ring-2 ${isActive ? "ring-lamp-400" : "ring-lamp-600"}`
                    : "bg-panel hover:bg-raised"
                }`}
              >
                <span
                  className="bg-well relative flex w-full items-center justify-center overflow-hidden"
                  style={{ height: `${thumbHeight}px` }}
                >
                  <img
                    src={paAssetUrl("thumbs", photo.fileHash)}
                    alt={basename(photo.sourcePath)}
                    loading="lazy"
                    decoding="async"
                    draggable={false}
                    className={`h-full w-full object-contain ${isRejected ? "opacity-35 grayscale" : ""}`}
                  />
                  <span className="absolute top-2 left-2">
                    <FlagBadge flag={photo.flag} byAi={byAi} />
                  </span>
                  {labelBar ? (
                    <span className={`absolute inset-x-0 bottom-0 h-1 ${labelBar}`} />
                  ) : null}
                </span>

                <span className="flex h-7 w-full items-center justify-between gap-2 px-2 text-[12.5px]">
                  <span
                    className="truncate text-neutral-300"
                    title={
                      photo.decodeSupport === "preview_only" ? "Chỉ có ảnh nhúng/JPEG" : undefined
                    }
                  >
                    {basename(photo.sourcePath)}
                  </span>
                  <span className="flex shrink-0 items-center gap-1.5">
                    {photo.rating > 0 ? (
                      <span className="text-lamp-400">{"★".repeat(photo.rating)}</span>
                    ) : null}
                    {score ? (
                      <span
                        title={`${explainSuggestion(score)}\n${explainParts(score)}`}
                        className="text-neutral-400 tabular-nums"
                      >
                        {scorePoints(score)}
                      </span>
                    ) : null}
                  </span>
                </span>
              </button>

              {/* Giữ/loại nhanh khi rê chuột, không cần chọn ảnh trước. */}
              <span className="absolute top-1.5 right-1.5 flex gap-1 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                <QuickFlag icon="check" label="Giữ ảnh này" onClick={() => quickFlag("pick")} />
                <QuickFlag icon="close" label="Loại ảnh này" onClick={() => quickFlag("reject")} />
              </span>

              {score && burstId !== null ? (
                <button
                  type="button"
                  onClick={() => {
                    selectSingle(photo.id);
                    setBurstReviewId(burstId);
                  }}
                  title={`${score.isBest ? "Ảnh tốt nhất nhóm. " : ""}Duyệt nhóm chụp liên tiếp (G)`}
                  style={{ bottom: `${FOOTER_HEIGHT + 7}px` }}
                  className={`hover:bg-lamp-400 absolute right-1.5 flex items-center gap-1 rounded-md bg-black/70 px-1.5 py-0.5 text-[12px] font-medium transition-colors hover:text-neutral-950 ${
                    score.isBest ? "text-emerald-300" : "text-neutral-200"
                  }`}
                >
                  <Icon name="stack" className="h-3.5 w-3.5" />
                  {score.burstSize}
                </button>
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}

/** Nút tròn nhỏ trên góc ảnh. */
function QuickFlag({
  icon,
  label,
  onClick,
}: {
  icon: "check" | "close";
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={onClick}
      className={`flex h-7 w-7 items-center justify-center rounded-full bg-black/75 text-neutral-100 transition-colors ${
        icon === "check" ? "hover:bg-emerald-600" : "hover:bg-red-600"
      }`}
    >
      <Icon name={icon} className="h-3.5 w-3.5" />
    </button>
  );
}
