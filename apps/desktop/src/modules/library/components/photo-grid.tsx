/**
 * @module modules/library/components/photo-grid
 * Lưới ảnh ảo hoá (chỉ dựng các hàng đang nằm trong khung nhìn + vùng đệm) để duyệt mượt
 * hàng nghìn ảnh RAW ở 60 fps. Mỗi ảnh hiện theo đúng chỉnh sửa của nó và mang dấu nếu đã chỉnh. Ảnh đã lọc tự động có
 * thêm điểm AI và nút mở nhóm chụp liên tiếp.
 */
import { useEffect, useMemo, useRef } from "react";
import { useKeyHints } from "@/core/hotkeys";
import { Icon, useVirtualGrid } from "@/core/ui";
import {
  explainParts,
  explainSuggestion,
  FlagBadge,
  type PhotoScore,
  scorePoints,
} from "@/modules/culling";
import { EditedPhoto } from "@/modules/edited-photo";
import { useSetFlag } from "../hooks/use-library";
import { basename, colorLabelBarClass } from "../lib/format";
import { LIBRARY_COMMANDS } from "../lib/shortcuts";
import { useLibraryStore } from "../store/library.store";
import type { Flag, Photo } from "../types";

/** Khoảng cách giữa các ô ảnh (px). */
const GAP = 14;
/** Chiều cao phần chân thẻ (tên file + sao) (px). */
const FOOTER_HEIGHT = 28;
/** Khoảng trống dưới cùng để thanh thao tác nổi không che hàng cuối (px). */
const BOTTOM_PAD = 84;
/** Lề trái + phải của khung cuộn (`px-4`, px). */
const PADDING_X = 32;

/** Chiều cao phần ảnh của một ô (px). */
const thumbHeightOf = (width: number) => Math.round(width * 0.72);
const tileHeightOf = (width: number) => thumbHeightOf(width) + FOOTER_HEIGHT;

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
  const { hint, keyOf } = useKeyHints();
  const originalKey = keyOf(LIBRARY_COMMANDS.original);
  /** Ảnh đang trỏ vừa đổi do bấm chuột. */
  const pointerRef = useRef(false);
  const setFlag = useSetFlag();

  const tileSize = useLibraryStore((s) => s.tileSize);
  const selectedIds = useLibraryStore((s) => s.selectedIds);
  const activeId = useLibraryStore((s) => s.activeId);
  const showOriginal = useLibraryStore((s) => s.showOriginal);
  const selectSingle = useLibraryStore((s) => s.selectSingle);
  const toggleSelect = useLibraryStore((s) => s.toggleSelect);
  const selectRange = useLibraryStore((s) => s.selectRange);
  const setBurstReviewId = useLibraryStore((s) => s.setBurstReviewId);
  const setLoupePhotoId = useLibraryStore((s) => s.setLoupePhotoId);

  const { containerRef, onScroll, columns, tileWidth, tileHeight, totalHeight, tiles, reveal } =
    useVirtualGrid({
      count: photos.length,
      tileWidth: tileSize,
      tileHeight: tileHeightOf,
      gap: GAP,
      paddingX: PADDING_X,
      bottomPad: BOTTOM_PAD,
    });
  const thumbHeight = thumbHeightOf(tileWidth);

  useEffect(() => {
    onColumnsChange?.(columns);
  }, [columns, onColumnsChange]);

  const orderedIds = useMemo(() => photos.map((p) => p.id), [photos]);
  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  // Di chuyển bằng phím thì cuộn theo ảnh đang trỏ. Bấm chuột thì không: lưới nhảy giữa hai lần
  // bấm sẽ làm hỏng thao tác nhấp đúp.
  const activeIndex = activeId === null ? -1 : orderedIds.indexOf(activeId);
  useEffect(() => {
    const byPointer = pointerRef.current;
    pointerRef.current = false;
    if (!byPointer) reveal(activeIndex);
  }, [activeIndex, reveal]);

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
      onScroll={onScroll}
      className="min-h-0 flex-1 overflow-auto px-4 pt-4"
      style={{ paddingBottom: BOTTOM_PAD }}
    >
      <div className="relative w-full" style={{ height: `${totalHeight}px` }}>
        {tiles.map(({ index, left, top }) => {
          const photo = photos[index];
          if (!photo) return null;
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
              style={{ top, left, width: tileWidth, height: tileHeight }}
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
                  className="bg-well relative block w-full overflow-hidden"
                  style={{ height: `${thumbHeight}px` }}
                >
                  <EditedPhoto
                    photo={photo}
                    original={showOriginal}
                    alt={basename(photo.sourcePath)}
                    className={isRejected ? "opacity-35 grayscale" : ""}
                  />
                  <span className="absolute top-2 left-2">
                    <FlagBadge flag={photo.flag} byAi={byAi} />
                  </span>
                  {photo.edited ? (
                    <span
                      role="img"
                      aria-label="Đã chỉnh"
                      title={`Đã chỉnh${originalKey ? `. Giữ phím ${originalKey} để xem ảnh gốc` : ""}`}
                      className="absolute bottom-1.5 left-1.5 rounded-md bg-black/70 p-1 text-neutral-100"
                    >
                      <Icon name="sliders" className="h-3.5 w-3.5" />
                    </span>
                  ) : null}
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
                  title={`${score.isBest ? "Ảnh tốt nhất nhóm. " : ""}${hint("Duyệt nhóm chụp liên tiếp", LIBRARY_COMMANDS.burst)}`}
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
