/**
 * @module modules/normalize/components/scene-list
 * Cột trái của màn Cảnh: các cảnh theo giờ chụp kèm ảnh đại diện vẽ theo kết quả cân, giờ chụp, số
 * ảnh, màu ánh sáng và tình trạng (cần duyệt, đã khoá). Lọc được riêng cảnh cần duyệt.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { useEffect } from "react";
import { Button, Icon, Segmented, useVirtualGrid } from "@/core/ui";
import { useCeremonies } from "../hooks/use-ceremony";
import { count, ISSUE_TEXT, needsReview, timeRange } from "../lib/labels";
import { useNormalizeStore } from "../store/normalize.store";
import type { SceneView } from "../types";
import { PhotoTile } from "./photo-tile";

/** Cỡ ảnh đại diện (px). */
const COVER = { width: 112, height: 76 };
/** Lề trong của một mục (`p-2`, px). */
const ITEM_PADDING = 8;
/** Khoảng cách giữa các mục và lề của danh sách (px). */
const GAP = 4;
const PADDING_X = 16;

/** Thuộc tính của {@link SceneList}. */
export interface SceneListProps {
  /** Cảnh cần liệt kê (đã lọc). */
  scenes: ReadonlyArray<SceneView>;
  /** Tổng số cảnh. */
  total: number;
  /** Số cảnh cần duyệt. */
  reviewCount: number;
  /** Cảnh đang xem. */
  currentId: number;
  /** Recipe để vẽ ảnh đại diện theo id cảnh (gồm phần đang kéo và chế độ trước / sau). */
  covers: ReadonlyMap<number, EditRecipe>;
}

/** Danh sách cảnh ảo hoá. */
export function SceneList({ scenes, total, reviewCount, currentId, covers }: SceneListProps) {
  const openScene = useNormalizeStore((s) => s.openScene);
  const onlyReview = useNormalizeStore((s) => s.onlyReview);
  const setOnlyReview = useNormalizeStore((s) => s.setOnlyReview);
  const grid = useVirtualGrid({
    count: scenes.length,
    tileWidth: Number.POSITIVE_INFINITY,
    tileHeight: () => COVER.height + ITEM_PADDING * 2,
    gap: GAP,
    paddingX: PADDING_X,
  });
  const ceremonies = useCeremonies().data;
  /** Tên phần lễ của cảnh, nếu đã đặt. */
  const ceremonyName = (sceneId: number) => {
    const id = ceremonies?.scenes.find((s) => s.sceneId === sceneId)?.ceremonyId;
    const item = id ? ceremonies?.items.find((c) => c.id === id) : undefined;
    return item ? [item.group, item.name].filter(Boolean).join(" · ") : null;
  };
  const { reveal } = grid;
  const currentIndex = scenes.findIndex((s) => s.id === currentId);
  useEffect(() => reveal(currentIndex), [currentIndex, reveal]);

  return (
    <aside className="bg-panel flex w-[288px] shrink-0 flex-col border-r border-black/40">
      <div className="px-3 pt-3 pb-2">
        <Segmented
          value={onlyReview ? "review" : "all"}
          onChange={(v) => setOnlyReview(v === "review")}
          options={[
            { value: "all", label: "Tất cả", count: total },
            {
              value: "review",
              label: "Cần duyệt",
              count: reviewCount,
              title: "Cảnh mà app không chắc về độ sáng hoặc màu",
            },
          ]}
        />
      </div>
      <div
        ref={grid.containerRef}
        onScroll={grid.onScroll}
        className="min-h-0 flex-1 overflow-y-auto px-2 pb-2"
      >
        {scenes.length === 0 ? (
          <div className="flex flex-col items-center gap-3 px-4 py-10 text-center text-neutral-400">
            <Icon name="check" className="h-6 w-6 text-emerald-400" />
            Không còn cảnh nào cần duyệt.
            <Button onClick={() => setOnlyReview(false)}>Xem mọi cảnh</Button>
          </div>
        ) : null}
        <div className="relative" style={{ height: grid.totalHeight }}>
          {grid.tiles.map(({ index, left, top }) => {
            const scene = scenes[index];
            if (!scene) return null;
            const current = scene.id === currentId;
            const ceremony = ceremonyName(scene.id);
            return (
              <button
                key={scene.id}
                type="button"
                aria-current={current}
                onClick={() => openScene(scene.id)}
                style={{ left, top, width: grid.tileWidth, height: grid.tileHeight }}
                className={`absolute flex items-center gap-3 rounded-lg p-2 text-left transition-colors ${
                  current ? "bg-raised" : "hover:bg-bar"
                }`}
              >
                <span
                  className={`block shrink-0 overflow-hidden rounded ${current ? "ring-lamp-400 ring-2" : ""}`}
                >
                  <PhotoTile
                    view={scene.cover}
                    recipe={covers.get(scene.id) ?? scene.cover.recipe}
                    {...COVER}
                  />
                </span>
                <span className={`flex min-w-0 flex-col ${ceremony ? "gap-0.5" : "gap-1"}`}>
                  <span className="truncate font-medium text-neutral-100 tabular-nums">
                    {timeRange(scene)}
                  </span>
                  {ceremony ? (
                    <span title={ceremony} className="text-lamp-300 truncate text-[12px] leading-4">
                      {ceremony}
                    </span>
                  ) : null}
                  <span className="truncate text-[12px] leading-4 text-neutral-400 tabular-nums">
                    {count(scene.count)} ảnh · {Math.round(scene.kelvin / 50) * 50} K
                  </span>
                  <SceneState scene={scene} />
                </span>
              </button>
            );
          })}
        </div>
      </div>
    </aside>
  );
}

/** Dòng tình trạng của cảnh; trống khi không có gì đáng nói. */
function SceneState({ scene }: { scene: SceneView }) {
  if (scene.locked) {
    return (
      <span className="flex items-center gap-1 text-[12px] text-neutral-500">
        <Icon name="lock" className="h-3 w-3" />
        Đã khoá
      </span>
    );
  }
  if (!needsReview(scene)) return null;
  return (
    <span
      title={scene.issues.map((i) => ISSUE_TEXT[i]).join("\n")}
      className="flex items-center gap-1 text-[12px] text-amber-400"
    >
      <Icon name="warning" className="h-3 w-3" />
      Cần duyệt
    </span>
  );
}
