/**
 * @module modules/normalize/hooks/use-balance
 * Luồng của nút "Cân": đo các ảnh còn thiếu rồi cân. Đo chạy nền trong hàng đợi, nên người dùng rời
 * màn hình rồi quay lại, hay tắt app rồi mở lại, vẫn được cân tiếp khi đo xong.
 */
import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";
import { cancelMeasure, getMeasureProgress, startMeasure } from "../api/normalize.api";
import { normalizeKeys } from "../api/normalize.keys";
import { useNormalizeStore } from "../store/normalize.store";
import { useMeasureProgress } from "./use-normalize";

/**
 * Trạng thái và lệnh của luồng cân.
 * @param root thư mục dự án đang mở; việc đã hẹn cho dự án khác bị bỏ qua
 * @param run chạy bước cân khi số đo đã đủ
 */
export function useBalance(root: string, run: () => void) {
  const qc = useQueryClient();
  const progress = useMeasureProgress().data ?? null;
  const plan = useNormalizeStore((s) => (s.measurePlan?.root === root ? s.measurePlan : null));
  const setPlan = useNormalizeStore((s) => s.setMeasurePlan);
  const [starting, setStarting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const start = useCallback(async () => {
    setStarting(true);
    setError(null);
    try {
      const { queued } = await startMeasure();
      // Đọc tiến độ mới trước khi bắt đầu chờ: bản đang có còn ghi "không có ảnh nào đang đo".
      await qc.fetchQuery({ queryKey: normalizeKeys.progress(), queryFn: getMeasureProgress });
      if (queued === 0) run();
      else setPlan({ root, thenBalance: true });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setStarting(false);
    }
  }, [qc, root, run, setPlan]);

  const stop = useCallback(async () => {
    setPlan({ root, thenBalance: false });
    try {
      await cancelMeasure();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
    await qc.invalidateQueries({ queryKey: normalizeKeys.progress() });
  }, [qc, root, setPlan]);

  const measuring = (progress?.pending ?? 0) > 0;
  // Chỉ nút "Cân" mới xếp hàng đo. Vì vậy lượt đo còn dở từ lần mở app trước, đo xong cũng cân luôn.
  const resumed = plan === null && measuring;
  useEffect(() => {
    if (resumed) setPlan({ root, thenBalance: true });
  }, [resumed, root, setPlan]);

  const measured = plan?.thenBalance === true && progress?.pending === 0;
  useEffect(() => {
    if (!measured) return;
    setPlan({ root, thenBalance: false });
    run();
  }, [measured, root, run, setPlan]);

  return {
    /** Tiến độ đo; `null` khi chưa đọc xong. */
    progress,
    /** Còn ảnh đang đo. */
    measuring,
    /** Đang xếp hàng đo. */
    starting,
    /** Lỗi khi bắt đầu hoặc dừng đo. */
    error,
    /** Đo phần còn thiếu rồi cân. */
    start,
    /** Dừng đo và không cân nữa. */
    stop,
  };
}

/** Kiểu trả về của {@link useBalance}. */
export type Balance = ReturnType<typeof useBalance>;
