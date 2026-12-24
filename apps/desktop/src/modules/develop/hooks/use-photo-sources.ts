/**
 * @module modules/develop/hooks/use-photo-sources
 * Nguồn hình của ảnh đang mở và các ảnh kề nó, để vùng xem tải sẵn. Cách đọc ảnh nguồn JPEG phụ thuộc engine màu
 * của recipe, nên hook đọc recipe của từng ảnh trước.
 */
import { type EditRecipe, ENGINE_VERSION } from "@photo-auto/gl-pipeline";
import { useQueries } from "@tanstack/react-query";
import { useMemo } from "react";
import { getRecipe } from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { type PhotoSource, photoSource } from "../lib/photo-source";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";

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
      results.map(({ data }): EditRecipe["engine_version"] | null =>
        data === undefined ? null : (data?.recipe.engine_version ?? ENGINE_VERSION),
      ),
  });
  // Ảnh đang chỉnh theo recipe đang hiện, có thể mới hơn bản đã lưu.
  const editedPhoto = useDevelopStore((s) => s.photoId);
  const editedEngine = useDevelopStore((s) => s.recipe.engine_version);

  const engines = photos.map(({ id }, i) =>
    id === editedPhoto ? editedEngine : (saved[i] ?? null),
  );
  const signature = photos.map(({ id }, i) => `${id}:${engines[i]}`).join("|");
  // biome-ignore lint/correctness/useExhaustiveDependencies: `signature` đại diện cho cả `photos` lẫn `engines`
  return useMemo(() => {
    if (!engines[0]) return [];
    return photos.flatMap((photo, i) => {
      const engine_version = engines[i];
      return engine_version ? [photoSource(photo, { engine_version })] : [];
    });
  }, [signature]);
}
