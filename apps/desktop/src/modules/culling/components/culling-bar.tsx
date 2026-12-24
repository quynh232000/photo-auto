/**
 * @module modules/culling/components/culling-bar
 * Bước lọc tự động và duyệt nhóm: nút lọc, thanh "độ nghiêm", tóm tắt gợi ý, nút gỡ gợi ý và nút
 * mở màn duyệt nhóm chụp liên tiếp.
 */
import { useState } from "react";
import { Button, Icon } from "@/core/ui";
import { useClearCulling, useCullingOverview, useRunCulling } from "../hooks/use-culling";

/** Thuộc tính của {@link CullingBar}. */
export interface CullingBarProps {
  /** Số ảnh đã phân tích AI (ảnh chưa phân tích không chấm được). */
  analyzed: number;
  /**
   * Số ảnh phân tích bằng bản AI cũ. Còn ảnh như vậy thì khoá lọc lại: lọc lúc này sẽ bỏ sót chúng
   * và xoá mất nhóm, điểm đang có.
   */
  outdated: number;
  /** Đang phân tích dở: tạm khoá nút lọc. */
  analyzing: boolean;
  /** Gọi khi cờ ảnh đã đổi, để làm mới lưới. */
  onApplied: () => void;
  /** Lọc là việc nên làm tiếp theo (đã phân tích đủ): nút lọc mang màu nhấn nếu còn ảnh chưa lọc. */
  isNext: boolean;
  /** Mở màn duyệt ở một nhóm. */
  onReview: (burstId: number) => void;
}

/** Thanh điều khiển lọc tự động; ẩn khi chưa có ảnh nào được phân tích. */
export function CullingBar({
  analyzed,
  outdated,
  analyzing,
  isNext,
  onApplied,
  onReview,
}: CullingBarProps) {
  const { data } = useCullingOverview();
  const run = useRunCulling(onApplied);
  const clear = useClearCulling(onApplied);
  /** Vị trí thanh khi đang kéo; `null` = theo giá trị đã lưu của dự án. */
  const [draft, setDraft] = useState<number | null>(null);
  if (analyzed + outdated === 0 || !data) return null;

  const strictness = draft ?? data.strictness;
  const scores = data.scores;
  const count = (s: "pick" | "reject") => scores.filter((x) => x.suggestion === s).length;
  const bursts = new Set(scores.map((s) => s.burstId).filter((b) => b !== null));
  const firstBurst = bursts.size > 0 ? Math.min(...bursts) : null;
  const unscored = analyzed - scores.length;
  const busy = run.isPending || clear.isPending;
  const locked = analyzing || outdated > 0;
  const error = run.error ?? clear.error;

  const apply = (value: number) => run.mutate(value, { onSettled: () => setDraft(null) });
  /** Thả thanh trượt: đã lọc rồi thì lọc lại ngay, chưa lọc thì chờ bấm nút. */
  const commit = () => {
    if (draft !== null && draft !== data.strictness && scores.length > 0 && !locked) {
      apply(draft);
    }
  };

  return (
    <div className="contents text-neutral-400">
      <Button
        variant={isNext && unscored > 0 ? "primary" : "secondary"}
        icon="sparkle"
        disabled={busy || locked}
        onClick={() => apply(strictness)}
        title={
          analyzing
            ? "Chờ phân tích AI xong"
            : outdated > 0
              ? "Cập nhật phân tích trước khi lọc lại"
              : "Gom ảnh chụp liên tiếp, chấm điểm và gợi ý giữ/loại. Ảnh bạn đã tự chọn được giữ nguyên."
        }
      >
        {run.isPending ? "Đang lọc…" : scores.length > 0 ? "Lọc lại" : "Lọc tự động"}
      </Button>
      <label
        className="flex items-center gap-2"
        title="Kéo sang phải: giữ ít ảnh hơn, loại mạnh tay hơn"
      >
        <span>Độ nghiêm</span>
        <input
          type="range"
          min={0}
          max={100}
          step={5}
          disabled={busy || locked}
          value={Math.round(strictness * 100)}
          onChange={(e) => setDraft(Number(e.target.value) / 100)}
          onPointerUp={(e) => {
            commit();
            e.currentTarget.blur();
          }}
          onKeyUp={commit}
          className="w-28"
        />
        <span className="w-7 text-neutral-200 tabular-nums">{Math.round(strictness * 100)}</span>
      </label>
      {scores.length > 0 ? (
        <>
          <span className="tabular-nums">
            Gợi ý giữ{" "}
            <span className="font-medium text-emerald-400">
              {count("pick").toLocaleString("vi-VN")}
            </span>
            , loại{" "}
            <span className="font-medium text-red-400">
              {count("reject").toLocaleString("vi-VN")}
            </span>
          </span>
          {unscored > 0 ? <span className="text-lamp-300">{unscored} ảnh mới chưa lọc</span> : null}
          <Button
            variant="ghost"
            icon="undo"
            disabled={busy}
            onClick={() => clear.mutate()}
            title="Gỡ mọi gợi ý do AI đặt, giữ lại ảnh bạn tự chọn"
          >
            Gỡ gợi ý
          </Button>
          {firstBurst !== null ? (
            <span className="flex items-center gap-3">
              <Icon name="right" className="h-3 w-3 text-neutral-600" />
              <Button icon="stack" onClick={() => onReview(firstBurst)}>
                Duyệt {bursts.size.toLocaleString("vi-VN")} nhóm
              </Button>
            </span>
          ) : null}
        </>
      ) : null}
      {error ? <span className="text-red-300">{error.message}</span> : null}
    </div>
  );
}
