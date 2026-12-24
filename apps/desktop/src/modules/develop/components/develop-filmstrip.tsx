/**
 * @module modules/develop/components/develop-filmstrip
 * Filmstrip dưới cùng của Develop: nơi duy nhất để chuyển ảnh khi đang chỉnh.
 * Bên trái là nút ảnh trước/sau (phím ← →) và vị trí; giữa là dải thumbnail
 * (giữ tỉ lệ ảnh, có cờ, sao, nhãn màu); bên phải là bộ lọc nhanh Tất cả / Pick / Có sao.
 *
 * Dải ảnh chỉ dựng những ô đang nhìn thấy, luôn đưa ảnh đang chỉnh về giữa, và cuộn ngang được bằng con lăn chuột.
 */
import { memo, useLayoutEffect, useRef, useState, type WheelEvent } from "react";
import { paAssetUrl } from "@/core/ipc";
import { prefersReducedMotion } from "../lib/motion";
import type { DevelopPhoto } from "../types";

/** Bộ lọc nhanh của filmstrip. */
export type FilmstripFilter = "all" | "pick" | "rated";

/** Thuộc tính của {@link DevelopFilmstrip}. */
export interface DevelopFilmstripProps {
  /** ID ảnh đang chỉnh. */
  currentPhotoId: number;
  /** Ảnh hiển thị (đã lọc). */
  photos: readonly DevelopPhoto[];
  /** Tổng số ảnh trong dự án (chưa lọc). */
  totalCount: number;
  /** Bộ lọc đang chọn. */
  filter: FilmstripFilter;
  /** Đổi bộ lọc. */
  onFilterChange: (filter: FilmstripFilter) => void;
  /** Chọn ảnh khác. */
  onSelectPhoto: (id: number) => void;
  /** Sang ảnh trước (`-1`) hoặc ảnh sau (`1`). */
  onStep: (dir: -1 | 1) => void;
}

const FILTERS: ReadonlyArray<{ value: FilmstripFilter; label: string; title: string }> = [
  { value: "all", label: "Tất cả", title: "Mọi ảnh trong dự án" },
  { value: "pick", label: "Giữ", title: "Chỉ ảnh được giữ" },
  { value: "rated", label: "★", title: "Chỉ ảnh có từ 1 sao" },
];

const LABEL_COLORS: Record<string, string> = {
  red: "bg-red-500",
  yellow: "bg-yellow-400",
  green: "bg-emerald-500",
  blue: "bg-blue-500",
  purple: "bg-purple-500",
};

/** Trích tên file từ đường dẫn. */
function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}

/** Bề rộng một ô (px). */
const THUMB_WIDTH = 92;
/** Từ mép trái ô này tới mép trái ô kế tiếp (px). */
const PITCH = THUMB_WIDTH + 4;
/** Lề ở hai đầu dải (px). */
const EDGE = 8;
/** Số ô dựng thêm ở mỗi đầu, để cuộn nhanh không thấy chỗ trống. */
const OVERSCAN = 6;
/** Lăn chuột liên tiếp trong khoảng này thì cộng dồn vào đích đang cuộn tới (ms). */
const WHEEL_CHAIN_MS = 250;
/** Mức lăn nhỏ hơn thế này là bàn di chuột: đi theo ngón tay ngay, không thêm chuyển động (px). */
const WHEEL_NOTCH = 40;

/**
 * Cuộn ngang và chọn ô cần dựng cho dải ảnh.
 * @param count số ảnh trong dải
 * @param current thứ tự của ảnh đang chỉnh, `-1` khi nó không có trong dải
 */
