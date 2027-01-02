/**
 * @module modules/edited-photo/hooks/use-lut-loader
 * Đọc LUT sáng tạo mà recipe tham chiếu. Nhớ theo hash trong React Query, nên mỗi LUT chỉ đọc từ đĩa một lần, dùng chung
 * cho mọi màn.
 */
import type { Lut3DData, LutRef } from "@photo-auto/gl-pipeline";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { loadLut } from "../api/recipe.api";
import { recipeKeys } from "../api/recipe.keys";
import type { CreativeLut, LoadedCubeLut } from "../types";

/**
 * Đổi DTO từ Rust sang dữ liệu nạp GPU.
 * @param loaded LUT trả từ `develop_pick_cube_lut` hoặc `develop_load_lut`
 */
export function toCreativeLut({ hash, name, size, data }: LoadedCubeLut): CreativeLut {
  return { hash, name, lut: { size, data: new Float32Array(data) } };
}

/** Truy vấn React Query của một LUT, cho `useQuery` hoặc `fetchQuery`. Nội dung theo hash nên không bao giờ cũ. */
export const lutQuery = ({ hash, name }: Pick<LutRef, "hash" | "name">) => ({
  queryKey: recipeKeys.lut(hash),
  queryFn: async () => toCreativeLut(await loadLut(hash, name)),
  staleTime: Number.POSITIVE_INFINITY,
  retry: false,
});

/**
 * Trả hàm đọc LUT mà một recipe tham chiếu.
 * @returns hàm trả `null` khi recipe không dùng LUT, hoặc LUT không đọc được
 */
export function useLutLoader(): (ref: LutRef | null) => Promise<Lut3DData | null> {
  const qc = useQueryClient();
  return useCallback(
    async (ref) => {
      if (!ref) return null;
      const loaded = await qc.fetchQuery(lutQuery(ref)).catch(() => null);
      return loaded?.lut ?? null;
    },
    [qc],
  );
}
