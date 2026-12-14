/**
 * @module modules/export/components/export-progress-dock
 * Khung tiến độ xuất nổi ở góc dưới phải, hiện trên mọi màn hình khi đang có lượt xuất
 * (gắn một lần ở layout gốc). Có tạm dừng/tiếp tục, huỷ, thời gian còn lại ước tính,
 * thu nhỏ thành viên thuốc. Khi xong: số thành công/bỏ qua/lỗi, xem lỗi, mở thư mục, đóng.
 */
import { useEffect, useRef, useState } from "react";
import { cancelExport, pauseExport, resumeExport, revealFolder } from "../api/export.api";
import { useExportReport } from "../api/use-export-report";

/** Định dạng số giây thành "1 phút 05 giây" / "42 giây". */
function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s} giây`;
  const m = Math.floor(s / 60);
  return `${m} phút ${String(s % 60).padStart(2, "0")} giây`;
}

/** Khung tiến độ xuất nổi. */
export function ExportProgressDock() {
  const { report, running, paused } = useExportReport();
  const [dismissedJob, setDismissedJob] = useState<number | null>(null);
  const [collapsed, setCollapsed] = useState(false);
  const [showErrors, setShowErrors] = useState(false);
  const startRef = useRef<{ jobId: number; at: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());

  // Ghi mốc bắt đầu của job để ước tính thời gian còn lại; mở lại khung khi có job mới.
  useEffect(() => {
    if (!report) return;
    if (startRef.current?.jobId !== report.jobId) {
      startRef.current = { jobId: report.jobId, at: Date.now() };
      setCollapsed(false);
      setShowErrors(false);
    }
  }, [report]);

  // Cập nhật đồng hồ mỗi giây khi đang chạy.
  useEffect(() => {
    if (!running) return;
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, [running]);

  if (!report || dismissedJob === report.jobId) return null;

  const pct = report.total > 0 ? Math.round((report.completed / report.total) * 100) : 0;
  const elapsed = startRef.current ? (now - startRef.current.at) / 1000 : 0;
  const eta =
    report.completed > 0 && running && !paused
      ? (elapsed / report.completed) * (report.total - report.completed)
      : null;

  if (collapsed) {
    return (
      <button
        type="button"
        onClick={() => setCollapsed(false)}
        className="fixed right-4 bottom-4 z-40 flex items-center gap-2 rounded-full border border-neutral-700/70 bg-[#202024] px-3 py-1.5 text-[11px] text-neutral-200 shadow-lg hover:bg-[#2a2a2f]"
      >
        <span
          className={`h-2 w-2 rounded-full ${
            report.finished
              ? report.failed > 0
                ? "bg-amber-400"
                : "bg-emerald-500"
              : paused
                ? "bg-amber-400"
                : "animate-pulse bg-sky-400"
          }`}
        />
        {report.finished ? "Xuất xong" : `Đang xuất ${pct}%`}
      </button>
    );
  }

  return (
    <div className="fixed right-4 bottom-4 z-40 w-[320px] overflow-hidden rounded-lg border border-neutral-700/70 bg-[#202024] text-[11px] text-neutral-300 shadow-[0_12px_32px_rgba(0,0,0,0.5)]">
      <div className="flex items-center gap-2 px-3 pt-2.5">
        <span className="flex-1 font-medium text-neutral-100">
          {report.finished
            ? report.failed > 0
              ? "Xuất xong, có lỗi"
              : "Đã xuất xong"
            : paused
              ? "Đã tạm dừng"
              : "Đang xuất ảnh…"}
        </span>
        <span className="font-mono text-neutral-400">
          {report.completed}/{report.total}
        </span>
        <button
          type="button"
          title="Thu nhỏ"
          onClick={() => setCollapsed(true)}
          className="flex h-5 w-5 items-center justify-center rounded text-neutral-500 hover:bg-neutral-700/60 hover:text-neutral-200"
        >
          –
        </button>
        {report.finished && (
          <button
            type="button"
            title="Đóng"
            onClick={() => setDismissedJob(report.jobId)}
            className="flex h-5 w-5 items-center justify-center rounded text-neutral-500 hover:bg-neutral-700/60 hover:text-neutral-200"
          >
            ✕
          </button>
        )}
      </div>

      <div className="px-3 pt-2">
        <div className="h-1.5 w-full overflow-hidden rounded-full bg-neutral-800">
          <div
            className={`h-full transition-[width] duration-300 ${
              report.finished
                ? report.failed > 0
                  ? "bg-amber-400"
                  : "bg-emerald-500"
                : paused
                  ? "bg-amber-400"
                  : "bg-sky-500"
            }`}
            style={{ width: `${pct}%` }}
          />
        </div>
        <div className="mt-1.5 flex justify-between text-[10.5px] text-neutral-500">
          <span>
            {report.succeeded} xong
            {report.skipped > 0 && ` · ${report.skipped} bỏ qua`}
            {report.failed > 0 && <span className="text-red-400"> · {report.failed} lỗi</span>}
          </span>
          <span>
            {report.finished
              ? formatDuration(elapsed)
              : eta !== null
                ? `còn khoảng ${formatDuration(eta)}`
                : `${pct}%`}
          </span>
        </div>
      </div>

      {showErrors && report.errors.length > 0 && (
        <div className="mx-3 mt-2 max-h-28 scrollbar-thin overflow-y-auto rounded border border-red-900/50 bg-red-950/30 p-2 text-[10.5px] text-red-300">
          {report.errors.map((msg) => (
            <div key={msg} className="break-all">
              {msg}
            </div>
          ))}
        </div>
      )}

      <div className="mt-2.5 flex items-center gap-1.5 border-t border-neutral-800/80 px-2 py-1.5">
        <span
          className="min-w-0 flex-1 truncate px-1 text-[10.5px] text-neutral-500"
          title={report.destDir}
        >
          {report.destDir}
        </span>
        {report.errors.length > 0 && (
          <DockBtn onClick={() => setShowErrors((v) => !v)}>
            {showErrors ? "Ẩn lỗi" : "Xem lỗi"}
          </DockBtn>
        )}
        {running ? (
          <>
            <DockBtn onClick={() => void (paused ? resumeExport() : pauseExport())}>
              {paused ? "Tiếp tục" : "Tạm dừng"}
            </DockBtn>
            <DockBtn danger onClick={() => void cancelExport(report.jobId)}>
              Huỷ
            </DockBtn>
          </>
        ) : (
          <DockBtn onClick={() => void revealFolder(report.destDir)}>Mở thư mục</DockBtn>
        )}
      </div>
    </div>
  );
}

/** Nút nhỏ ở chân khung tiến độ. */
function DockBtn({
  children,
  onClick,
  danger,
}: {
  children: React.ReactNode;
  onClick: () => void;
  danger?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`shrink-0 rounded px-2 py-1 text-[10.5px] transition-colors ${
        danger
          ? "text-red-300 hover:bg-red-950/50"
          : "text-neutral-300 hover:bg-neutral-700/60 hover:text-neutral-100"
      }`}
    >
      {children}
    </button>
  );
}
