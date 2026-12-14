/**
 * @module modules/export/api/use-export-report
 * Hook theo dõi lượt xuất gần nhất: đọc `export_report` và làm mới khi `pa-jobs` phát sự kiện
 * (`jobs:event`: started / progress / ended / queuePaused). Dùng chung cho hộp thoại, khung tiến
 * độ nổi và trang `/export`.
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { subscribe } from "@/core/ipc";
import type { ExportBatchReport } from "../types";
import { getExportReport } from "./export.api";
import { exportKeys } from "./export.keys";

/** Kết quả của {@link useExportReport}. */
export interface ExportReportState {
  /** Báo cáo lượt xuất gần nhất (`null` nếu chưa xuất lần nào trong phiên). */
  report: ExportBatchReport | null;
  /** `true` khi đang có lượt xuất chưa xong. */
  running: boolean;
  /** `true` khi hàng đợi đang tạm dừng. */
  paused: boolean;
}

/**
 * Theo dõi báo cáo xuất theo sự kiện thời gian thực.
 * @param enabled tắt khi chưa mở dự án
 */
export function useExportReport(enabled = true): ExportReportState {
  const qc = useQueryClient();
  const [paused, setPaused] = useState(false);

  const query = useQuery({
    queryKey: exportKeys.report(),
    queryFn: getExportReport,
    enabled,
  });

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void subscribe<{ type: string; paused?: boolean }>("jobs:event", (ev) => {
      if (!active) return;
      if (ev.type === "queuePaused" && typeof ev.paused === "boolean") setPaused(ev.paused);
      if (ev.type === "started" || ev.type === "progress" || ev.type === "ended") {
        void qc.invalidateQueries({ queryKey: exportKeys.report() });
      }
    }).then((fn) => {
      if (!active) fn();
      else unlisten = fn;
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [enabled, qc]);

  const report = query.data ?? null;
  return { report, running: report !== null && !report.finished, paused };
}
