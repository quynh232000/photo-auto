/**
 * @module modules/develop/components/develop-filmstrip
 * Filmstrip dưới cùng của Develop: nơi duy nhất để chuyển ảnh khi đang chỉnh, và để chọn một nhóm ảnh bằng `Ctrl` hoặc
 * `Shift` + bấm. Thanh phía trên có nút ảnh trước/sau (phím ← →), thanh nhóm ảnh ({@link GroupBar}, truyền vào từ màn) và
 * bộ lọc nhanh Tất cả / Giữ / Có sao; phía dưới là dải ô ảnh ({@link FilmstripThumb}).
 *
 * Dải ảnh chỉ dựng những ô đang nhìn thấy, luôn đưa ảnh đang chỉnh về giữa, và cuộn ngang được bằng con lăn chuột.
 */
import {
  type ReactNode,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type WheelEvent,
} from "react";
import { TileRenderer } from "@/core/gl";
import { useLutLoader } from "../hooks/use-creative-lut-sync";
import type { PickMode } from "../hooks/use-photo-group";
import { basename } from "../lib/basename";
import { prefersReducedMotion } from "../lib/motion";
import type { DevelopPhoto } from "../types";
import { FilmstripThumb } from "./filmstrip-thumb";

/** Bộ lọc nhanh của filmstrip. */
export type FilmstripFilter = "all" | "pick" | "rated";

/** Thuộc tính của {@link DevelopFilmstrip}. */
export interface DevelopFilmstripProps {
  /** ID ảnh đang chỉnh. */
  currentPhotoId: number;
  /** Ảnh hiển thị (đã lọc). */
  photos: readonly DevelopPhoto[];
  /** Ảnh trong nhóm đang chọn; rỗng khi không chọn nhóm nào. */
  group: readonly DevelopPhoto[];
  /** Thanh nhóm ảnh. */
  groupBar: ReactNode;
  /** Tổng số ảnh trong dự án (chưa lọc). */
  totalCount: number;
  /** Bộ lọc đang chọn. */
  filter: FilmstripFilter;
  /** Đổi bộ lọc. */
  onFilterChange: (filter: FilmstripFilter) => void;
  /** Bấm vào một ô; giữ nguyên tham chiếu khi không đổi, để không dựng lại mọi ô. */
  onPick: (id: number, mode: PickMode) => void;
  /** Sang ảnh trước (`-1`) hoặc ảnh sau (`1`). */
  onStep: (dir: -1 | 1) => void;
}

const FILTERS: ReadonlyArray<{ value: FilmstripFilter; label: string; title: string }> = [
  { value: "all", label: "Tất cả", title: "Mọi ảnh trong dự án" },
  { value: "pick", label: "Giữ", title: "Chỉ ảnh được giữ" },
  { value: "rated", label: "★", title: "Chỉ ảnh có từ 1 sao" },
];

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
/** Số ảnh giữ trên GPU: đủ vài màn, để cuộn qua lại không phải tải lại. */
const MAX_IMAGES = 80;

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

/** Filmstrip điều hướng ảnh trong Develop. */
export function DevelopFilmstrip({
  currentPhotoId,
  photos,
  group,
  groupBar,
  totalCount,
  filter,
  onFilterChange,
  onPick,
  onStep,
}: DevelopFilmstripProps) {
  const index = photos.findIndex((p) => p.id === currentPhotoId);
  const strip = useStrip(photos.length, index);
  const grouped = useMemo(() => new Set(group.map(({ id }) => id)), [group]);
  const loadLut = useLutLoader();
  const [renderer] = useState(() => new TileRenderer(loadLut, MAX_IMAGES));
  useEffect(() => () => renderer.dispose(), [renderer]);

  return (
    <div className="bg-panel flex h-[112px] shrink-0 flex-col border-t border-black/50">
      {/* Thanh trên dải ảnh */}
      <div className="flex h-8 shrink-0 items-center gap-2 border-b border-neutral-800/60 px-2 text-[12px]">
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
        <span className="shrink-0 text-neutral-400 tabular-nums">
          {photos.length.toLocaleString("vi-VN")}
          {filter !== "all" ? ` / ${totalCount.toLocaleString("vi-VN")}` : ""} ảnh
        </span>
        <div className="mx-1 h-4 w-px shrink-0 bg-neutral-700/60" />
        {groupBar}

        <div className="flex-1" />

        <span className="text-neutral-600 max-[1200px]:hidden">Lọc</span>
        <div className="bg-well flex shrink-0 rounded p-px">
          {FILTERS.map((f) => (
            <button
              key={f.value}
              type="button"
              title={f.title}
              onClick={() => onFilterChange(f.value)}
              className={`rounded-[3px] px-2 py-px whitespace-nowrap transition-colors ${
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
                name={basename(photo.sourcePath)}
                number={strip.start + i + 1}
                left={EDGE + (strip.start + i) * PITCH}
                width={THUMB_WIDTH}
                current={photo.id === currentPhotoId}
                grouped={grouped.has(photo.id)}
                renderer={renderer}
                onPick={onPick}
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
}

/** Nút ← → nhỏ. */
function NavBtn({
  children,
  title,
  disabled,
  onClick,
}: {
  children: ReactNode;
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
