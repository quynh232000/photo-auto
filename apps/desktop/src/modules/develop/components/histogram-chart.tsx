/**
 * @module modules/develop/components/histogram-chart
 * Biểu đồ Histogram RGB + Luma (SVG 64 cột) cập nhật real-time khi kéo thanh trượt.
 * Phiên bản chuyên nghiệp với gradient fill và overlay blending.
 */
import type { HistogramData } from "@photo-auto/gl-pipeline";

/** Thuộc tính của {@link HistogramChart}. */
export interface HistogramChartProps {
  /** Dữ liệu histogram chuẩn hoá `[0, 1]`, `null` khi đang tải. */
  data: HistogramData | null;
}

/** Tạo đường SVG area cho một mảng giá trị histogram. */
function buildAreaPath(values: Float32Array, width: number, height: number): string {
  const n = values.length;
  if (n < 2) return "";
  const parts: string[] = [`M 0 ${height}`];
  for (let i = 0; i < n; i++) {
    const x = (i / (n - 1)) * width;
    const y = height - (values[i] ?? 0) * (height - 2);
    parts.push(`L ${x.toFixed(1)} ${y.toFixed(1)}`);
  }
  parts.push(`L ${width} ${height} Z`);
  return parts.join(" ");
}

/** Biểu đồ Histogram RGB + độ sáng chuyên nghiệp. */
export function HistogramChart({ data }: HistogramChartProps) {
  const w = 280;
  const h = 80;

  return (
    <div className="rounded-md bg-[#111114] p-2">
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="block w-full"
        style={{ height: 80 }}
        role="img"
        aria-label="Histogram RGB"
      >
        <defs>
          <linearGradient id="hist-r" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgb(239, 68, 68)" stopOpacity="0.5" />
            <stop offset="100%" stopColor="rgb(239, 68, 68)" stopOpacity="0.08" />
          </linearGradient>
          <linearGradient id="hist-g" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgb(34, 197, 94)" stopOpacity="0.5" />
            <stop offset="100%" stopColor="rgb(34, 197, 94)" stopOpacity="0.08" />
          </linearGradient>
          <linearGradient id="hist-b" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="rgb(59, 130, 246)" stopOpacity="0.5" />
            <stop offset="100%" stopColor="rgb(59, 130, 246)" stopOpacity="0.08" />
          </linearGradient>
        </defs>

        {/* Vạch chia */}
        {[0.25, 0.5, 0.75].map((pct) => (
          <line
            key={pct}
            x1={w * pct}
            y1={0}
            x2={w * pct}
            y2={h}
            stroke="#222228"
            strokeWidth={0.5}
          />
        ))}

        {data && (
          <>
            <path d={buildAreaPath(data.r, w, h)} fill="url(#hist-r)" />
            <path d={buildAreaPath(data.g, w, h)} fill="url(#hist-g)" />
            <path d={buildAreaPath(data.b, w, h)} fill="url(#hist-b)" />
            <path
              d={buildAreaPath(data.luma, w, h)}
              fill="rgba(255, 255, 255, 0.06)"
              stroke="rgba(255, 255, 255, 0.3)"
              strokeWidth={0.8}
            />
          </>
        )}

        {/* Nhãn zones */}
        <text x={4} y={h - 3} fontSize="7" fill="#444">
          Shadows
        </text>
        <text x={w / 2 - 14} y={h - 3} fontSize="7" fill="#444">
          Mids
        </text>
        <text x={w - 42} y={h - 3} fontSize="7" fill="#444">
          Highlights
        </text>
      </svg>
    </div>
  );
}
