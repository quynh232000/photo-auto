/**
 * @module modules/develop/hooks/use-companions
 * Nạp vào store recipe của các ảnh đi cùng ảnh đang mở, rồi bật Chỉnh cùng lúc khi đã có đủ. Ảnh nào còn trong dòng Hoàn
 * tác cũng được theo dõi: nó bị đổi ở nơi khác (hoàn tác cả lượt, áp mức da…) thì store nhận bản mới.
 */
import { defaultRecipe } from "@photo-auto/gl-pipeline";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";
import { getRecipes } from "@/modules/edited-photo";
import { developKeys } from "../api/develop.keys";
import type { Recipes } from "../lib/live-edit";
import { useDevelopStore } from "../store/develop.store";

/** Đọc recipe đã lưu của các ảnh; ảnh chưa chỉnh thì là recipe mặc định. */
export async function readRecipes(photoIds: readonly number[]): Promise<Recipes> {
  const stored = await getRecipes(photoIds);
  return new Map(photoIds.map((id, i) => [id, stored[i]?.recipe ?? defaultRecipe()]));
}

/**
 * Theo dõi các ảnh đi cùng.
 * @param photoId ảnh đang mở
 * @param live các ảnh cần chỉnh cùng lúc, không kể ảnh đang mở; giữ nguyên tham chiếu khi không đổi
 * @param flush lưu mọi chỉnh sửa đang chờ, để bản đọc lên không cũ hơn store
 * @returns `ready` khi mọi ảnh ở `live` đã đổi theo được; `error` khi không đọc được recipe của chúng
 */
export function useCompanions(
  photoId: number,
  live: readonly number[],
  flush: () => Promise<void>,
): { ready: boolean; error: Error | null } {
  const opened = useDevelopStore((s) => s.photoId === photoId);
  const tracked = useDevelopStore((s) => s.companions.recipes);

  // Gồm cả ảnh đang mở, để đi qua lại trong nhóm không phải đọc lại.
  const ids = useMemo(() => {
    const others = new Set([...live, ...tracked.keys()]);
    return others.size > 0 ? [...others.add(photoId)].sort((a, b) => a - b) : [];
  }, [live, tracked, photoId]);

  const { data, error } = useQuery({
    queryKey: developKeys.companions(ids),
    queryFn: async () => {
      await flush();
      const seen = useDevelopStore.getState().companions.recipes;
      return { seen, fresh: await readRecipes(ids) };
    },
    enabled: opened && ids.length > 0,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });
  useEffect(() => {
    if (data) useDevelopStore.getState().syncCompanions(data.fresh, data.seen);
  }, [data]);

  const ready = live.every((id) => tracked.has(id));
  useEffect(() => {
    if (opened) useDevelopStore.getState().setLive(ready ? live : []);
  }, [opened, ready, live]);

  return { ready, error };
}
