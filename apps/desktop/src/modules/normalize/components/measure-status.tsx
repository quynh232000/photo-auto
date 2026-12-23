/**
 * @module modules/normalize/components/measure-status
 * Tiến độ đo ảnh kèm nút dừng, dùng ở đầu trang và ở màn cân lần đầu.
 */
import { Button, ProgressBar } from "@/core/ui";
import type { Balance } from "../hooks/use-balance";
import { count } from "../lib/labels";

/** Dòng "Đang đo ảnh x/y"; ẩn khi không có ảnh nào đang đo. */
export function MeasureStatus({ balance }: { balance: Balance }) {
  const { progress, measuring, stop } = balance;
  if (!progress || !measuring) return null;
  const { measured, total } = progress;
  return (
    <span className="text-lamp-300 flex items-center gap-2.5 text-[13px]" role="status">
      <span className="tabular-nums">
        Đang đo ảnh {count(measured)}/{count(total)}
      </span>
      <ProgressBar value={total > 0 ? measured / total : 0} />
      <Button variant="ghost" onClick={() => void stop()}>
        Dừng
      </Button>
    </span>
  );
}
