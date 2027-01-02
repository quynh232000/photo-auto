/**
 * @module modules/skin-batch/hooks/use-skin-batch
 * Hook React Query: đọc các ảnh có thể áp, áp, hoàn tác, và theo dõi các lượt áp theo sự kiện `jobs:event`.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";
import { type QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { subscribe } from "@/core/ipc";
import { recipesChanged, savePendingEdits } from "@/core/lib/recipe-sync";
import { applySkin, getSkinTargets, listSkinBatches, undoSkinBatch } from "../api/skin-batch.api";
import { skinBatchKeys } from "../api/skin-batch.keys";
import type { SkinBatchReport } from "../types";

/** Khoảng gộp sự kiện trước khi đọc lại báo cáo (ms). */
const REFRESH_THROTTLE_MS = 250;
/** Loại sự kiện `jobs:event` làm thay đổi báo cáo. */
const REFRESH_EVENTS = new Set(["started", "ended", "groupChanged"]);
/** Loại job của module này (khớp `JOB_SKIN_MAP`). */
const JOB_KIND = "skin_map";

/** Mức da của nhiều ảnh vừa đổi: mọi màn đọc lại. */
export function skinChanged(qc: QueryClient) {
  recipesChanged(qc);
  void qc.invalidateQueries({ queryKey: skinBatchKeys.all });
}

/**
 * Những ảnh có thể áp và mức hiện có. Luôn đọc mới khi mở hộp thoại, vì ảnh vừa được chỉnh ở nơi khác.
 * @param photoId ảnh đang mở; `null` khi áp cho vùng chọn
 */
export function useSkinTargets(photoId: number | null) {
  return useQuery({
    queryKey: skinBatchKeys.targets(photoId),
    queryFn: () => getSkinTargets(photoId),
    gcTime: 0,
  });
}

/** Áp mức da cho nhiều ảnh. */
export function useApplySkin() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async ({ photoIds, skin }: { photoIds: number[]; skin: SkinLevel }) => {
      await savePendingEdits();
      return applySkin(photoIds, skin);
    },
    onSuccess: () => skinChanged(qc),
  });
}

/** Hoàn tác một lượt áp. */
export function useUndoSkin() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (batchId: number) => {
      await savePendingEdits();
      return undoSkinBatch(batchId);
    },
    onSuccess: () => skinChanged(qc),
  });
}

/** Các lượt áp gần nhất, tự làm mới khi có ảnh chuẩn bị xong. Chưa mở dự án thì là danh sách rỗng. */
export function useSkinBatches(): SkinBatchReport[] {
  const qc = useQueryClient();
  const { data } = useQuery({ queryKey: skinBatchKeys.reports(), queryFn: listSkinBatches });

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    let timer: number | undefined;
    void subscribe<{ type: string; kind?: string }>("jobs:event", (ev) => {
      if (!active || timer !== undefined || !REFRESH_EVENTS.has(ev.type)) return;
      if (ev.kind !== undefined && ev.kind !== JOB_KIND) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        void qc.invalidateQueries({ queryKey: skinBatchKeys.reports() });
      }, REFRESH_THROTTLE_MS);
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    });
    return () => {
      active = false;
      unlisten?.();
      window.clearTimeout(timer);
    };
  }, [qc]);

  return data ?? [];
}
