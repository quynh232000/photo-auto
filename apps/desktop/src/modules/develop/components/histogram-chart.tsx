/**
 * @module modules/develop/components/histogram-chart
 * Biểu đồ Histogram RGB + Luma (SVG 64 cột) cập nhật real-time khi kéo thanh trượt.
 */
import type { HistogramData } from "@photo-auto/gl-pipeline";

/** Thuộc tính của {@link HistogramChart}. */
export interface HistogramChartProps {
  /** Dữ liệu histogram chuẩn hoá `[0, 1]`, `null` khi đang tải. */
  data: HistogramData | null;
}

function buildAreaPath(values: Float32Array, width: number, height: number): string {
  const n = values.length;
  if (n < 2) return "";
  const parts: string[] = [`M 0 ${height}`];
  for (let i = 0; i < n; i++) {
    const x = (i / (n - 1)) * width;
    const y = height - (values[i] ?? 0) * (height - 4);
    parts.push(`L ${x.toFixed(1)} ${y.toFixed(1)}`);
  }
  parts.push(`L ${width} ${height} Z`);
  return parts.join(" ");
}

/** Biểu đồ Histogram RGB + độ sáng đặt ở đầu thanh công cụ Develop. */
export function HistogramChart({ data }: HistogramChartProps) {
  const w = 260;
  const h = 76;

  return (
    <div className="overflow-hidden rounded border border-neutral-800 bg-neutral-950 p-1.5">
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="block h-[76px] w-full"
        role="img"
        aria-label="Histogram RGB"
      >
        {/* Vạch chia 25% / 50% / 75% */}
        <line x1={w * 0.25} y1={0} x2={w * 0.25} y2={h} stroke="#262626" strokeWidth={1} />
        <line x1={w * 0.5} y1={0} x2={w * 0.5} y2={h} stroke="#262626" strokeWidth={1} />
        <line x1={w * 0.75} y1={0} x2={w * 0.75} y2={h} stroke="#262626" strokeWidth={1} />

        {data && (
          <>
            <path d={buildAreaPath(data.r, w, h)} fill="rgba(239, 68, 68, 0.35)" />
            <path d={buildAreaPath(data.g, w, h)} fill="rgba(34, 197, 94, 0.35)" />
            <path d={buildAreaPath(data.b, w, h)} fill="rgba(59, 130, 246, 0.35)" />
            <path
              d={buildAreaPath(data.luma, w, h)}
              fill="rgba(229, 229, 229, 0.16)"
              stroke="rgba(229, 229, 229, 0.55)"
              strokeWidth={1}
            />
          </>
        )}
      </svg>
    </div>
  );
}
