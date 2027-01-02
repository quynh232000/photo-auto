/**
 * @module modules/develop/hooks/use-creative-lut-sync
 * Giữ LUT sáng tạo trên GPU khớp với `recipe.lut_ref.hash`: mở ảnh, áp preset, dán recipe,
 * hoàn tác/làm lại hay nạp lịch sử đều đổi `lut_ref`, hook tự đọc LUT tương ứng trong kho của
 * dự án (`develop_load_lut`). Kết quả cache trong React Query theo hash nên mỗi LUT chỉ đọc một lần.
 */
import type { Lut3DData, LutRef } from "@photo-auto/gl-pipeline";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect } from "react";
import { loadLut } from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { type ActiveCreativeLut, useDevelopStore } from "../store/develop.store";
import type { LoadedCubeLut } from "../types";

/**
 * Đổi DTO từ Rust sang dữ liệu nạp GPU.
 * @param loaded LUT trả từ `develop_pick_cube_lut` hoặc `develop_load_lut`
 */
export function toActiveLut(loaded: LoadedCubeLut): ActiveCreativeLut {
  return {
    hash: loaded.hash,
    name: loaded.name,
    lut: { size: loaded.size, data: new Float32Array(loaded.data) },
  };
}

/**
 * Trả hàm ghi sẵn một LUT vừa chọn vào cache React Query, để hoàn tác/làm lại qua lại giữa các
 * LUT không phải đọc lại từ đĩa.
 */
export function useSeedLutCache(): (lut: ActiveCreativeLut) => void {
  const qc = useQueryClient();
  return (lut) => qc.setQueryData(developKeys.lut(lut.hash), lut);
}

/**
 * Trả hàm đọc LUT mà một recipe tham chiếu, dùng chung cache với {@link useCreativeLutSync}.
 * @returns hàm trả `null` khi recipe không dùng LUT, hoặc LUT không đọc được
 */
export function useLutLoader(): (ref: LutRef | null) => Promise<Lut3DData | null> {
  const qc = useQueryClient();
  return useCallback(
    async (ref) => {
      if (!ref) return null;
      const { hash, name } = ref;
      const loaded = await qc
        .fetchQuery({
          queryKey: developKeys.lut(hash),
          queryFn: async () => toActiveLut(await loadLut(hash, name)),
          staleTime: Number.POSITIVE_INFINITY,
          retry: false,
        })
        .catch(() => null);
      return loaded?.lut ?? null;
    },
    [qc],
  );
}

/**
 * Đồng bộ `creativeLut` (store Develop) với `recipe.lut_ref.hash`. Gọi một lần ở gốc màn Develop.
 * Lỗi (LUT không có trong dự án, recipe cũ dạng `local:<tên>`) ghi vào `creativeLutError` và bỏ LUT
 * khỏi GPU, để preview không hiển thị màu khác với file xuất.
 */
export function useCreativeLutSync(): void {
  const hash = useDevelopStore((s) => s.recipe.lut_ref?.hash ?? null);
  const name = useDevelopStore((s) => s.recipe.lut_ref?.name ?? "");
  const loadedHash = useDevelopStore((s) => s.creativeLut?.hash ?? null);
  const setCreativeLut = useDevelopStore((s) => s.setCreativeLut);
  const setCreativeLutError = useDevelopStore((s) => s.setCreativeLutError);

  const query = useQuery({
    queryKey: developKeys.lut(hash ?? ""),
    queryFn: async () => toActiveLut(await loadLut(hash ?? "", name)),
    enabled: hash !== null && hash !== loadedHash,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });

  useEffect(() => {
    if (hash === null) {
      if (loadedHash !== null) setCreativeLut(null);
      setCreativeLutError(null);
      return;
    }
    if (hash === loadedHash) {
      setCreativeLutError(null);
      return;
    }
    if (query.data && query.data.hash === hash) {
      setCreativeLut(query.data);
      setCreativeLutError(null);
    } else if (query.error) {
      setCreativeLut(null);
      setCreativeLutError({ hash, message: query.error.message });
    }
  }, [hash, loadedHash, query.data, query.error, setCreativeLut, setCreativeLutError]);
}
