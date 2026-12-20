/**
 * @module modules/library/components/photo-marks
 * Cụm nút gắn cờ, sao và nhãn màu cho một hoặc nhiều ảnh. Dùng ở thanh thao tác nổi của lưới và
 * ở chế độ xem lớn.
 */
import { Icon } from "@/core/ui";
import { useSetColorLabel, useSetFlag, useSetRating } from "../hooks/use-library";
import { COLOR_LABELS } from "../lib/format";
import type { Flag, Photo } from "../types";

/** Thuộc tính của {@link PhotoMarks}. */
export interface PhotoMarksProps {
  /**
   * Các ảnh sẽ được gắn. Nút chỉ sáng khi **mọi** ảnh cùng giá trị đó; cờ mới là gợi ý của AI thì
   * chỉ có viền, bấm vào là xác nhận thành lựa chọn của người dùng.
   */
  photos: ReadonlyArray<Photo>;
}

const FLAGS: ReadonlyArray<{ value: Flag; label: string; key: string; on: string; hint: string }> =
  [
    {
      value: "pick",
      label: "Giữ",
      key: "P",
      on: "bg-emerald-600 text-white",
      hint: "ring-1 ring-emerald-400/60 ring-inset",
    },
    {
      value: "reject",
      label: "Loại",
      key: "X",
      on: "bg-red-600 text-white",
      hint: "ring-1 ring-red-400/60 ring-inset",
    },
  ];

/** Nút Giữ/Loại, 5 sao và các nhãn màu. Bấm lại giá trị đang có thì gỡ ra. */
export function PhotoMarks({ photos }: PhotoMarksProps) {
  const setFlag = useSetFlag();
  const setRating = useSetRating();
  const setLabel = useSetColorLabel();
  const ids = photos.map((p) => p.id);
  const first = photos[0];
  if (!first) return null;
  const allSame = (key: "flag" | "rating" | "colorLabel") =>
    photos.every((p) => p[key] === first[key]);
  const commonFlag = allSame("flag") ? first.flag : null;
  const byUser = photos.every((p) => p.flagSource !== "ai");
  /** Cờ người dùng đã chốt cho mọi ảnh; gợi ý của AI không tính. */
  const flag = byUser ? commonFlag : null;
  const rating = allSame("rating") ? first.rating : 0;
  const label = allSame("colorLabel") ? first.colorLabel : null;

  return (
    <div className="flex items-center gap-4">
      <div className="flex items-center gap-1">
        {FLAGS.map((f) => (
          <button
            key={f.value}
            type="button"
            aria-pressed={flag === f.value}
            title={
              flag !== f.value && commonFlag === f.value
                ? `AI gợi ý ${f.label.toLowerCase()}, bấm để xác nhận (${f.key})`
                : `${f.label} (${f.key})`
            }
            onClick={() => setFlag.mutate({ ids, flag: flag === f.value ? "none" : f.value })}
            className={`flex h-8 items-center gap-1.5 rounded-md px-2.5 text-[13px] font-medium transition-colors ${
              flag === f.value
                ? f.on
                : `text-neutral-200 hover:bg-neutral-700 ${commonFlag === f.value ? f.hint : ""}`
            }`}
          >
            <Icon
              name={f.value === "pick" ? "check" : "close"}
              className={`h-4 w-4 ${flag === f.value ? "" : f.value === "pick" ? "text-emerald-400" : "text-red-400"}`}
            />
            {f.label}
          </button>
        ))}
      </div>

      <div className="flex items-center">
        {[1, 2, 3, 4, 5].map((star) => (
          <button
            key={star}
            type="button"
            title={`${star} sao (${star})`}
            aria-label={`${star} sao`}
            onClick={() => setRating.mutate({ ids, rating: rating === star ? 0 : star })}
            className={`px-0.5 text-lg leading-none transition-colors ${
              rating >= star ? "text-lamp-400" : "hover:text-lamp-300 text-neutral-600"
            }`}
          >
            ★
          </button>
        ))}
      </div>

      <div className="flex items-center gap-1">
        {COLOR_LABELS.map((c) => (
          <button
            key={c.value}
            type="button"
            title={`Nhãn ${c.label.toLowerCase()}${c.shortcut ? ` (${c.shortcut})` : ""}`}
            aria-label={`Nhãn ${c.label.toLowerCase()}`}
            aria-pressed={label === c.value}
            onClick={() => setLabel.mutate({ ids, label: label === c.value ? "none" : c.value })}
            className="group/dot flex h-6 w-5 items-center justify-center"
          >
            <span
              className={`h-3.5 w-3.5 rounded-full ${c.dotClass} ${
                label === c.value
                  ? "ring-offset-raised ring-2 ring-white ring-offset-2"
                  : "opacity-60 group-hover/dot:opacity-100"
              }`}
            />
          </button>
        ))}
      </div>
    </div>
  );
}
