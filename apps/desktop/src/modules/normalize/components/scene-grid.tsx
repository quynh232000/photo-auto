/**
 * @module modules/normalize/components/scene-grid
 * Lưới ảnh của một cảnh, vẽ trực tiếp theo recipe nên thấy ngay kết quả khi kéo thanh trượt. Chọn ảnh
 * như ở Thư viện; nhấp đúp để mở Chỉnh màu.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { useEffect, useRef } from "react";
import { selectByClick } from "@/core/lib/selection";
import { Icon, useVirtualGrid } from "@/core/ui";
import { basename, signed } from "../lib/labels";
import { hasOwnAdjust, hasOwnStrength } from "../lib/preview";
import { useNormalizeStore } from "../store/normalize.store";
import type { ScenePhotoView } from "../types";
import { PhotoTile } from "./photo-tile";

/** Khoảng cách giữa các ô (px). */
const GAP = 12;
/** Chiều cao dòng tên file (px). */
const FOOTER_HEIGHT = 26;
/** Khoảng trống dưới cùng để thanh thao tác nổi không che hàng cuối (px). */
const BOTTOM_PAD = 76;
/** Lề trái + phải của khung cuộn (`px-4`, px). */
const PADDING_X = 32;

const imageHeightOf = (width: number) => Math.round(width * 0.7);
const tileHeightOf = (width: number) => imageHeightOf(width) + FOOTER_HEIGHT;

/** Thuộc tính của {@link SceneGrid}. */
export interface SceneGridProps {
  /** Ảnh của cảnh theo thứ tự chụp. */
  photos: ReadonlyArray<ScenePhotoView>;
  /** Recipe để vẽ từng ảnh, cùng thứ tự với `photos`. */
  recipes: ReadonlyArray<EditRecipe>;
  /** Độ mạnh chung của dự án, để đánh dấu ảnh đặt độ mạnh riêng. */
  strength: number;
  /** Ảnh đang làm màu da chuẩn, để đánh dấu. */
  referenceId: number | null;
  /** Mở một ảnh ở Chỉnh màu. */
  onDevelop: (photoId: number) => void;
}

/** Lưới ảnh ảo hoá của một cảnh. */
export function SceneGrid({ photos, recipes, strength, referenceId, onDevelop }: SceneGridProps) {
  const tileSize = useNormalizeStore((s) => s.tileSize);
  const selectedIds = useNormalizeStore((s) => s.selectedIds);
  const activeId = useNormalizeStore((s) => s.activeId);
  const setSelection = useNormalizeStore((s) => s.setSelection);
  /** Ảnh đang trỏ vừa đổi do bấm chuột. */
  const pointerRef = useRef(false);
  const grid = useVirtualGrid({
    count: photos.length,
    tileWidth: tileSize,
    tileHeight: tileHeightOf,
    gap: GAP,
    paddingX: PADDING_X,
    bottomPad: BOTTOM_PAD,
    overscan: 1,
  });
  const { reveal } = grid;

  // Đi bằng phím hoặc vừa quay lại từ Chỉnh màu thì cuộn tới ảnh đang trỏ. Bấm chuột thì không: lưới
  // nhảy giữa hai lần bấm sẽ làm hỏng thao tác nhấp đúp.
  const activeIndex = photos.findIndex((p) => p.photo.id === activeId);
  useEffect(() => {
    const byPointer = pointerRef.current;
    pointerRef.current = false;
    if (!byPointer) reveal(activeIndex);
  }, [activeIndex, reveal]);

  const click = (e: React.MouseEvent, id: number) => {
    pointerRef.current = id !== activeId;
    const order = photos.map((p) => p.photo.id);
    setSelection(selectByClick({ selectedIds, activeId }, order, id, e));
  };

  return (
    <div
      ref={grid.containerRef}
      onScroll={grid.onScroll}
      className="h-full overflow-y-auto px-4 pt-4"
      style={{ paddingBottom: BOTTOM_PAD }}
    >
      <div className="relative" style={{ height: grid.totalHeight }}>
        {grid.tiles.map(({ index, left, top }) => {
          const view = photos[index];
          const recipe = recipes[index];
          if (!view || !recipe) return null;
          const { id, sourcePath, flag } = view.photo;
          const selected = selectedIds.includes(id);
          return (
            <button
              key={id}
              type="button"
              data-photo={id}
              aria-pressed={selected}
              onClick={(e) => click(e, id)}
              onDoubleClick={() => onDevelop(id)}
              style={{ left, top, width: grid.tileWidth, height: grid.tileHeight }}
              className={`absolute flex flex-col overflow-hidden rounded-md text-left transition-colors ${
                selected
                  ? `bg-neutral-700 ring-2 ${id === activeId ? "ring-lamp-400" : "ring-lamp-600"}`
                  : "bg-panel hover:bg-raised"
              }`}
            >
              <span className={flag === "reject" ? "opacity-35 grayscale" : ""}>
                <PhotoTile
                  view={view}
                  recipe={recipe}
                  width={grid.tileWidth}
                  height={imageHeightOf(grid.tileWidth)}
                />
              </span>
              <span className="flex min-h-0 w-full flex-1 items-center justify-between gap-2 px-2 text-[12px]">
                <span className="truncate text-neutral-300">{basename(sourcePath)}</span>
                <PhotoNotes view={view} strength={strength} isReference={id === referenceId} />
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** Ghi chú cuối dòng tên: ảnh màu da chuẩn, đã loại, độ mạnh riêng, chỉnh tay riêng. */
function PhotoNotes({
  view,
  strength,
  isReference,
}: {
  view: ScenePhotoView;
  strength: number;
  isReference: boolean;
}) {
  const { basic, normalize } = view.recipe;
  return (
    <span className="flex shrink-0 items-center gap-1.5 text-neutral-500">
      {isReference ? (
        <span
          title="Các cảnh chưa khoá được cân cho da giống ảnh này"
          className="text-lamp-300 flex items-center gap-1"
        >
          <Icon name="face" className="h-3.5 w-3.5" />
          Da chuẩn
        </span>
      ) : null}
      {view.photo.flag === "reject" ? <span className="text-red-400">Đã loại</span> : null}
      {hasOwnStrength(view.recipe, strength) ? (
        <span title="Độ mạnh đặt riêng cho ảnh này ở Chỉnh màu" className="tabular-nums">
          {Math.round(normalize.strength * 100)}%
        </span>
      ) : null}
      {hasOwnAdjust(view.recipe) ? (
        <span
          title={`Chỉnh tay riêng, cộng thêm lên kết quả cân: phơi sáng ${signed(basic.exposure, 2)}, nhiệt độ ${signed(basic.temp_offset)} K, tint ${signed(basic.tint_offset)}`}
        >
          <Icon name="sliders" className="text-lamp-300 h-3.5 w-3.5" />
        </span>
      ) : null}
    </span>
  );
}
