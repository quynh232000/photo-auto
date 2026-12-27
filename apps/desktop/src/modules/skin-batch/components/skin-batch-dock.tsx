/**
 * @module modules/skin-batch/components/skin-batch-dock
 * Thẻ báo kết quả áp mức da, nằm trong cột thẻ nổi ở góc dưới phải của mọi màn. Mức da đã có hiệu lực ngay khi thẻ
 * hiện ra; thanh tiến độ là phần chuẩn bị vùng da ở nền. Hoàn tác được từ thẻ, kể cả khi đang chạy.
 *
 * Hiện lượt mới nhất của phiên và mọi lượt chưa xong. Lượt xong mà không có gì cần xem thì tự ẩn.
 */
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { Button, IconButton, ProgressBar } from "@/core/ui";
import { retrySkinBatch, stopSkinBatch } from "../api/skin-batch.api";
import { skinBatchKeys } from "../api/skin-batch.keys";
import { useSkinBatches, useUndoSkin } from "../hooks/use-skin-batch";
import { isOn } from "../lib/plan";
import type { SkinBatchReport } from "../types";

/** Lượt xong êm đẹp thì thẻ ở lại chừng này rồi tự ẩn (ms). */
const LINGER_MS = 10_000;
/** Báo "đã hoàn tác" ở lại chừng này (ms). */
const UNDONE_MS = 4_000;

/** Id lượt đánh số lại ở mỗi dự án, nên kèm thời điểm tạo. */
const keyOf = (b: SkinBatchReport) => `${b.batchId}:${b.createdAt}`;

const count = (n: number) => n.toLocaleString("vi-VN");

/** Bỏ thư mục khỏi thông báo lỗi dạng `<đường dẫn ảnh>: <lý do>`, chỉ giữ tên file cho dễ đọc. */
function shortError(message: string): string {
  const end = message.indexOf(": ");
  const path = message.slice(0, Math.max(0, end));
  return (
    path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1) +
    message.slice(path.length)
  );
}

/** Các thẻ báo kết quả áp mức da. */
export function SkinBatchDock() {
  const batches = useSkinBatches();
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(() => new Set());
  const mountedAt = useRef(Date.now());

  const visible = batches.filter(
    (b, i) =>
      !dismissed.has(keyOf(b)) && (!b.finished || (i === 0 && b.createdAt >= mountedAt.current)),
  );
  return visible.map((b) => (
    <BatchCard
      key={keyOf(b)}
      batch={b}
      onDismiss={() => setDismissed((prev) => new Set(prev).add(keyOf(b)))}
    />
  ));
}

/** Một thẻ. */
function BatchCard({ batch: b, onDismiss }: { batch: SkinBatchReport; onDismiss: () => void }) {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: skinBatchKeys.reports() });
  const undo = useUndoSkin();
  const stop = useMutation({ mutationFn: () => stopSkinBatch(b.batchId), onSettled: refresh });
  const retry = useMutation({ mutationFn: () => retrySkinBatch(b.batchId), onSettled: refresh });
  const [hovered, setHovered] = useState(false);

  const busy = undo.isPending || stop.isPending || retry.isPending;
  const error = undo.error ?? stop.error ?? retry.error;
  const quiet = b.finished && b.failed === 0 && b.cancelled === 0 && !error && !busy;
  const linger = undo.isSuccess ? UNDONE_MS : quiet ? LINGER_MS : null;
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;
  useEffect(() => {
    if (linger === null || hovered) return;
    const timer = window.setTimeout(() => dismiss.current(), linger);
    return () => window.clearTimeout(timer);
  }, [linger, hovered]);

  if (undo.isSuccess) {
    return (
      <Card>
        <p role="status" className="text-neutral-100">
          Đã trả {count(undo.data)} ảnh về mức da cũ
        </p>
      </Card>
    );
  }

  const where = b.person ? `một người ở ${count(b.changed)} ảnh` : `${count(b.changed)} ảnh`;
  const title = isOn(b.skin) ? `Đã áp mức da cho ${where}` : `Đã tắt chỉnh da ${where}`;
  const status = !b.finished
    ? `Đang chuẩn bị vùng da ${count(b.completed)}/${count(b.total)}`
    : b.failed > 0
      ? `${count(b.failed)} ảnh không chuẩn bị được. ${shortError(b.error ?? "Không rõ lý do")}`
      : b.cancelled > 0
        ? "Đã dừng chuẩn bị. Mức da vẫn giữ; ảnh còn lại được chuẩn bị khi mở hoặc khi xuất."
        : b.noFace > 0
          ? `${count(b.noFace)} ảnh không có khuôn mặt đủ rõ nên không đổi.`
          : null;

  return (
    <Card onHover={setHovered}>
      <div className="flex items-start gap-2">
        <p role="status" className="flex-1 font-medium text-neutral-100">
          {title}
        </p>
        <IconButton
          icon="close"
          label={b.finished ? "Đóng" : "Ẩn thẻ, vẫn chuẩn bị tiếp"}
          className="-mt-1.5 -mr-2"
          onClick={onDismiss}
        />
      </div>
      {status ? (
        <p
          className={`mt-0.5 line-clamp-4 text-[12.5px] leading-5 [overflow-wrap:anywhere] tabular-nums ${
            b.finished && b.failed > 0 ? "text-red-300" : "text-neutral-400"
          }`}
        >
          {status}
        </p>
      ) : null}
      {b.finished ? null : <ProgressBar value={b.completed / b.total} className="mt-2 w-full" />}
      {error ? (
        <p role="alert" className="mt-1 text-[12.5px] [overflow-wrap:anywhere] text-red-300">
          {error.message}
        </p>
      ) : null}
      <div className="mt-2 -mr-1.5 flex justify-end gap-1">
        {b.finished ? null : (
          <Button
            variant="ghost"
            disabled={busy}
            title="Ngừng chuẩn bị ở nền. Mức da đã áp vẫn giữ."
            onClick={() => stop.mutate()}
          >
            Dừng chuẩn bị
          </Button>
        )}
        {b.finished && b.failed > 0 ? (
          <Button variant="ghost" disabled={busy} onClick={() => retry.mutate()}>
            Thử lại
          </Button>
        ) : null}
        <Button
          icon="undo"
          disabled={busy}
          title="Trả các ảnh này về mức da trước khi áp"
          onClick={() => undo.mutate(b.batchId)}
        >
          Hoàn tác
        </Button>
      </div>
    </Card>
  );
}

/** Khung thẻ nổi. */
function Card({
  onHover,
  children,
}: {
  onHover?: (hovered: boolean) => void;
  children: React.ReactNode;
}) {
  return (
    <div
      onPointerEnter={() => onHover?.(true)}
      onPointerLeave={() => onHover?.(false)}
      className="bg-bar pointer-events-auto w-[320px] shrink-0 rounded-lg border border-neutral-700/70 px-3.5 py-3 shadow-[0_12px_32px_rgba(0,0,0,0.5)] transition-opacity duration-200 starting:opacity-0"
    >
      {children}
    </div>
  );
}
