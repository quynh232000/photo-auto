/**
 * @module modules/normalize/hooks/use-normalize
 * Hook React Query của module Cân theo cảnh: đọc kết quả, tiến độ đo, và mọi thao tác làm kết quả
 * thay đổi.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { developKeys } from "@/modules/develop";
import { recipeKeys } from "@/modules/edited-photo";
import { engineKeys } from "@/modules/engine";
import {
  clearNormalize,
  clearReference,
  getMeasureProgress,
  getOpenProject,
  getOverview,
  getScenePhotos,
  regroupPhotos,
  runNormalize,
  setReference,
  setSettings,
  updateScene,
} from "../api/normalize.api";
import { normalizeKeys } from "../api/normalize.keys";
import { useNormalizeStore } from "../store/normalize.store";
import type { NormalizeSettings, NormalizeSummary, ReferenceSummary, ScenePatch } from "../types";

/** Chu kỳ đọc tiến độ khi đang đo (ms). */
const PROGRESS_POLL_MS = 1000;

/** Dự án đang mở (`null` nếu chưa mở). */
export function useOpenProject() {
  return useQuery({ queryKey: normalizeKeys.project(), queryFn: getOpenProject });
}

/** Danh sách cảnh và thiết lập cân. */
export function useOverview() {
  return useQuery({ queryKey: normalizeKeys.overview(), queryFn: getOverview });
}

/**
 * Ảnh của một cảnh.
 * @param sceneId id cảnh; `null` thì không đọc gì
 */
export function useScenePhotos(sceneId: number | null) {
  return useQuery({
    queryKey: normalizeKeys.scene(sceneId ?? 0),
    queryFn: () => getScenePhotos(sceneId ?? 0),
    enabled: sceneId !== null,
  });
}

/** Tiến độ đo ảnh; chỉ đọc lặp lại khi còn ảnh chờ. */
export function useMeasureProgress() {
  return useQuery({
    queryKey: normalizeKeys.progress(),
    queryFn: getMeasureProgress,
    refetchInterval: (q) => ((q.state.data?.pending ?? 0) > 0 ? PROGRESS_POLL_MS : false),
  });
}

/**
 * Mutation cho một lệnh làm đổi kết quả cân. Chỉ xong khi kết quả mới đã được đọc lại, để giao diện
 * không nhảy về giá trị cũ giữa chừng.
 */
function useResultMutation<TArgs, TResult>(mutationFn: (args: TArgs) => Promise<TResult>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn,
    onSettled: () => {
      // Recipe của nhiều ảnh vừa đổi: màn Chỉnh màu phải đọc lại chứ không dùng bản cũ.
      qc.removeQueries({ queryKey: recipeKeys.all() });
      qc.removeQueries({ queryKey: developKeys.histories() });
      // Cân lại đưa các cảnh chưa khoá sang nền màu mới.
      void qc.invalidateQueries({ queryKey: engineKeys.all });
      return qc.invalidateQueries({ queryKey: normalizeKeys.results() });
    },
  });
}

/** Ảnh cần gom thành một cảnh. */
interface RegroupRequest {
  /** Các ảnh. */
  photoIds: number[];
  /** Gom thêm mọi ảnh của cảnh này. */
  joinScene?: number;
}

/** Bỏ qua lỗi đã được `useMutation` ghi lại để hiện lên giao diện. */
const reported = () => undefined;

/** Mọi thao tác trên kết quả cân, dùng chung một chỗ báo lỗi (`error`); không thao tác nào ném lỗi. */
export function useSceneActions() {
  const openScene = useNormalizeStore((s) => s.openScene);
  const clearSelection = useNormalizeStore((s) => s.clearSelection);
  const run = useResultMutation<void, NormalizeSummary>(runNormalize);
  const settings = useResultMutation<NormalizeSettings, void>(setSettings);
  const update = useResultMutation<{ id: number; patch: ScenePatch }, void>(({ id, patch }) =>
    updateScene(id, patch),
  );
  const regroup = useResultMutation<RegroupRequest, number>(async ({ photoIds, joinScene }) => {
    const joined = joinScene === undefined ? [] : (await getScenePhotos(joinScene)).photos;
    const sceneId = await regroupPhotos([...photoIds, ...joined.map((v) => v.photo.id)]);
    // Mở trước khi danh sách được đọc lại, để màn hình không nhảy qua cảnh khác giữa chừng.
    clearSelection();
    openScene(sceneId);
    return sceneId;
  });
  const clear = useResultMutation<void, void>(clearNormalize);

  const reference = useResultMutation<number, ReferenceSummary>(setReference);
  const unreference = useResultMutation<void, void>(clearReference);

  const all = [run, settings, update, regroup, clear, reference, unreference];
  const latest = all.reduce((a, b) => (b.submittedAt > a.submittedAt ? b : a));
  return {
    /** Cân cả dự án từ số đo đã có. */
    run: run.mutate,
    /** Đổi mục tiêu và độ mạnh của dự án; promise xong khi giao diện đã có kết quả mới. */
    saveSettings: (next: NormalizeSettings) => settings.mutateAsync(next).catch(reported),
    /** Chỉnh, khoá hoặc mở khoá một cảnh; promise xong khi giao diện đã có kết quả mới. */
    updateScene: (id: number, patch: ScenePatch) =>
      update.mutateAsync({ id, patch }).catch(reported),
    /** Gom các ảnh (và mọi ảnh của cảnh `joinScene`, nếu có) thành một cảnh riêng rồi mở cảnh đó. */
    regroup: (photoIds: number[], joinScene?: number) => regroup.mutate({ photoIds, joinScene }),
    /** Bỏ toàn bộ kết quả cân. */
    clear: () => clear.mutate(),
    /** Lấy một ảnh làm màu da chuẩn cho cả dự án. */
    setReference: (photoId: number) => reference.mutate(photoId),
    /** Bỏ ảnh màu da chuẩn. */
    clearReference: () => unreference.mutate(),
    /** Kết quả chọn ảnh chuẩn, chỉ khi đó là thao tác gần nhất. */
    referenceSummary: latest === reference ? (reference.data ?? null) : null,
    /** Kết quả cân, chỉ khi đó là thao tác gần nhất. */
    summary: latest === run ? (run.data ?? null) : null,
    /** Đang cân. */
    running: run.isPending,
    /** Đang cân, chia lại, bỏ cân hoặc đổi ảnh chuẩn: khoá các nút đổi cảnh. */
    busy: [run, regroup, clear, reference, unreference].some((m) => m.isPending),
    /** Lỗi của thao tác gần nhất. */
    error: latest.error?.message ?? null,
  };
}

/** Kiểu trả về của {@link useSceneActions}, để truyền xuống các component con. */
export type SceneActions = ReturnType<typeof useSceneActions>;
