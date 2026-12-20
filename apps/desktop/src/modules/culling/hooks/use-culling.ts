/**
 * @module modules/culling/hooks/use-culling
 * Hook React Query của Culling: điểm theo ảnh, lọc tự động, gỡ gợi ý, ảnh của một nhóm.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";
import { clearCulling, getBurst, getCullingOverview, runCulling } from "../api/culling.api";
import { cullingKeys } from "../api/culling.keys";

/**
 * Điểm, đề xuất và nhóm của cả dự án.
 * @param enabled chỉ đọc khi đã mở dự án
 */
export function useCullingOverview(enabled = true) {
  return useQuery({ queryKey: cullingKeys.overview(), queryFn: getCullingOverview, enabled });
}

/**
 * Bảng tra điểm theo id ảnh (rỗng khi chưa lọc lần nào).
 * @param enabled chỉ đọc khi đã mở dự án
 */
export function useScoreMap(enabled = true) {
  const { data } = useCullingOverview(enabled);
  return useMemo(() => new Map(data?.scores.map((s) => [s.photoId, s])), [data]);
}

/**
 * Lọc tự động với độ nghiêm cho trước.
 * @param onApplied gọi khi cờ ảnh đã đổi, để màn hình chứa làm mới danh sách ảnh
 */
export function useRunCulling(onApplied: () => void) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: runCulling,
    onSuccess: () => {
      onApplied();
      return qc.invalidateQueries({ queryKey: cullingKeys.all });
    },
  });
}

/**
 * Gỡ mọi cờ do AI đặt.
 * @param onApplied như {@link useRunCulling}
 */
export function useClearCulling(onApplied: () => void) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: clearCulling,
    onSuccess: () => {
      onApplied();
      return qc.invalidateQueries({ queryKey: cullingKeys.burstsRoot() });
    },
  });
}

/**
 * Ảnh của một nhóm theo thứ tự chụp.
 * @param burstId id nhóm
 */
export function useBurst(burstId: number) {
  return useQuery({ queryKey: cullingKeys.burst(burstId), queryFn: () => getBurst(burstId) });
}
