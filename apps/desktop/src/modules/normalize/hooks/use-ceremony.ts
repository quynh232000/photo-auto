/**
 * @module modules/normalize/hooks/use-ceremony
 * Hook React Query cho phần lễ: danh sách phần kèm số ảnh, phần của từng cảnh, đặt tên cảnh và sửa danh sách.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { assignCeremony, getCeremonies, saveCeremonies } from "../api/normalize.api";
import { normalizeKeys } from "../api/normalize.keys";
import type { Ceremony } from "../types";

/** Danh sách phần lễ và phần của từng cảnh; tự đọc lại khi cảnh đổi vì khoá nằm dưới `results()`. */
export function useCeremonies() {
  return useQuery({ queryKey: normalizeKeys.ceremonies(), queryFn: getCeremonies });
}

/** Đặt (hoặc bỏ, với `ceremonyId = null`) phần lễ cho cả một cảnh. */
export function useAssignCeremony() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { sceneId: number; ceremonyId: string | null }) =>
      assignCeremony(v.sceneId, v.ceremonyId),
    onSettled: () => qc.invalidateQueries({ queryKey: normalizeKeys.ceremonies() }),
  });
}

/** Thay danh sách phần lễ của dự án. */
export function useSaveCeremonies() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (items: Ceremony[]) => saveCeremonies(items),
    onSuccess: () => qc.invalidateQueries({ queryKey: normalizeKeys.ceremonies() }),
  });
}
