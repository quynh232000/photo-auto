/**
 * @module modules/library/components/analysis-control
 * Nút "Phân tích AI" trên thanh công cụ Thư viện: bắt đầu/dừng phân tích ảnh còn thiếu (mặt,
 * embedding, độ nét), hiện tiến độ và lỗi.
 */
import { useAnalysisProgress, useCancelAnalysis, useStartAnalysis } from "../hooks/use-analysis";

/** Nút phân tích AI kèm tiến độ; ẩn khi dự án chưa có ảnh. */
export function AnalysisControl() {
  const { data } = useAnalysisProgress();
  const start = useStartAnalysis();
  const cancel = useCancelAnalysis();
  if (!data || data.total === 0) return null;

  const count = `${data.analyzed.toLocaleString("vi-VN")}/${data.total.toLocaleString("vi-VN")}`;
  const error = start.error?.message ?? cancel.error?.message ?? null;

  if (data.pending > 0) {
    const percent = Math.round((data.analyzed / data.total) * 100);
    return (
      <span className="flex items-center gap-2 rounded border border-neutral-700 px-2.5 py-1.5 text-xs text-sky-300">
        <span>Đang phân tích {count}</span>
        <span className="h-1.5 w-20 overflow-hidden rounded-full bg-neutral-700">
          <span
            className="block h-full bg-sky-400 transition-all"
            style={{ width: `${percent}%` }}
          />
        </span>
        <button
          type="button"
          disabled={cancel.isPending}
          onClick={() => cancel.mutate()}
          className="text-neutral-400 underline hover:text-neutral-200 disabled:opacity-50"
        >
          Dừng
        </button>
      </span>
    );
  }

  if (data.analyzed >= data.total) {
    return <span className="text-xs text-neutral-500">Đã phân tích AI {count}</span>;
  }

  return (
    <span className="flex items-center gap-2">
      {error || data.failed > 0 ? (
        <span
          title={error ?? data.error ?? undefined}
          className="max-w-72 truncate text-xs text-red-400"
        >
          {error ?? `${data.failed} ảnh lỗi: ${data.error ?? "không rõ"}`}
        </span>
      ) : null}
      <button
        type="button"
        disabled={start.isPending}
        onClick={() => start.mutate()}
        title="Tìm khuôn mặt, đo độ nét và đặc trưng ảnh để chuẩn bị lọc ảnh tự động"
        className="rounded border border-neutral-700 px-2.5 py-1.5 text-xs text-neutral-200 hover:bg-neutral-800 disabled:opacity-50"
      >
        {data.analyzed > 0 || data.failed > 0 ? `Phân tích tiếp (${count})` : "Phân tích AI"}
      </button>
    </span>
  );
}
