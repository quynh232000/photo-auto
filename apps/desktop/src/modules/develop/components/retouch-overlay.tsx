/**
 * @module modules/develop/components/retouch-overlay
 * Lớp phủ của công cụ Xoá vật thể, khít khung ảnh đang hiện:
 * - con trỏ là đầu cọ đúng cỡ; lăn chuột để đổi cỡ (`Ctrl` + lăn vẫn phóng to);
 * - nét đang tô màu đỏ, vùng đang dựng có dải sáng chạy qua cho tới khi vật biến mất;
 * - mỗi vùng đã xoá có một ghim: rê vào để xem lại vùng đã tô, bấm để chọn. {@link RetouchActions} là các nút của
 *   vùng đang chọn.
 */
import type { BrushStroke, CropRect, InpaintOp, RetouchOp } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import { useKeyHints } from "@/core/hotkeys";
import { deepEqual } from "@/core/lib/deep-equal";
import { Icon, type IconName } from "@/core/ui";
import type { RetouchBrush } from "../hooks/use-retouch-brush";
import type { Size } from "../lib/crop-geometry";
import {
  BRUSH_STEP,
  type Point,
  pathOf,
  strokePoints,
  strokesBounds,
  viewTransform,
} from "../lib/retouch-geometry";
import { TOOL_COMMANDS } from "../lib/shortcuts";
import { useDevelopStore } from "../store/develop.store";

/** Thuộc tính của {@link RetouchOverlay}. */
export interface RetouchOverlayProps {
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Tỉ lệ hiển thị (px màn hình trên mỗi px ảnh làm việc). */
  scale: number;
  /** Các vùng xoá của ảnh. */
  ops: readonly InpaintOp[];
  /** Cọ đang dùng. */
  brush: RetouchBrush;
  /** Đang giữ phím cách: kéo để di chuyển ảnh, không tô. */
  panning: boolean;
  /** Ẩn các ghim. */
  pinsHidden: boolean;
}

