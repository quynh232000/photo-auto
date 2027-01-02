/**
 * @module modules/develop/components/local-overlay
 * Lớp phủ của công cụ Chỉnh từng vùng, khít khung ảnh đang hiện:
 * - đang cầm cọ: con trỏ là đầu cọ đúng cỡ (vòng trong là phần đậm, ngoài đó tan dần), lăn chuột để đổi cỡ;
 * - không cầm cọ: dải chuyển và vùng tròn có tay nắm để kéo; chỗ khác của ảnh vẫn phóng to, di chuyển như thường.
 *
 * Phần tô đỏ cho thấy vùng phủ tới đâu do GPU vẽ (`GlColorPipeline.setShownArea`), không nằm ở đây.
 */
import type { CropRect, LocalArea } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useEffect, useMemo, useRef } from "react";
import type { LocalTool } from "../hooks/use-local-tool";
import type { Size } from "../lib/crop-geometry";
import { handlesOf, type ShapePart } from "../lib/local-geometry";
import { BRUSH_STEP, type Point, viewTransform } from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";

/** Thuộc tính của {@link LocalOverlay}. */
export interface LocalOverlayProps {
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Tỉ lệ hiển thị (px màn hình trên mỗi px ảnh làm việc). */
  scale: number;
  /** Vùng đang chọn. */
  area: LocalArea;
  /** Thao tác con trỏ. */
  tool: LocalTool;
  /** Đang giữ phím cách: kéo để di chuyển ảnh. */
  panning: boolean;
}

/** Tên tay nắm cho trình đọc màn hình và tooltip. */
const PART_LABELS: Record<ShapePart, string> = {
  move: "Kéo để dời vùng",
  from: "Đầu đậm của dải chuyển",
  to: "Đầu tan hết của dải chuyển",
  left: "Kéo để đổi bề ngang",
  right: "Kéo để đổi bề ngang",
  top: "Kéo để đổi chiều cao",
  bottom: "Kéo để đổi chiều cao",
};

