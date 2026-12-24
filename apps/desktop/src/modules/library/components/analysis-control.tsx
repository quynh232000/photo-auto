/**
 * @module modules/library/components/analysis-control
 * Bước "Phân tích AI" trên đầu trang Thư viện: bắt đầu/dừng phân tích ảnh còn thiếu (mặt,
 * embedding, độ nét), hiện tiến độ và lỗi. Dự án phân tích bằng bản AI cũ thì mời cập nhật.
 */
import { Button, Icon, ProgressBar } from "@/core/ui";
import { useAnalysisProgress, useCancelAnalysis, useStartAnalysis } from "../hooks/use-analysis";

/** Bước phân tích AI kèm tiến độ; ẩn khi dự án chưa có ảnh. */
export function AnalysisControl() {
  const { data } = useAnalysisProgress();
  const start = useStartAnalysis();
  const cancel = useCancelAnalysis();
  if (!data || data.total === 0) return null;

  const total = data.total.toLocaleString("vi-VN");
  const count = `${data.analyzed.toLocaleString("vi-VN")}/${total}`;
  /** Mọi ảnh còn thiếu đều đã phân tích bằng bản cũ: chỉ cần cập nhật nhanh. */
  const updateOnly = data.outdated > 0 && data.analyzed + data.outdated >= data.total;
  const error = start.error?.message ?? cancel.error?.message ?? null;

  if (data.pending > 0) {
    return (
      <span className="text-lamp-300 flex items-center gap-2.5" role="status">
        <span className="tabular-nums">
          {updateOnly ? "Đang cập nhật" : "Đang phân tích"} {count}
        </span>
        <ProgressBar value={data.analyzed / data.total} className="w-32" />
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
        title={
          updateOnly
            ? "Bản AI mới gom ảnh giống nhau chính xác hơn. Ảnh bạn đã chọn được giữ nguyên."
            : "Tìm khuôn mặt, đo độ nét và đặc trưng ảnh để chuẩn bị lọc ảnh tự động"
        }
      >
        {updateOnly
          ? `Cập nhật phân tích (${data.outdated.toLocaleString("vi-VN")} ảnh)`
          : data.analyzed > 0 || data.outdated > 0 || data.failed > 0
            ? `Phân tích tiếp (${count})`
            : "Phân tích AI"}
      </Button>
      {error || data.failed > 0 ? (
        <span title={error ?? data.error ?? undefined} className="max-w-72 truncate text-red-300">
          {error ?? `${data.failed} ảnh lỗi: ${data.error ?? "không rõ"}`}
        </span>
      ) : updateOnly ? (
        <span className="text-neutral-400">
          Có bản AI mới. Cập nhật nhanh, giữ nguyên lựa chọn.
        </span>
      ) : data.analyzed === 0 && data.outdated === 0 ? (
        <span className="text-neutral-400">
          Bước đầu tiên: tìm khuôn mặt và đo độ nét, chạy ngay trên máy bạn.
        </span>
      ) : null}
    </span>
  );
}