function useStrip(count: number, current: number) {
  const ref = useRef<HTMLDivElement>(null);
  // Tính theo ô chứ không theo px: cuộn trong phạm vi một ô thì không phải dựng lại gì.
  const [first, setFirst] = useState(0);
  const [visible, setVisible] = useState(() => Math.ceil(window.innerWidth / PITCH));
  const placed = useRef(false);
  const wheel = useRef({ target: 0, at: Number.NEGATIVE_INFINITY });

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setVisible(Math.ceil(el.clientWidth / PITCH)));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  // Ảnh kế bên thì trượt tới; mở màn hình, đổi bộ lọc hoặc nhảy xa thì tới thẳng.
  // biome-ignore lint/correctness/useExhaustiveDependencies: đổi bộ lọc có thể chỉ đổi `count`
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || current < 0) return;
    const left = EDGE + current * PITCH + (THUMB_WIDTH - el.clientWidth) / 2;
    const near = Math.abs(left - el.scrollLeft) <= el.clientWidth;
    const smooth = placed.current && near && !prefersReducedMotion();
    placed.current = true;
    el.scrollTo({ left, behavior: smooth ? "smooth" : "instant" });
  }, [current, count]);

  const start = Math.max(0, first - OVERSCAN);
  const end = Math.min(count, first + visible + 1 + OVERSCAN);
  return {
    /** Gắn vào khung cuộn. */
    ref,
    /** Bề rộng cả dải (px). */
    width: count * PITCH + 2 * EDGE,
    /** Ô đầu tiên cần dựng. */
    start,
    /** Ô ngay sau ô cuối cần dựng. */
    end,
    onScroll: () => setFirst(Math.floor((ref.current?.scrollLeft ?? 0) / PITCH)),
    onWheel: (e: WheelEvent<HTMLDivElement>) => {
      if (e.ctrlKey || e.deltaX !== 0) return;
      const el = e.currentTarget;
      const chained = e.timeStamp - wheel.current.at < WHEEL_CHAIN_MS;
      const from = chained ? wheel.current.target : el.scrollLeft;
      const end = el.scrollWidth - el.clientWidth;
      const target = Math.min(end, Math.max(0, from + 2 * e.deltaY));
      wheel.current = { target, at: e.timeStamp };
      const smooth = Math.abs(e.deltaY) >= WHEEL_NOTCH && !prefersReducedMotion();
      el.scrollTo({ left: target, behavior: smooth ? "smooth" : "instant" });
    },
  };
}

/** Một ô thumbnail trong filmstrip (memo để không vẽ lại cả dải khi đổi ảnh). */
const FilmstripThumb = memo(function FilmstripThumb({
  photo,
  index,
  isCurrent,
  onSelect,
}: {
  photo: DevelopPhoto;
  index: number;
  isCurrent: boolean;
  onSelect: (id: number) => void;
}) {
  const labelClass = LABEL_COLORS[photo.colorLabel];

  return (
    <button
      type="button"
      onClick={() => onSelect(photo.id)}
      title={basename(photo.sourcePath)}
      aria-current={isCurrent}
      style={{ left: EDGE + index * PITCH, width: THUMB_WIDTH }}
      className={`group absolute inset-y-1.5 flex flex-col overflow-hidden rounded-sm border transition-colors ${
        isCurrent
          ? "border-neutral-300 bg-neutral-700"
          : "bg-raised border-transparent hover:bg-neutral-700"
      } ${photo.flag === "reject" ? "opacity-40" : ""}`}
    >
      <div className="flex h-3.5 items-center justify-between px-1 text-[10px] leading-none">
        <span className={isCurrent ? "text-neutral-300" : "text-neutral-600"}>{index + 1}</span>
        {photo.flag === "pick" && <span className="text-emerald-400">⚑</span>}
        {photo.flag === "reject" && <span className="text-red-400">✕</span>}
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center px-1">
        <img
          src={paAssetUrl("thumbs", photo.fileHash)}
          alt=""
          decoding="async"
          draggable={false}
          className={`max-h-full max-w-full object-contain transition-[filter] ${
            isCurrent ? "" : "brightness-[.8] group-hover:brightness-100"
          }`}
        />
      </div>
      <div className="flex h-3.5 items-center justify-center text-[10px] leading-none tracking-tighter text-neutral-400">
        {photo.rating > 0 ? "★".repeat(photo.rating) : ""}
      </div>
      {labelClass && <span className={`absolute right-0 bottom-0 left-0 h-[2px] ${labelClass}`} />}
    </button>
  );
});

