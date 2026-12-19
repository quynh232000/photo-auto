/**
 * @module modules/export/components/export-progress-dock
 * Khung tiến độ xuất nổi ở góc dưới phải, hiện trên mọi màn hình (gắn một lần ở layout gốc).
 * Mỗi lô xuất là một thẻ: tạm dừng/tiếp tục, huỷ, thời gian còn lại ước tính. Khi xong: số thành
 * công/bỏ qua/lỗi, xem lỗi, thử lại ảnh lỗi, mở thư mục, đóng. Thu nhỏ được thành viên thuốc.
 *
 * Lô hiện ra khi: chưa kết thúc (kể cả lô tạm dừng từ lần mở app trước), hoặc được tạo / chạy
 * trong phiên này mà người dùng chưa đóng. Lô đã xong từ phiên trước không hiện lại.
 */
import { useEffect, useRef, useState } from "react";
import {
  cancelExport,
  pauseExport,
  resumeExport,
  retryFailedExport,
  revealFolder,
} from "../api/export.api";
import { useExportBatches } from "../api/use-export-batches";
import type { ExportBatchReport } from "../types";

/** Định dạng số giây thành "1 phút 05 giây" / "42 giây". */
function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s} giây`;
  const m = Math.floor(s / 60);
  return `${m} phút ${String(s % 60).padStart(2, "0")} giây`;
}

/** Mốc bắt đầu theo dõi một lô trong phiên, để ước tính thời gian còn lại. */
interface BatchClock {
  /** Thời điểm thấy lô lần đầu (ms). */
  at: number;
  /** Số ảnh đã kết thúc lúc đó (lô chạy tiếp từ phiên trước không tính phần đã xong). */
  completed: number;
}

/** Khung tiến độ xuất nổi. */
export function ExportProgressDock() {
  const { batches } = useExportBatches();
  const [dismissed, setDismissed] = useState<ReadonlySet<number>>(() => new Set());
  const [collapsed, setCollapsed] = useState(false);
  const seenActiveRef = useRef<Set<number>>(new Set());
  /** Lô tạo sau mốc này thuộc phiên hiện tại (kể cả lô nhỏ xong trước lần đọc đầu). */
  const mountedAtRef = useRef(Date.now());
  const clocksRef = useRef<Map<number, BatchClock>>(new Map());
  const [now, setNow] = useState(() => Date.now());

  // Ghi nhận lô đang chạy trong phiên; mở lại khung khi có lô mới.
  useEffect(() => {
    for (const b of batches) {
      if (seenActiveRef.current.has(b.batchId)) continue;
      if (b.finished && b.createdAt < mountedAtRef.current) continue;
      seenActiveRef.current.add(b.batchId);
      clocksRef.current.set(b.batchId, { at: Date.now(), completed: b.completed });
      setCollapsed(false);
    }
  }, [batches]);

  const visible = batches.filter(
    (b) => !b.finished || (seenActiveRef.current.has(b.batchId) && !dismissed.has(b.batchId)),
  );
  const anyRunning = visible.some((b) => !b.finished && !b.paused);

  // Cập nhật đồng hồ mỗi giây khi có lô đang chạy.
  useEffect(() => {
    if (!anyRunning) return;
    const t = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(t);
  }, [anyRunning]);

  if (visible.length === 0) return null;

  const dismiss = (id: number) => setDismissed((prev) => new Set(prev).add(id));

  if (collapsed) {
    const total = visible.reduce((n, b) => n + b.total, 0);
    const completed = visible.reduce((n, b) => n + b.completed, 0);
    const allDone = visible.every((b) => b.finished);
    const anyFailed = visible.some((b) => b.failed > 0);
    const pct = total > 0 ? Math.round((completed / total) * 100) : 0;
    return (
      <button
        type="button"
        onClick={() => setCollapsed(false)}
        className="fixed right-4 bottom-4 z-40 flex items-center gap-2 rounded-full border border-neutral-700/70 bg-[#202024] px-3 py-1.5 text-[11px] text-neutral-200 shadow-lg hover:bg-[#2a2a2f]"
      >
        <span
          className={`h-2 w-2 rounded-full ${
            allDone
              ? anyFailed
                ? "bg-amber-400"
                : "bg-emerald-500"
              : anyRunning
                ? "animate-pulse bg-sky-400"
                : "bg-amber-400"
          }`}
        />
        {allDone ? "Xuất xong" : `Đang xuất ${pct}%`}
        {visible.length > 1 && <span className="text-neutral-500">· {visible.length} lô</span>}
      </button>
    );
  }

  return (
    <div className="fixed right-4 bottom-4 z-40 flex max-h-[70vh] w-[320px] flex-col gap-2 overflow-y-auto">
      {visible.map((b) => (
        <BatchCard
          key={b.batchId}
          batch={b}
          clock={clocksRef.current.get(b.batchId)}
          now={now}
          onCollapse={() => setCollapsed(true)}
          onDismiss={() => dismiss(b.batchId)}
        />
      ))}
    </div>
  );
}

/** Thuộc tính của {@link BatchCard}. */
interface BatchCardProps {
  /** Báo cáo lô. */
  batch: ExportBatchReport;
  /** Mốc bắt đầu theo dõi trong phiên (để ước tính thời gian còn lại). */
  clock: BatchClock | undefined;
  /** Thời điểm hiện tại (ms), cập nhật mỗi giây khi đang chạy. */
  now: number;
  /** Thu nhỏ cả khung. */
  onCollapse: () => void;
  /** Đóng thẻ (chỉ khi lô đã kết thúc). */
  onDismiss: () => void;
}

/** Thẻ tiến độ của một lô xuất. */
function BatchCard({ batch: b, clock, now, onCollapse, onDismiss }: BatchCardProps) {
  const [showErrors, setShowErrors] = useState(false);
  const [busy, setBusy] = useState(false);

  /** Chạy một lệnh điều khiển lô, chặn bấm lặp khi lệnh chưa xong. */
  const act = (fn: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(true);
    void fn().finally(() => setBusy(false));
  };

  const pct = b.total > 0 ? Math.round((b.completed / b.total) * 100) : 0;
  const elapsed = clock ? (now - clock.at) / 1000 : 0;
  const doneInSession = clock ? b.completed - clock.completed : 0;
  const eta =
    !b.finished && !b.paused && doneInSession > 0
      ? (elapsed / doneInSession) * (b.total - b.completed)
      : null;
  const tone = b.finished
    ? b.failed > 0
      ? "bg-amber-400"
      : "bg-emerald-500"
    : b.paused
      ? "bg-amber-400"
      : "bg-sky-500";
  const title = b.finished
    ? b.cancelled > 0
      ? "Đã huỷ"
      : b.failed > 0
        ? "Xuất xong, có lỗi"
        : "Đã xuất xong"
    : b.paused
      ? "Đã tạm dừng"
      : b.running > 0
        ? `Đang xuất ${b.running} ảnh…`
        : "Đang chờ…";

  return (
    <div className="shrink-0 overflow-hidden rounded-lg border border-neutral-700/70 bg-[#202024] text-[11px] text-neutral-300 shadow-[0_12px_32px_rgba(0,0,0,0.5)]">
      <div className="flex items-center gap-2 px-3 pt-2.5">
        <span className="flex-1 font-medium text-neutral-100">{title}</span>
        <span className="font-mono text-neutral-400">
          {b.completed}/{b.total}
        </span>
        <button
          type="button"
          title="Thu nhỏ"
          onClick={onCollapse}
          className="flex h-5 w-5 items-center justify-center rounded text-neutral-500 hover:bg-neutral-700/60 hover:text-neutral-200"
        >
          –
        </button>
        {b.finished && (
          <button
            type="button"
            title="Đóng"
            onClick={onDismiss}
            className="flex h-5 w-5 items-center justify-center rounded text-neutral-500 hover:bg-neutral-700/60 hover:text-neutral-200"
          >
            ✕
          </button>
        )}
      </div>

      <div className="px-3 pt-2">
        <div className="h-1.5 w-full overflow-hidden rounded-full bg-neutral-800">
          <div
            className={`h-full transition-[width] duration-300 ${tone}`}
            style={{ width: `${pct}%` }}
          />
        </div>
        <div className="mt-1.5 flex justify-between text-[10.5px] text-neutral-500">
          <span>
            {b.succeeded} xong
            {b.skipped > 0 && ` · ${b.skipped} bỏ qua`}
            {b.failed > 0 && <span className="text-red-400"> · {b.failed} lỗi</span>}
            {b.cancelled > 0 && ` · ${b.cancelled} huỷ`}
          </span>
          <span>
            {b.finished
              ? clock && formatDuration(elapsed)
              : eta !== null
                ? `còn khoảng ${formatDuration(eta)}`
                : `${pct}%`}
          </span>
        </div>
      </div>

      {showErrors && b.errors.length > 0 && (
        <div className="mx-3 mt-2 max-h-28 scrollbar-thin overflow-y-auto rounded border border-red-900/50 bg-red-950/30 p-2 text-[10.5px] text-red-300">
          {b.errors.map((e) => (
            <div key={`${e.photoId ?? "x"}:${e.message}`} className="break-all">
              {e.message}
            </div>
          ))}
          {b.failed > b.errors.length && (
            <div className="text-red-400/70">… và {b.failed - b.errors.length} lỗi khác</div>
          )}
        </div>
      )}

      <div className="mt-2.5 flex items-center gap-1.5 border-t border-neutral-800/80 px-2 py-1.5">
        <span
          className="min-w-0 flex-1 truncate px-1 text-[10.5px] text-neutral-500"
          title={b.destDir}
        >
          {b.destDir}
        </span>
        {b.errors.length > 0 && (
          <DockBtn onClick={() => setShowErrors((v) => !v)}>
            {showErrors ? "Ẩn lỗi" : "Xem lỗi"}
          </DockBtn>
        )}
        {b.finished ? (
          <>
            {b.failed > 0 && (
              <DockBtn onClick={() => act(() => retryFailedExport(b.batchId))}>Thử lại lỗi</DockBtn>
            )}
            <DockBtn onClick={() => void revealFolder(b.destDir)}>Mở thư mục</DockBtn>
          </>
        ) : (
          <>
            <DockBtn
              onClick={() =>
                act(() => (b.paused ? resumeExport(b.batchId) : pauseExport(b.batchId)))
              }
            >
              {b.paused ? "Tiếp tục" : "Tạm dừng"}
            </DockBtn>
            <DockBtn danger onClick={() => act(() => cancelExport(b.batchId))}>
              Huỷ
            </DockBtn>
          </>
        )}
      </div>
    </div>
  );
}

/** Nút nhỏ ở chân thẻ tiến độ. */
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
