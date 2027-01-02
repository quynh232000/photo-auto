/**
 * @module modules/develop/components/filmstrip-thumb
 * Một ô của dải ảnh: số thứ tự, cờ, sao, nhãn màu, và ảnh theo đúng chỉnh sửa của nó. Ảnh chưa chỉnh thì hiện thẳng JPEG
 * của máy; ảnh đã chỉnh, kể cả đang đổi theo ảnh đang mở, thì vẽ lại theo recipe trên {@link TileRenderer} chung của dải.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { useQuery } from "@tanstack/react-query";
import { type MouseEvent, memo, useEffect, useRef, useState } from "react";
import type { Tile, TileRenderer } from "@/core/gl";
import { paAssetUrl } from "@/core/ipc";
import { getRecipe } from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import type { PickMode } from "../hooks/use-photo-group";
import { companionNow } from "../lib/live-edit";
import { drawsFromJpeg } from "../lib/photo-source";
import { thumbRecipe } from "../lib/strip-thumb";
import { type DevelopState, useDevelopStore } from "../store/develop.store";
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
  /** Bộ vẽ chung của dải. */
  renderer: TileRenderer;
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

/** Đang kéo thanh trượt thì mỗi ô vẽ lại nhiều nhất một lần trong khoảng này (ms), để nhường GPU cho ảnh lớn. */
const REDRAW_MS = 80;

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
  renderer,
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
      <span
        className={`relative flex h-full w-full items-center justify-center transition-[filter] ${
          lit ? "" : "brightness-[.8] group-hover:brightness-100"
        }`}
      >
        <EditedImage photo={photo} renderer={renderer} />
      </span>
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

/** Recipe mà store đang giữ của một ảnh; `undefined` khi ảnh không mở và không đi cùng ảnh đang mở. */
const heldRecipe = ({ photoId, recipe, companions }: DevelopState, id: number) =>
  photoId === id ? recipe : companionNow(companions, id);

/** Ảnh của ô, căn giữa trong khung chứa. */
function EditedImage({ photo, renderer }: Pick<FilmstripThumbProps, "photo" | "renderer">) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  /** Canvas đang có hình đúng với recipe. */
  const [drawn, setDrawn] = useState(false);
  const jpegUrl = paAssetUrl("thumbs", photo.fileHash);
  const stored = useQuery({
    queryKey: developKeys.recipe(photo.id),
    queryFn: () => getRecipe(photo.id),
  }).data?.recipe;

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let tile: Tile | null = null;
    let last: EditRecipe | undefined;
    let shown: EditRecipe | null = null;
    let timer = 0;
    const draw = () => {
      timer = 0;
      const recipe = heldRecipe(useDevelopStore.getState(), photo.id) ?? stored;
      if (recipe === last) return;
      last = recipe;
      shown = recipe && drawsFromJpeg(photo, recipe) ? thumbRecipe(recipe) : null;
      if (!shown) {
        setDrawn(false);
        return;
      }
      // Lượt vẽ hẹn từ trước có thể xong sau khi ảnh đã trở về như gốc.
      const onPaint = () => setDrawn(shown !== null);
      tile ??= renderer.attach(canvas, { jpegUrl }, () => {}, onPaint);
      const ratio = window.devicePixelRatio;
      const { clientWidth, clientHeight } = canvas;
      tile.draw(shown, Math.round(clientWidth * ratio), Math.round(clientHeight * ratio));
    };
    draw();
    const unsubscribe = useDevelopStore.subscribe((now, before) => {
      if (now.recipe === before.recipe && now.companions === before.companions) return;
      timer ||= window.setTimeout(draw, REDRAW_MS);
    });
    return () => {
      unsubscribe();
      window.clearTimeout(timer);
      tile?.detach();
    };
  }, [photo, stored, renderer, jpegUrl]);

  return (
    <>
      <img
        src={jpegUrl}
        alt=""
        decoding="async"
        draggable={false}
        className={`max-h-full max-w-full object-contain ${drawn ? "invisible" : ""}`}
      />
      <canvas
        ref={canvasRef}
        className={`absolute inset-0 h-full w-full ${drawn ? "" : "invisible"}`}
      />
    </>
  );
}
