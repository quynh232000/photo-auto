/**
 * @module modules/engine/hooks/use-engine
 * Hook React Query của module Nền màu.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getEngineStatus, upgradeEngine } from "../api/engine.api";
import { engineKeys } from "../api/engine.keys";

/** Dự án đang mở còn bao nhiêu ảnh dùng nền màu cũ. */
export function useEngineStatus() {
  return useQuery({ queryKey: engineKeys.status(), queryFn: getEngineStatus });
}

/**
 * Chuyển cả dự án sang nền màu mới. Recipe, lịch sử, cảnh và ảnh đo của mọi ảnh đều có thể đổi, nên xong thì mọi
 * màn đọc lại từ đầu.
 * @param before việc phải xong trước khi chuyển, vd. lưu chỉnh sửa đang chờ
 */
export function useEngineUpgrade(before?: () => Promise<void>) {
  const qc = useQueryClient();
  return useMutation({
    // `photos` không gửi đi: là số ảnh hiện trên giao diện trong lúc chờ.
    mutationFn: async (_shown: { photos: number }) => {
      await before?.();
      return upgradeEngine();
    },
    onSettled: () => {
      qc.removeQueries({ type: "inactive" });
      return qc.invalidateQueries();
    },
  });
}