/** Lớp phủ tô cọ và kéo hình của vùng đang chọn. */
export function LocalOverlay({
  size,
  crop,
  content,
  scale,
  area,
  tool,
  panning,
}: LocalOverlayProps) {
  const cursorRef = useRef<HTMLDivElement>(null);
  const brush = useDevelopStore((s) => s.localBrush);
  const radius = useDevelopStore((s) => s.localRadius);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);
  const { stageRef } = tool;
  const diameter = Math.max(4, 2 * radius * Math.max(size.width, size.height) * scale);
  const painting = brush !== null && !panning;

  // Gắn tay vì listener của React là thụ động, không chặn được khung ngoài cuộn theo.
  useEffect(() => {
    const root = stageRef.current;
    if (!root || brush === null) return;
    const onWheel = (e: WheelEvent) => {
      if (e.ctrlKey || e.metaKey || e.deltaY === 0) return;
      e.preventDefault();
      const { localRadius, setLocalRadius } = useDevelopStore.getState();
      setLocalRadius(e.deltaY < 0 ? localRadius * BRUSH_STEP : localRadius / BRUSH_STEP);
    };
    root.addEventListener("wheel", onWheel, { passive: false });
    return () => root.removeEventListener("wheel", onWheel);
  }, [stageRef, brush]);

  /** Đưa đầu cọ tới con trỏ. */
  const moveCursor = (e: PointerEvent<HTMLDivElement>) => {
    const cursor = cursorRef.current;
    if (!cursor) return;
    const box = e.currentTarget.getBoundingClientRect();
    cursor.style.translate = `${e.clientX - box.left}px ${e.clientY - box.top}px`;
    cursor.style.opacity = "1";
  };
  const hideCursor = () => {
    if (cursorRef.current && tool.drawing === null) cursorRef.current.style.opacity = "0";
  };

  const handles = brush === null ? handlesOf(area.shape, size) : [];
  return (
    <div
      ref={stageRef}
      data-local-overlay
      className={`absolute inset-0 touch-none ${painting ? "cursor-none" : "pointer-events-none"}`}
      onPointerDown={tool.brush.onPointerDown}
      onPointerMove={(e) => {
        if (painting) moveCursor(e);
        tool.brush.onPointerMove(e);
      }}
      onPointerUp={tool.brush.onPointerUp}
      onPointerCancel={tool.brush.onPointerCancel}
      onPointerLeave={hideCursor}
    >
      <svg
        className="pointer-events-none absolute inset-0 h-full w-full"
        viewBox={`0 0 ${content.width} ${content.height}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <g transform={view.svg}>
          <path
            ref={tool.liveRef}
            className={tool.drawing === "erase" ? "text-white" : "text-red-500"}
            fill="none"
            stroke="currentColor"
            strokeOpacity={0.4}
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          {brush === null ? <Outline area={area} size={size} /> : null}
        </g>
      </svg>

      {handles.map(({ part, at }) => (
        <Handle
          key={part}
          part={part}
          at={view.toView(at)}
          content={content}
          dragging={tool.dragging}
          events={panning ? undefined : tool.handle(part)}
        />
      ))}

      {painting ? (
        <div
          ref={cursorRef}
          className="pointer-events-none absolute top-0 left-0 opacity-0"
          aria-hidden="true"
        >
          <div
            className="flex -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-white shadow-[0_0_0_1px_rgba(0,0,0,0.55)]"
            style={{ width: diameter, height: diameter }}
          >
            <div className="h-1/2 w-1/2 rounded-full border border-dashed border-white/50" />
          </div>
        </div>
      ) : null}
    </div>
  );
}

/** Đường viền của hình: hai vạch của dải chuyển, hoặc bầu dục. Viền tối bên dưới để thấy được trên nền sáng. */
function Outline({ area: { shape }, size }: { area: LocalArea; size: Size }) {
  const long = Math.max(size.width, size.height);
  let path = "";
  let faint = "";
  if (shape.kind === "linear") {
    const from: Point = [shape.from[0] * size.width, shape.from[1] * size.height];
    const to: Point = [shape.to[0] * size.width, shape.to[1] * size.height];
    const [dx, dy] = [to[0] - from[0], to[1] - from[1]];
    const length = Math.hypot(dx, dy) || 1;
    // Vạch ngang qua cả ảnh, vuông góc với hướng chuyển.
    const [nx, ny] = [(-dy / length) * 2 * long, (dx / length) * 2 * long];
    const across = ([x, y]: Point) => `M${x - nx} ${y - ny}L${x + nx} ${y + ny}`;
    path = `${across(from)}M${from[0]} ${from[1]}L${to[0]} ${to[1]}`;
    faint = across(to);
  } else if (shape.kind === "radial") {
    const [cx, cy] = [shape.center[0] * size.width, shape.center[1] * size.height];
    const ellipse = (k: number) => {
      const [rx, ry] = [shape.radius[0] * long * k, shape.radius[1] * long * k];
      return `M${cx - rx} ${cy}a${rx} ${ry} 0 1 0 ${2 * rx} 0a${rx} ${ry} 0 1 0 ${-2 * rx} 0`;
    };
    path = ellipse(1);
    faint = ellipse(Math.max(0, 1 - shape.feather));
  }
  if (!path) return null;
  return (
    <g fill="none">
      <path
        d={path + faint}
        stroke="#000"
        strokeOpacity={0.4}
        strokeWidth={3}
        vectorEffect="non-scaling-stroke"
      />
      <path d={path} stroke="#fff" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
      <path
        d={faint}
        stroke="#fff"
        strokeOpacity={0.75}
        strokeWidth={1}
        strokeDasharray="4 4"
        vectorEffect="non-scaling-stroke"
      />
    </g>
  );
}

/** Một tay nắm; không hiện khi nằm ngoài phần ảnh đang xem. */
function Handle({
  part,
  at: [x, y],
  content,
  dragging,
  events,
}: {
  part: ShapePart;
  at: Point;
  content: Size;
  dragging: boolean;
  events: ReturnType<LocalTool["handle"]> | undefined;
}) {
  const inside = x >= 0 && y >= 0 && x <= content.width && y <= content.height;
  // Đang kéo mà ra khỏi khung thì phải giữ phần tử, nếu không con trỏ bị mất.
  if (!inside && !dragging) return null;
  return (
    <span
      data-local-handle={part}
      title={PART_LABELS[part]}
      {...events}
      className={`pointer-events-auto absolute flex h-7 w-7 -translate-x-1/2 -translate-y-1/2 touch-none items-center justify-center ${
        part === "move" ? "cursor-move" : dragging ? "cursor-grabbing" : "cursor-grab"
      }`}
      style={{ left: `${(100 * x) / content.width}%`, top: `${(100 * y) / content.height}%` }}
    >
      <span
        className={`rounded-full border-2 border-white shadow-[0_0_0_1px_rgba(0,0,0,0.5)] ${
          part === "move" ? "bg-lamp-400 h-3.5 w-3.5" : "h-3 w-3 bg-black/50"
        }`}
      />
    </span>
  );
}