/** Lớp phủ tô và chọn vùng xoá. */
export function RetouchOverlay({
  size,
  crop,
  content,
  scale,
  ops,
  brush,
  panning,
  pinsHidden,
}: RetouchOverlayProps) {
  const rootRef = useRef<HTMLDivElement>(null);
  const cursorRef = useRef<HTMLDivElement>(null);
  const [hovered, setHovered] = useState<string | null>(null);
  /** Con trỏ đang trên ảnh. Rời ra (vd. để bấm "Cách khác") thì giấu ghim cho dễ xem kết quả. */
  const [inside, setInside] = useState(true);
  const radius = useDevelopStore((s) => s.brushRadius);
  const selected = useDevelopStore((s) => s.retouchSelected);
  const status = useDevelopStore((s) => s.retouchStatus);
  const selectRetouch = useDevelopStore((s) => s.selectRetouch);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);
  const long = Math.max(size.width, size.height);
  const diameter = Math.max(3, 2 * radius * long * scale);

  // Gắn tay vì listener của React là thụ động, không chặn được khung ngoài cuộn theo.
  useEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey || e.deltaY === 0) return;
      e.preventDefault();
      const { brushRadius, setBrushRadius } = useDevelopStore.getState();
      setBrushRadius(e.deltaY < 0 ? brushRadius * BRUSH_STEP : brushRadius / BRUSH_STEP);
    };
    root.addEventListener("wheel", onWheel, { passive: false });
    return () => root.removeEventListener("wheel", onWheel);
  }, []);

  /** Đưa đầu cọ tới con trỏ; giấu nó khi con trỏ nằm trên ghim hoặc nút. */
  const moveCursor = (e: PointerEvent<HTMLDivElement>) => {
    const cursor = cursorRef.current;
    if (!cursor) return;
    const box = e.currentTarget.getBoundingClientRect();
    cursor.style.translate = `${e.clientX - box.left}px ${e.clientY - box.top}px`;
    cursor.style.opacity = e.target === e.currentTarget && !panning ? "1" : "0";
  };

  const waiting = ops.filter((op) => !isShown(op, status.shown));
  const working = status.error ? [] : waiting;
  const outlined = ops.find((op) => op.id === hovered);
  const pins = brush.drawing || pinsHidden || !inside ? [] : ops;

  return (
    <div
      ref={rootRef}
      data-retouch-overlay
      className={`absolute inset-0 touch-none ${panning ? "" : "cursor-none"}`}
      onPointerDown={panning ? undefined : brush.handlers.onPointerDown}
      onPointerMove={(e) => {
        moveCursor(e);
        brush.handlers.onPointerMove(e);
      }}
      onPointerUp={brush.handlers.onPointerUp}
      onPointerCancel={brush.handlers.onPointerCancel}
      onPointerEnter={(e) => {
        setInside(true);
        moveCursor(e);
      }}
      onPointerLeave={() => {
        setInside(false);
        setHovered(null);
        if (cursorRef.current && !brush.drawing) cursorRef.current.style.opacity = "0";
      }}
    >
      <svg
        className="pointer-events-none absolute inset-0 h-full w-full text-red-500"
        viewBox={`0 0 ${content.width} ${content.height}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        {working.map((op) => (
          <Working key={op.id} op={op} size={size} transform={view.svg} />
        ))}
        <g transform={view.svg} opacity={0.5}>
          {outlined ? <Strokes strokes={outlined.strokes} size={size} /> : null}
          <Strokes strokes={brush.pending} size={size} />
          <path
            ref={brush.liveRef}
            fill="none"
            stroke="currentColor"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </g>
      </svg>

      {pins.map((op, i) => (
        <Pin
          key={op.id}
          label={`Vùng xoá ${i + 1}`}
          at={view.toView(centerOf(op, size))}
          content={content}
          active={op.id === selected}
          onSelect={() => selectRetouch(op.id === selected ? null : op.id)}
          onHover={(on) => setHovered(on ? op.id : null)}
        />
      ))}

      <div
        ref={cursorRef}
        className="pointer-events-none absolute top-0 left-0 opacity-0"
        aria-hidden="true"
      >
        <div
          className="-translate-x-1/2 -translate-y-1/2 rounded-full border border-white shadow-[0_0_0_1px_rgba(0,0,0,0.55),inset_0_0_0_1px_rgba(0,0,0,0.35)]"
          style={{ width: diameter, height: diameter }}
        />
      </div>
      <span role="status" className="sr-only">
        {working.length > 0 ? "Đang xoá vật thể" : ""}
      </span>
    </div>
  );
}

/** Đúng phép sửa này đã có trên hình. */
export const isShown = (op: RetouchOp, shown: readonly RetouchOp[]) =>
  shown.some((other) => deepEqual(op, other));

/** Tâm vùng đã tô (px ảnh làm việc). */
function centerOf(op: InpaintOp, size: Size): Point {
  const { left, right, top, bottom } = strokesBounds(op.strokes, size);
  return [(left + right) / 2, (top + bottom) / 2];
}

/** Các nét đã lưu, vẽ bằng màu chữ hiện tại. */
function Strokes({ strokes, size }: { strokes: readonly BrushStroke[]; size: Size }) {
  const long = Math.max(size.width, size.height);
  return strokes.map((stroke, i) => (
    <path
      // biome-ignore lint/suspicious/noArrayIndexKey: nét chỉ thêm hoặc bớt ở cuối
      key={i}
      d={pathOf(strokePoints(stroke, size), stroke.fill)}
      fill={stroke.fill ? "currentColor" : "none"}
      stroke="currentColor"
      strokeWidth={2 * stroke.radius * long}
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  ));
}

/** Dải sáng chạy qua vùng đang dựng. */
function Working({ op, size, transform }: { op: InpaintOp; size: Size; transform: string }) {
  const id = useId();
  const { left, top, right, bottom } = strokesBounds(op.strokes, size);
  const width = right - left;
  return (
    <g transform={transform}>
      <defs>
        <mask id={`${id}-mask`}>
          <g className="text-white">
            <Strokes strokes={op.strokes} size={size} />
          </g>
        </mask>
        <linearGradient id={`${id}-sweep`}>
          <stop offset="0" stopColor="#fff" stopOpacity="0" />
          <stop offset="0.5" stopColor="#fff" stopOpacity="0.75" />
          <stop offset="1" stopColor="#fff" stopOpacity="0" />
        </linearGradient>
      </defs>
      <g mask={`url(#${id}-mask)`}>
        <rect
          x={left}
          y={top}
          width={width}
          height={bottom - top}
          className="text-lamp-300"
          fill="currentColor"
          opacity={0.35}
        />
        <rect
          x={left}
          y={top}
          width={width}
          height={bottom - top}
          fill={`url(#${id}-sweep)`}
          className="animate-retouch-sweep"
        />
      </g>
    </g>
  );
}

/** Ghim của một phép sửa; không hiện khi nó nằm ngoài phần ảnh đang xem. */
export function Pin({
  label,
  title = "Bấm để thử cách khác hoặc khôi phục",
  at: [x, y],
  content,
  active,
  onSelect,
  onHover,
}: {
  label: string;
  title?: string;
  at: Point;
  content: Size;
  active: boolean;
  onSelect: () => void;
  onHover: (on: boolean) => void;
}) {
  if (x < 0 || y < 0 || x > content.width || y > content.height) return null;
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={active}
      title={title}
      onPointerDown={(e) => e.stopPropagation()}
      onPointerEnter={() => onHover(true)}
      onPointerLeave={() => onHover(false)}
      onClick={onSelect}
      className="group/pin absolute flex h-6 w-6 -translate-x-1/2 -translate-y-1/2 items-center justify-center"
      style={{ left: `${(100 * x) / content.width}%`, top: `${(100 * y) / content.height}%` }}
    >
      <span
        className={`rounded-full border-2 shadow-[0_0_0_1px_rgba(0,0,0,0.5)] transition-[width,height,background-color] duration-100 ${
          active
            ? "bg-lamp-400 h-3.5 w-3.5 border-white"
            : "h-3 w-3 border-white/90 bg-black/50 group-hover/pin:h-3.5 group-hover/pin:w-3.5"
        }`}
      />
    </button>
  );
}

