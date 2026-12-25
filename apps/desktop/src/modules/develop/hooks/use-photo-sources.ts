/**
 * @module modules/develop/hooks/use-photo-sources
 * Nguồn hình của ảnh đang mở và các ảnh kề nó, để vùng xem tải sẵn. Cách đọc ảnh nguồn JPEG phụ thuộc engine màu
 * của recipe, và ảnh đã xoá vật thể phải lên màn hình với vật đã biến mất, nên hook đọc recipe của từng ảnh trước.
 */
import { type EditRecipe, ENGINE_VERSION, retouchOf } from "@photo-auto/gl-pipeline";
import { useQueries } from "@tanstack/react-query";
import { useMemo } from "react";
import { getRecipe } from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { type PhotoSource, photoSource } from "../lib/photo-source";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";

/** Phần của recipe quyết định hình cần tải. */
type Needs = Pick<EditRecipe, "engine_version" | "retouch_ops">;

/**
 * Nguồn hình cho vùng xem.
 * @param photos ảnh đang mở, rồi các ảnh kề theo thứ tự nên tải trước
 * @returns cùng thứ tự với `photos`, bỏ ảnh kề chưa đọc được recipe; rỗng khi chưa biết recipe của ảnh đang mở.
 *   Mảng chỉ đổi khi có hình khác cần tải
 */
export function usePhotoSources(photos: readonly DevelopPhoto[]): readonly PhotoSource[] {
  const saved = useQueries({
    queries: photos.map(({ id }) => ({
      queryKey: developKeys.recipe(id),
      queryFn: () => getRecipe(id),
    })),
    combine: (results) =>
      results.map(({ data }): Needs | null =>
        data === undefined
          ? null
          : {
              engine_version: data?.recipe.engine_version ?? ENGINE_VERSION,
              retouch_ops: [...(data ? retouchOf(data.recipe) : [])],
            },
      ),
  });
  // Ảnh đang chỉnh theo recipe đang hiện, có thể mới hơn bản đã lưu.
  const editedPhoto = useDevelopStore((s) => s.photoId);
  const editedEngine = useDevelopStore((s) => s.recipe.engine_version);

  const needs = photos.map(({ id }, i): Needs | null => {
    const recipe = saved[i] ?? null;
    if (id !== editedPhoto) return recipe;
    return { engine_version: editedEngine, retouch_ops: recipe?.retouch_ops ?? [] };
  });
  // Không kể các vật đã xoá: đổi chúng thì vùng xem tự dựng lại phần đổi, không phải tải lại ảnh.
  const signature = photos.map(({ id }, i) => `${id}:${needs[i]?.engine_version}`).join("|");
  // biome-ignore lint/correctness/useExhaustiveDependencies: `signature` đại diện cho cả `photos` lẫn `needs`
  return useMemo(() => {
    if (!needs[0]) return [];
    return photos.flatMap((photo, i) => {
      const recipe = needs[i];
      return recipe ? [photoSource(photo, recipe)] : [];
    });
  }, [signature]);
}
