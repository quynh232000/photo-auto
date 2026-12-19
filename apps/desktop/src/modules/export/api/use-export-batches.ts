/**
 * @module modules/export/api/use-export-batches
 * Hook theo dõi các lô xuất: đọc `export_batches` (từ `catalog.db`) và làm mới khi `pa-jobs` phát
 * sự kiện (`jobs:event`: `started` / `ended` / `groupChanged`). Sự kiện tới dồn dập khi nhiều ảnh
 * xuất song song, nên gộp lại tối đa một lần làm mới mỗi 250 ms.
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { subscribe } from "@/core/ipc";
import type { ExportBatchReport } from "../types";
import { listExportBatches } from "./export.api";
import { exportKeys } from "./export.keys";

/** Khoảng gộp sự kiện trước khi đọc lại báo cáo (ms). */
const REFRESH_THROTTLE_MS = 250;

/** Loại sự kiện `jobs:event` làm thay đổi báo cáo lô xuất. */
const REFRESH_EVENTS = new Set(["started", "ended", "groupChanged"]);

/** Kết quả của {@link useExportBatches}. */
export interface ExportBatchesState {
  /** Các lô gần nhất, mới nhất trước. */
  batches: ExportBatchReport[];
  /** Các lô chưa kết thúc (đang chạy, đang chờ hoặc tạm dừng). */
  active: ExportBatchReport[];
}

/**
 * Theo dõi báo cáo các lô xuất theo sự kiện thời gian thực.
 * @param enabled tắt khi chưa mở dự án
 */
export function useExportBatches(enabled = true): ExportBatchesState {
  const qc = useQueryClient();

  const query = useQuery({
    queryKey: exportKeys.batches(),
    queryFn: listExportBatches,
    enabled,
  });

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    let timer: number | undefined;
    const refresh = () => {
      if (timer !== undefined) return;
      timer = window.setTimeout(() => {
        timer = undefined;
        void qc.invalidateQueries({ queryKey: exportKeys.batches() });
      }, REFRESH_THROTTLE_MS);
    };
    void subscribe<{ type: string }>("jobs:event", (ev) => {
      if (active && REFRESH_EVENTS.has(ev.type)) refresh();
    }).then((fn) => {
      if (!active) fn();
      else unlisten = fn;
    });
    return () => {
      active = false;
      unlisten?.();
      if (timer !== undefined) window.clearTimeout(timer);
    };
  }, [enabled, qc]);

  const batches = query.data ?? [];
  return { batches, active: batches.filter((b) => !b.finished) };
}