/**
 * Thanh nút của vùng đang chọn, đặt ở một chỗ cố định dưới vùng xem: không che chỗ vừa xoá hay vật bên cạnh, và bấm
 * "Cách khác" nhiều lần liền mà không phải đuổi theo nút.
 */
export function RetouchActions({ ops }: { ops: readonly InpaintOp[] }) {
  const { hint } = useKeyHints();
  const selected = useDevelopStore((s) => s.retouchSelected);
  const shown = useDevelopStore((s) => s.retouchStatus.shown);
  const varyRetouch = useDevelopStore((s) => s.varyRetouch);
  const removeRetouch = useDevelopStore((s) => s.removeRetouch);
  const op = ops.find((op) => op.id === selected);
  if (!op) return null;
  const busy = !isShown(op, shown);
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center">
      <div className="bg-bar/95 pointer-events-auto flex items-center rounded-lg p-1 shadow-[0_4px_16px_rgba(0,0,0,0.5)] transition-opacity duration-150 starting:opacity-0">
        <ActionButton
          icon="sparkle"
          title="Dựng lại phần nền theo cách khác"
          disabled={busy}
          onClick={() => varyRetouch(op.id)}
        >
          Cách khác
        </ActionButton>
        <ActionButton
          icon="undo"
          title={hint("Trả lại vật đã xoá", TOOL_COMMANDS.remove)}
          onClick={() => removeRetouch(op.id)}
        >
          Khôi phục
        </ActionButton>
      </div>
    </div>
  );
}

/** Một nút trong {@link RetouchActions}. */
export function ActionButton({
  icon,
  title,
  disabled = false,
  onClick,
  children,
}: {
  icon: IconName;
  title: string;
  disabled?: boolean;
  onClick: () => void;
  children: string;
}) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className="hover:bg-raised flex h-7 items-center gap-1.5 rounded-md px-2 text-[12.5px] whitespace-nowrap text-neutral-200 transition-colors hover:text-white disabled:pointer-events-none disabled:text-neutral-400"
    >
      <Icon name={icon} className="h-3.5 w-3.5" />
      {children}
    </button>
  );
}
