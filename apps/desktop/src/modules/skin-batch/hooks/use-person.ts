/**
 * @module modules/skin-batch/hooks/use-person
 * Hook React Query cho hộp thoại "Áp cho một người": nhận diện khuôn mặt, tìm người, áp và xoá dữ liệu khuôn mặt.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { savePendingEdits } from "@/core/lib/recipe-sync";
import {
  applyToPerson,
  findPerson,
  forgetPeople,
  getPeopleStatus,
  identifyPeople,
  stopIdentifying,
} from "../api/people.api";
import { skinBatchKeys } from "../api/skin-batch.keys";
import type { FaceAt } from "../types";
import { skinChanged } from "./use-skin-batch";

/** Nhịp đọc tiến độ khi đang nhận diện (ms). */
const POLL_MS = 400;

/** Tiến độ nhận diện, tự đọc lại trong lúc đang chạy. */
export function usePeopleStatus(photoId: number) {
  return useQuery({
    queryKey: skinBatchKeys.people(),
    queryFn: () => getPeopleStatus(photoId),
    gcTime: 0,
    refetchInterval: ({ state }) => ((state.data?.pending ?? 0) > 0 ? POLL_MS : false),
  });
}

/** Bắt đầu, dừng nhận diện, và xoá dữ liệu khuôn mặt. Xong mỗi việc thì tiến độ được đọc lại. */
export function useIdentify(photoId: number) {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: skinBatchKeys.people() });
  return {
    start: useMutation({ mutationFn: () => identifyPeople(photoId), onSettled: refresh }),
    stop: useMutation({ mutationFn: stopIdentifying, onSettled: refresh }),
    forget: useMutation({ mutationFn: forgetPeople, onSettled: refresh }),
  };
}

/**
 * Các khuôn mặt của một người. Luôn tìm mới khi mở hộp thoại; trong lúc hộp thoại mở thì giữ nguyên, để lựa chọn của
 * người dùng không bị xáo.
 * @param enabled đã nhận diện xong
 */
export function usePerson(of: FaceAt, enabled: boolean) {
  return useQuery({
    queryKey: skinBatchKeys.person(of),
    queryFn: () => findPerson(of),
    enabled,
    gcTime: 0,
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  });
}

/** Áp mức da cho một người ở các khuôn mặt đã chọn. */
export function useApplyPerson(of: FaceAt, skin: SkinLevel) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ faces, not }: { faces: FaceAt[]; not: FaceAt[] }) => {
      await savePendingEdits();
      return applyToPerson(of, faces, not, skin);
    },
    onSuccess: () => skinChanged(qc),
  });
}
