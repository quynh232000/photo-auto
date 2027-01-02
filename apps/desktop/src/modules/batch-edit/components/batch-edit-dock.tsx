/**
 * @module modules/batch-edit/components/batch-edit-dock
 * Thẻ báo một lượt áp chỉnh sửa vừa xong, nằm trong cột thẻ nổi ở góc dưới phải của mọi màn: đã làm gì, cho bao nhiêu
 * ảnh, và nút hoàn tác cả lượt. Chỉ hiện lượt mới nhất của phiên, rồi tự ẩn.
 */
import { useRef, useState } from "react";
import { Button, FloatingCard, IconButton } from "@/core/ui";
import { useBatchEdits, useUndoBatchEdit } from "../hooks/use-batch-edit";
import { keptCropText, undoneText } from "../lib/messages";
import { partNames } from "../lib/parts";
import type { BatchEditReport } from "../types";

/** Thẻ ở lại chừng này (ms). */
const LINGER_MS = 12_000;
/** Báo "đã hoàn tác" ở lại chừng này (ms). */
const UNDONE_MS = 5_000;

const count = (n: number) => n.toLocaleString("vi-VN");

/** Id lượt đánh số lại ở mỗi dự án, nên kèm thời điểm tạo. */
const keyOf = (r: BatchEditReport) => `${r.batchId}:${r.createdAt}`;

/** Thẻ của lượt áp mới nhất. */
export function BatchEditDock() {
  const latest = useBatchEdits()[0];
  const [dismissed, setDismissed] = useState<string | null>(null);
  const mountedAt = useRef(Date.now());
  if (!latest || latest.createdAt < mountedAt.current || keyOf(latest) === dismissed) return null;
  return (
    <ReportCard key={keyOf(latest)} report={latest} onClose={() => setDismissed(keyOf(latest))} />
  );
}

/** Một thẻ. */
function ReportCard({ report, onClose }: { report: BatchEditReport; onClose: () => void }) {
  const undo = useUndoBatchEdit();
  if (undo.isSuccess) {
    return (
      <FloatingCard lingerMs={UNDONE_MS} onExpire={onClose}>
        <p role="status" className="leading-5 text-neutral-100">
          {undoneText(undo.data)}
        </p>
      </FloatingCard>
    );
  }

  const { label, changed, parts } = report;
  return (
    <FloatingCard lingerMs={undo.isIdle ? LINGER_MS : null} onExpire={onClose}>
      <div className="flex items-start gap-2">
        <p
          role="status"
          className="min-w-0 flex-1 leading-5 font-medium [overflow-wrap:anywhere] text-neutral-100"
        >
          Đã {label.charAt(0).toLowerCase() + label.slice(1)} cho {count(changed)} ảnh
        </p>
        <IconButton icon="close" label="Đóng" className="-mt-1.5 -mr-2" onClick={onClose} />
      </div>
      <p className="mt-0.5 text-[12.5px] leading-5 text-neutral-400">
        {partNames(parts)}. {keptCropText(report)}
      </p>
      {undo.error ? (
        <p role="alert" className="mt-1 text-[12.5px] [overflow-wrap:anywhere] text-red-300">
          Chưa hoàn tác được: {undo.error.message}
        </p>
      ) : null}
      <div className="mt-2 -mr-1.5 flex justify-end">
        <Button
          icon="undo"
          disabled={undo.isPending}
          title="Trả các ảnh này về như trước lượt áp"
          onClick={() => undo.mutate(report.batchId)}
        >
          Hoàn tác {count(changed)} ảnh
        </Button>
      </div>
    </FloatingCard>
  );
}