/** Filmstrip điều hướng ảnh trong Develop. */
export const DevelopFilmstrip = memo(function DevelopFilmstrip({
  currentPhotoId,
  photos,
  totalCount,
  filter,
  onFilterChange,
  onSelectPhoto,
  onStep,
}: DevelopFilmstripProps) {
  const index = photos.findIndex((p) => p.id === currentPhotoId);
  const current = index >= 0 ? photos[index] : undefined;
  const strip = useStrip(photos.length, index);

  return (
    <div className="bg-panel flex h-[104px] shrink-0 flex-col border-t border-black/50">
      {/* Thanh thông tin trên dải ảnh */}
      <div className="flex h-6 shrink-0 items-center gap-2 border-b border-neutral-800/60 px-2 text-[12px]">
        <NavBtn title="Ảnh trước (←)" disabled={index <= 0} onClick={() => onStep(-1)}>
          <path d="M10 3L5 8l5 5" />
        </NavBtn>
        <NavBtn
          title="Ảnh sau (→)"
          disabled={index < 0 || index >= photos.length - 1}
          onClick={() => onStep(1)}
        >
          <path d="M6 3l5 5-5 5" />
        </NavBtn>
        <span className="text-neutral-400">
          {filter === "all" ? "Tất cả ảnh" : filter === "pick" ? "Ảnh được giữ" : "Ảnh có sao"}
          <span className="text-neutral-600">
            {" "}
            · {photos.length}
            {filter !== "all" ? ` / ${totalCount}` : ""} ảnh
          </span>
        </span>
        {current && (
          <span className="truncate text-neutral-500">
            / <span className="text-neutral-300">{basename(current.sourcePath)}</span>
          </span>
        )}

        <div className="flex-1" />

        <span className="text-neutral-600">Lọc</span>
        <div className="bg-well flex rounded p-px">
          {FILTERS.map((f) => (
            <button
              key={f.value}
              type="button"
              title={f.title}
              onClick={() => onFilterChange(f.value)}
              className={`rounded-[3px] px-2 py-px transition-colors ${
                filter === f.value
                  ? "bg-neutral-700/80 text-neutral-100"
                  : "text-neutral-500 hover:text-neutral-300"
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>
      </div>

      {/* Dải thumbnail */}
      <div
        ref={strip.ref}
        onScroll={strip.onScroll}
        onWheel={strip.onWheel}
        className="min-h-0 flex-1 overflow-x-auto overflow-y-hidden"
      >
        {photos.length > 0 ? (
          <div className="relative h-full" style={{ width: strip.width }}>
            {photos.slice(strip.start, strip.end).map((photo, i) => (
              <FilmstripThumb
                key={photo.id}
                photo={photo}
                index={strip.start + i}
                isCurrent={photo.id === currentPhotoId}
                onSelect={onSelectPhoto}
              />
            ))}
          </div>
        ) : (
          <span className="flex h-full items-center px-4 text-[12px] text-neutral-600">
            Không có ảnh nào khớp bộ lọc.
          </span>
        )}
      </div>
    </div>
  );
});

/** Nút ← → nhỏ. */
function NavBtn({
  children,
  title,
  disabled,
  onClick,
}: {
  children: React.ReactNode;
  title: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className="flex h-5 w-5 items-center justify-center rounded text-neutral-400 transition-colors hover:bg-neutral-800 hover:text-neutral-100 disabled:opacity-25 disabled:hover:bg-transparent"
    >
      <svg
        className="h-3 w-3"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {children}
      </svg>
    </button>
  );
}
