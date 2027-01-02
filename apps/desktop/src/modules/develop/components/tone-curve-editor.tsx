/**
 * @module modules/develop/components/tone-curve-editor
 * Trình sửa một đường cong dạng điểm (SVG), của chung hay của một kênh màu: vẽ đường cong thật lấy mẫu từ
 * `sampleToneCurve1024` (cùng hàm GPU dùng, nên khớp với ảnh), nền là histogram.
 * Nhấp lên vùng đồ thị để thêm điểm, kéo để di chuyển, nhấp đúp vào điểm để xoá.
 * Hai điểm đầu/cuối chỉ di chuyển theo trục dọc.
 */
import { sampleToneCurve1024, type ToneCurve } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useMemo, useRef, useState } from "react";

/** Các điểm `[x, y]` của một đường cong, trong `[0, 1]`. */
export type CurvePoints = ToneCurve["points_rgb"];

/** Thuộc tính của {@link ToneCurveEditor}. */
export interface ToneCurveEditorProps {
  /** Đường cong cần vẽ: các điểm ở `points_rgb`, cộng phần của các thanh trượt tham số. */
  curve: ToneCurve;
  /** Tên đường cong, cho trình đọc màn hình. */
  label: string;
  /** Màu nét vẽ. */
  color: string;
  /** Histogram chuẩn hoá `[0, 1]` để vẽ nền (có thể `null`). */
  histogram: Float32Array | null;
  /**
   * Gọi khi danh sách điểm thay đổi.
   * @param points các điểm `[x, y]` trong `[0, 1]`, đã sắp theo `x`
   * @param commit `true` khi bắt đầu một thao tác mới (ghi mốc Undo)
   * @param label nhãn thao tác cho lịch sử
   */
  onChange: (points: CurvePoints, commit: boolean, label: string) => void;
}

/** Kích thước hệ toạ độ SVG (đơn vị viewBox). */
const SIZE = 256;
/** Khoảng cách tối thiểu theo `x` giữa hai điểm kề nhau. */
const MIN_GAP = 0.02;
/** Bán kính bắt điểm khi nhấp (theo đơn vị chuẩn hoá). */
const HIT_RADIUS = 0.05;

/** Kẹp vào `[0, 1]`. */
function clamp01(v: number): number {
  return Math.min(1, Math.max(0, v));
}

/** Danh sách điểm hợp lệ, đã sắp theo `x` (tối thiểu hai điểm đầu/cuối). */
function normalizedPoints(curve: ToneCurve): CurvePoints {
  const pts = curve.points_rgb
    .map(([x, y]): [number, number] => [clamp01(x), clamp01(y)])
    .sort((a, b) => a[0] - b[0]);
  return pts.length >= 2
    ? pts
    : [
        [0, 0],
        [1, 1],
      ];
}

