/**
 * @module modules/library/hooks/use-analysis
 * Hook React Query cho phân tích AI: tiến độ dự án, bắt đầu/dừng, kết quả một ảnh.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  cancelAnalysis,
  getAnalysisProgress,
  getPhotoAnalysis,
  startAnalysis,
} from "../api/analysis.api";
import { libraryKeys } from "../api/library.keys";

/** Chu kỳ đọc tiến độ khi đang phân tích (ms). */
const PROGRESS_POLL_MS = 1000;

/**
 * Tiến độ phân tích của dự án đang mở. Chỉ đọc lặp lại khi còn ảnh chờ; khi đứng yên thì làm mới
 * theo `useJobEvents` (nhập xong ảnh mới) hoặc sau khi bấm bắt đầu/dừng.
 */
export function useAnalysisProgress() {
  return useQuery({
    queryKey: libraryKeys.analysisProgress(),
    queryFn: getAnalysisProgress,
    refetchInterval: (q) => ((q.state.data?.pending ?? 0) > 0 ? PROGRESS_POLL_MS : false),
  });
}

/** Bắt đầu phân tích các ảnh còn thiếu; xong lệnh thì đọc lại tiến độ. */
export function useStartAnalysis() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: startAnalysis,
    onSettled: () => qc.invalidateQueries({ queryKey: libraryKeys.analysisRoot() }),
  });
}

/** Dừng phân tích; xong lệnh thì đọc lại tiến độ. */
export function useCancelAnalysis() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: cancelAnalysis,
    onSettled: () => qc.invalidateQueries({ queryKey: libraryKeys.analysisRoot() }),
  });
}

/**
 * Kết quả phân tích của một ảnh. Chưa có kết quả thì không giữ cache, để mở lại ảnh sau khi phân
 * tích xong là thấy ngay.
 * @param photoId id ảnh đang xem
 */
export function usePhotoAnalysis(photoId: number) {
  return useQuery({
    queryKey: libraryKeys.photoAnalysis(photoId),
    queryFn: () => getPhotoAnalysis(photoId),
    staleTime: (q) => (q.state.data?.faces ? 60_000 : 0),
  });
}
