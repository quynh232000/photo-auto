/**
 * @module modules/library/components/analysis-control
 * Bước "Phân tích AI" trên đầu trang Thư viện: bắt đầu/dừng phân tích ảnh còn thiếu (mặt,
 * embedding, độ nét), hiện tiến độ và lỗi.
 */
import { Button, Icon } from "@/core/ui";
import { useAnalysisProgress, useCancelAnalysis, useStartAnalysis } from "../hooks/use-analysis";

/** Bước phân tích AI kèm tiến độ; ẩn khi dự án chưa có ảnh. */
export function AnalysisControl() {
  const { data } = useAnalysisProgress();
  const start = useStartAnalysis();
  const cancel = useCancelAnalysis();
  if (!data || data.total === 0) return null;

  const total = data.total.toLocaleString("vi-VN");
  const count = `${data.analyzed.toLocaleString("vi-VN")}/${total}`;
  const error = start.error?.message ?? cancel.error?.message ?? null;

  if (data.pending > 0) {
    const percent = Math.round((data.analyzed / data.total) * 100);
    return (
      <span className="text-lamp-300 flex items-center gap-2.5" role="status">
        <span className="tabular-nums">Đang phân tích {count}</span>
        <span className="h-1 w-32 overflow-hidden rounded-full bg-neutral-700">
          <span
            className="bg-lamp-400 block h-full transition-all"
            style={{ width: `${percent}%` }}
          />
        </span>
        <Button variant="ghost" disabled={cancel.isPending} onClick={() => cancel.mutate()}>
          Dừng
        </Button>
      </span>
    );
  }

  if (data.analyzed >= data.total) {
    return (
      <span className="flex items-center gap-1.5 text-neutral-300">
        <Icon name="check" className="h-4 w-4 text-emerald-400" />
        Đã phân tích {total} ảnh
      </span>
    );
  }

  return (
    <span className="flex items-center gap-2">
      <Button
        variant="primary"
        icon="sparkle"
        disabled={start.isPending}
        onClick={() => start.mutate()}
        title="Tìm khuôn mặt, đo độ nét và đặc trưng ảnh để chuẩn bị lọc ảnh tự động"
      >
        {data.analyzed > 0 || data.failed > 0 ? `Phân tích tiếp (${count})` : "Phân tích AI"}
      </Button>
      {error || data.failed > 0 ? (
        <span title={error ?? data.error ?? undefined} className="max-w-72 truncate text-red-300">
          {error ?? `${data.failed} ảnh lỗi: ${data.error ?? "không rõ"}`}
        </span>
      ) : data.analyzed === 0 ? (
        <span className="text-neutral-400">
          Bước đầu tiên: tìm khuôn mặt và đo độ nét, chạy ngay trên máy bạn.
        </span>
      ) : null}
    </span>
  );
}
