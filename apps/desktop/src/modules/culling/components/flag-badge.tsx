/**
 * @module modules/culling/components/flag-badge
 * Huy hiệu cờ trên ảnh: nền đặc khi người dùng đã chọn, viền rỗng khi mới là gợi ý của AI.
 */
import { Icon } from "@/core/ui";
import type { CullingFlag } from "../types";

/** Thuộc tính của {@link FlagBadge}. */
export interface FlagBadgeProps {
  /** Cờ của ảnh; `none` thì không hiện gì. */
  flag: CullingFlag;
  /** Cờ do AI gợi ý, người dùng chưa quyết định. */
  byAi: boolean;
}

/** Huy hiệu Giữ/Loại. */
export function FlagBadge({ flag, byAi }: FlagBadgeProps) {
  if (flag === "none") return null;
  const keep = flag === "pick";
  const word = keep ? "giữ" : "loại";
  const tone = byAi
    ? keep
      ? "bg-black/65 text-emerald-300 ring-1 ring-emerald-400/70 ring-inset"
      : "bg-black/65 text-red-300 ring-1 ring-red-400/70 ring-inset"
    : keep
      ? "bg-emerald-600 text-white"
      : "bg-red-600 text-white";
  const title = byAi ? `AI gợi ý ${word}` : `Bạn đã chọn ${word}`;
  return (
    <span
      title={title}
      role="img"
      aria-label={title}
      className={`flex h-5 w-5 items-center justify-center rounded-full ${tone}`}
    >
      <Icon name={keep ? "check" : "close"} className="h-3 w-3" />
    </span>
  );
}