/** Trình sửa đường cong tông màu dạng điểm. */
export function ToneCurveEditor({
  curve,
  label,
  color,
  histogram,
  onChange,
}: ToneCurveEditorProps) {
  const svgRef = useRef<SVGSVGElement>(null);
  const [dragIdx, setDragIdx] = useState<number | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  const points = useMemo(() => normalizedPoints(curve), [curve]);
  const samples = useMemo(() => sampleToneCurve1024(curve), [curve]);

  const curvePath = useMemo(() => {
    const n = samples.length;
    const parts: string[] = [];
    for (let i = 0; i < n; i += 4) {
      const x = (i / (n - 1)) * SIZE;
      const y = (1 - (samples[i] ?? 0)) * SIZE;
      parts.push(`${i === 0 ? "M" : "L"}${x.toFixed(1)} ${y.toFixed(1)}`);
    }
    parts.push(`L${SIZE} ${((1 - (samples[n - 1] ?? 1)) * SIZE).toFixed(1)}`);
    return parts.join(" ");
  }, [samples]);

  const histPath = useMemo(() => {
    if (!histogram || histogram.length < 2) return null;
    const n = histogram.length;
    const parts = [`M0 ${SIZE}`];
    for (let i = 0; i < n; i++) {
      const x = (i / (n - 1)) * SIZE;
      const y = SIZE - (histogram[i] ?? 0) * SIZE * 0.9;
      parts.push(`L${x.toFixed(1)} ${y.toFixed(1)}`);
    }
    parts.push(`L${SIZE} ${SIZE} Z`);
    return parts.join(" ");
  }, [histogram]);

  /** Đổi toạ độ chuột sang toạ độ chuẩn hoá `[0, 1]` (y hướng lên). */
  const toLocal = (e: PointerEvent): [number, number] => {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect) return [0, 0];
    return [
      clamp01((e.clientX - rect.left) / rect.width),
      clamp01(1 - (e.clientY - rect.top) / rect.height),
    ];
  };

  /** Tìm điểm gần vị trí chuột nhất trong bán kính bắt. */
  const hitTest = (x: number, y: number): number | null => {
    let best: number | null = null;
    let bestDist = HIT_RADIUS;
    points.forEach(([px, py], i) => {
      const d = Math.hypot(px - x, py - y);
      if (d < bestDist) {
        bestDist = d;
        best = i;
      }
    });
    return best;
  };

  /** Di chuyển điểm `idx` tới `(x, y)`, giữ thứ tự và cố định `x` của hai đầu mút. */
  const movePoint = (idx: number, x: number, y: number): CurvePoints => {
    const next = points.map((p): [number, number] => [p[0], p[1]]);
    const last = next.length - 1;
    let nx = x;
    if (idx === 0) nx = next[0]?.[0] ?? 0;
    else if (idx === last) nx = next[last]?.[0] ?? 1;
    else {
      const lo = (next[idx - 1]?.[0] ?? 0) + MIN_GAP;
      const hi = (next[idx + 1]?.[0] ?? 1) - MIN_GAP;
      nx = Math.min(hi, Math.max(lo, x));
    }
    next[idx] = [nx, y];
    return next;
  };

  const handlePointerDown = (e: PointerEvent<SVGSVGElement>) => {
    if (e.button !== 0) return;
    const [x, y] = toLocal(e);
    const hit = hitTest(x, y);
    e.currentTarget.setPointerCapture(e.pointerId);
    if (hit !== null) {
      setDragIdx(hit);
      onChange(movePoint(hit, x, y), true, "Kéo điểm đường cong");
      return;
    }
    // Thêm điểm mới nằm trên đường cong hiện tại tại vị trí x đã nhấp.
    const insertAt = points.findIndex((p) => p[0] > x);
    if (insertAt <= 0) return;
    const prevX = points[insertAt - 1]?.[0] ?? 0;
    const nextX = points[insertAt]?.[0] ?? 1;
    if (x - prevX < MIN_GAP || nextX - x < MIN_GAP) return;
    const onCurve = samples[Math.round(x * (samples.length - 1))] ?? x;
    const next = [...points];
    next.splice(insertAt, 0, [x, clamp01(onCurve)]);
    setDragIdx(insertAt);
    onChange(next, true, "Thêm điểm đường cong");
  };

  const handlePointerMove = (e: PointerEvent<SVGSVGElement>) => {
    const [x, y] = toLocal(e);
    if (dragIdx === null) {
      setHoverIdx(hitTest(x, y));
      return;
    }
    onChange(movePoint(dragIdx, x, y), false, "Kéo điểm đường cong");
  };

  const handlePointerUp = (e: PointerEvent<SVGSVGElement>) => {
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    setDragIdx(null);
  };

  const handleDoubleClick = (e: React.MouseEvent<SVGSVGElement>) => {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect) return;
    const x = clamp01((e.clientX - rect.left) / rect.width);
    const y = clamp01(1 - (e.clientY - rect.top) / rect.height);
    const hit = hitTest(x, y);
    if (hit === null || hit === 0 || hit === points.length - 1) return;
    onChange(
      points.filter((_, i) => i !== hit),
      true,
      "Xoá điểm đường cong",
    );
  };

  const active = dragIdx ?? hoverIdx;
  const activePoint = active !== null ? points[active] : undefined;

  return (
    <div className="relative">
      <svg
        ref={svgRef}
        viewBox={`0 0 ${SIZE} ${SIZE}`}
        className={`bg-well block aspect-square w-full touch-none rounded-md ${
          dragIdx !== null
            ? "cursor-grabbing"
            : hoverIdx !== null
              ? "cursor-grab"
              : "cursor-crosshair"
        }`}
        role="img"
        aria-label={label}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerLeave={() => dragIdx === null && setHoverIdx(null)}
        onDoubleClick={handleDoubleClick}
      >
        {histPath && <path d={histPath} fill={color} fillOpacity={0.07} />}
        {[0.25, 0.5, 0.75].map((t) => (
          <g key={t} stroke="#2b2b2b" strokeWidth={1}>
            <line x1={t * SIZE} y1={0} x2={t * SIZE} y2={SIZE} />
            <line x1={0} y1={t * SIZE} x2={SIZE} y2={t * SIZE} />
          </g>
        ))}
        <line
          x1={0}
          y1={SIZE}
          x2={SIZE}
          y2={0}
          stroke="#3d3d3d"
          strokeWidth={1}
          strokeDasharray="4 4"
        />
        <path d={curvePath} fill="none" stroke={color} strokeWidth={1.6} />
        {points.map(([px, py], i) => (
          <circle
            // biome-ignore lint/suspicious/noArrayIndexKey: điểm curve không có định danh riêng, thứ tự theo x là ổn định
            key={i}
            cx={px * SIZE}
            cy={(1 - py) * SIZE}
            r={i === active ? 5.5 : 4.5}
            fill={i === active ? "#ffffff" : "#1b1b1b"}
            stroke={color}
            strokeWidth={1.4}
          />
        ))}
      </svg>
      {activePoint && (
        <span className="pointer-events-none absolute top-1.5 left-2 text-[11px] text-neutral-400 tabular-nums">
          {Math.round(activePoint[0] * 255)} → {Math.round(activePoint[1] * 255)}
        </span>
      )}
    </div>
  );
}
