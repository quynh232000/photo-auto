/**
 * @module modules/develop/components/filmstrip-thumb
 * Một ô của dải ảnh: số thứ tự, cờ, sao, nhãn màu, và ảnh theo đúng chỉnh sửa của nó ({@link EditedPhoto}). Ảnh đang mở
 * và các ảnh chỉnh cùng nó đổi màu ngay khi kéo thanh trượt, chưa cần lưu.
 */
import { type MouseEvent, memo } from "react";
import { EditedPhoto, type LiveRecipes } from "@/modules/edited-photo";
import type { PickMode } from "../hooks/use-photo-group";
import { companionNow } from "../lib/live-edit";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";

/** Thuộc tính của {@link FilmstripThumb}. */
export interface FilmstripThumbProps {
  /** Ảnh của ô. */
  photo: DevelopPhoto;
  /** Tên file. */
  name: string;
  /** Số thứ tự trong dải, từ 1. */
  number: number;
  /** Mép trái của ô trong dải (px). */
  left: number;
  /** Bề rộng ô (px). */
  width: number;
  /** Là ảnh đang mở. */
  current: boolean;
  /** Nằm trong nhóm đang chọn. */
  grouped: boolean;
  /** Bấm vào ô. */
  onPick: (id: number, mode: PickMode) => void;
}

const LABEL_COLORS: Record<string, string> = {
  red: "bg-red-500",
  yellow: "bg-yellow-400",
  green: "bg-emerald-500",
  blue: "bg-blue-500",
  purple: "bg-purple-500",
};

/** Số thứ tự, cờ và sao nằm đè lên góc ô, để ảnh được hết chỗ. */
const BADGE = "absolute bg-black/60 px-1 text-[11px] leading-[14px]";

/** Recipe mà store đang giữ: của ảnh đang mở và các ảnh đi cùng nó. */
const HELD: LiveRecipes = {
  now: (id) => {
    const { photoId, recipe, companions } = useDevelopStore.getState();
    return photoId === id ? recipe : companionNow(companions, id);
  },
  subscribe: (onChange) =>
    useDevelopStore.subscribe((now, before) => {
      if (now.recipe !== before.recipe || now.companions !== before.companions) onChange();
    }),
};

const modeOf = (e: MouseEvent): PickMode =>
  e.shiftKey ? "range" : e.ctrlKey || e.metaKey ? "toggle" : "open";

/** Viền và nền của ô. */
function frameOf(current: boolean, grouped: boolean): string {
  if (grouped) {
    const color = current ? "border-lamp-400 ring-lamp-400" : "border-lamp-600 ring-lamp-600";
    return `bg-neutral-700 ring-1 ${color}`;
  }
  return current
    ? "border-neutral-300 bg-neutral-700"
    : "bg-raised border-transparent hover:bg-neutral-700";
}

/** Một ô (memo để không vẽ lại cả dải khi đổi ảnh). */
export const FilmstripThumb = memo(function FilmstripThumb({
  photo,
  name,
  number,
  left,
  width,
  current,
  grouped,
  onPick,
}: FilmstripThumbProps) {
  const labelClass = LABEL_COLORS[photo.colorLabel];
  const lit = current || grouped;

  return (
    <button
      type="button"
      onClick={(e) => onPick(photo.id, modeOf(e))}
      title={name}
      aria-current={current}
      aria-pressed={grouped}
      style={{ left, width }}
      className={`group absolute inset-y-1.5 overflow-hidden rounded-sm border p-0.5 transition-colors ${frameOf(
        current,
        grouped,
      )} ${photo.flag === "reject" ? "opacity-40" : ""}`}
    >
      <EditedPhoto
        photo={photo}
        live={HELD}
        className={`transition-[filter] ${lit ? "" : "brightness-[.8] group-hover:brightness-100"}`}
      />
      <span className={`${BADGE} top-0 left-0 rounded-br-sm text-neutral-300 tabular-nums`}>
        {number}
      </span>
      {photo.flag === "pick" && (
        <span className={`${BADGE} top-0 right-0 rounded-bl-sm text-emerald-400`}>⚑</span>
      )}
      {photo.flag === "reject" && (
        <span className={`${BADGE} top-0 right-0 rounded-bl-sm text-red-400`}>✕</span>
      )}
      {photo.rating > 0 && (
        <span
          className={`${BADGE} bottom-0 left-0 rounded-tr-sm tracking-tighter text-neutral-200`}
        >
          {"★".repeat(photo.rating)}
        </span>
      )}
      {labelClass && <span className={`absolute right-0 bottom-0 left-0 h-[2px] ${labelClass}`} />}
    </button>
  );
});
