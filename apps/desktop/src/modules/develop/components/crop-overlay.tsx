/**
 * @module modules/develop/components/crop-overlay
 * Lớp tương tác của công cụ Cắt & Xoay, phủ đúng lên canvas đang vẽ toàn bộ ảnh đã xoay
 * (vùng xem = hình bao ảnh quay `crop.angle`, gốc toạ độ tại tâm ảnh, xem `lib/crop-geometry`).
 *
 * - Ngoài khung: phủ tối; trong khung: lưới hướng dẫn (một phần ba, lưới, tỉ lệ vàng, chéo).
 * - Kéo 8 tay nắm để đổi kích thước (`Shift` giữ tỉ lệ hiện tại, `Alt` đổi đối xứng quanh tâm);
 *   kéo trong khung để di chuyển; kéo ngoài khung để xoay (`Shift` bắt theo từng độ).
 * - Nhấp đúp trong khung để hoàn tất.
 * - Trong lúc kéo hiện nhãn kích thước (px ảnh gốc) hoặc góc xoay; khi xoay hiện lưới dày.
 *
 * Mỗi lần kéo ghi đúng một mốc Undo (lần đổi đầu tiên gọi `onChange(…, true)`).
 */
import type { CropRect } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useRef, useState } from "react";
import type { AspectId } from "../lib/crop-geometry";
import {
  boxToCrop,
  type CropBox,
  cropToBox,
  type Handle,
  lockedRatio,
  MAX_STRAIGHTEN,
  moveBox,
  quarterOf,
  resizeBox,
  rotateCrop,
  rotatedBounds,
  type Size,
} from "../lib/crop-geometry";
import type { CropGuide } from "../store/develop.store";

/** Thuộc tính của {@link CropOverlay}. */
export interface CropOverlayProps {
  /** Kích thước ảnh làm việc (px, đã xoay theo EXIF). */
  size: Size;
  /** Kích thước ảnh gốc theo cùng hướng (px), để hiện kích thước file xuất. */
  sourceSize: Size;
  /** Tỉ lệ hiển thị: px màn hình trên mỗi px ảnh làm việc. */
  scale: number;
  /** Vùng cắt hiện tại. */
  crop: CropRect;
  /** Tỉ lệ khoá. */
  aspect: AspectId;
  /** Lưới hướng dẫn. */
  guide: CropGuide;
  /**
   * Đổi vùng cắt.
   * @param crop vùng cắt mới
   * @param commit `true` ở lần đổi đầu tiên của một thao tác (ghi mốc Undo)
   * @param label nhãn thao tác cho lịch sử
   */
  onChange: (crop: CropRect, commit: boolean, label: string) => void;
  /** Hoàn tất (nhấp đúp trong khung). */
  onCommit: () => void;
}

/** Trạng thái một lần kéo. */
type Drag =
  | { kind: "move"; box: CropBox; x: number; y: number }
  | { kind: "resize"; box: CropBox; handle: Handle }
  | { kind: "rotate"; crop: CropRect; px: number; py: number; a0: number };

/** 8 tay nắm và con trỏ chuột tương ứng. */
const HANDLES: ReadonlyArray<{ h: Handle; cursor: string }> = [
  { h: { hx: -1, hy: -1 }, cursor: "nwse-resize" },
  { h: { hx: 0, hy: -1 }, cursor: "ns-resize" },
  { h: { hx: 1, hy: -1 }, cursor: "nesw-resize" },
  { h: { hx: 1, hy: 0 }, cursor: "ew-resize" },
  { h: { hx: 1, hy: 1 }, cursor: "nwse-resize" },
  { h: { hx: 0, hy: 1 }, cursor: "ns-resize" },
  { h: { hx: -1, hy: 1 }, cursor: "nesw-resize" },
  { h: { hx: -1, hy: 0 }, cursor: "ew-resize" },
];

/** Con trỏ "xoay" (mũi tên cong) cho vùng ngoài khung. */
const ROTATE_CURSOR = `url("data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke-linecap="round" stroke-linejoin="round"><path d="M6 15a7 7 0 1 0 2-8" stroke="#000" stroke-width="4"/><path d="M5 3v5h5" stroke="#000" stroke-width="4"/><path d="M6 15a7 7 0 1 0 2-8" stroke="#fff" stroke-width="1.8"/><path d="M5 3v5h5" stroke="#fff" stroke-width="1.8"/></g></svg>',
)}") 12 12, grab`;

/** Tỉ lệ vàng nghịch đảo. */
const PHI = 0.381966;

/** Lớp tương tác Cắt & Xoay phủ trên canvas. */
export function CropOverlay({
  size,
  sourceSize,
  scale,
  crop,
  aspect,
  guide,
  onChange,
  onCommit,
}: CropOverlayProps) {
  const rootRef = useRef<SVGSVGElement>(null);
  const dragRef = useRef<Drag | null>(null);
  const committedRef = useRef(false);
  const [dragKind, setDragKind] = useState<Drag["kind"] | null>(null);

  const angle = crop.angle;
  const view = rotatedBounds(angle, size);
  const box = cropToBox(crop, size);

  // Toạ độ màn hình (px CSS trong overlay) của khung.
  const left = (view.width / 2 + box.cx - box.w / 2) * scale;
  const top = (view.height / 2 + box.cy - box.h / 2) * scale;
  const bw = box.w * scale;
  const bh = box.h * scale;
  const vw = view.width * scale;
  const vh = view.height * scale;

  /** Điểm chuột → toạ độ hệ Khung (px ảnh làm việc, gốc tại tâm ảnh). */
  const toFrame = (clientX: number, clientY: number) => {
    const r = rootRef.current?.getBoundingClientRect();
    if (!r) return { x: 0, y: 0 };
    return {
      x: (clientX - r.left) / scale - view.width / 2,
      y: (clientY - r.top) / scale - view.height / 2,
    };
  };

  const emit = (next: CropRect, label: string) => {
    onChange(next, !committedRef.current, label);
    committedRef.current = true;
  };

  const start = (e: PointerEvent<SVGElement>, drag: Drag) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    rootRef.current?.setPointerCapture(e.pointerId);
    dragRef.current = drag;
    committedRef.current = false;
    setDragKind(drag.kind);
  };

  const onBackgroundDown = (e: PointerEvent<SVGElement>) => {
    const r = rootRef.current?.getBoundingClientRect();
    if (!r) return;
    // Tâm xoay cố định trên màn hình: tâm khung lúc bắt đầu kéo.
    const px = r.left + left + bw / 2;
    const py = r.top + top + bh / 2;
    start(e, {
      kind: "rotate",
      crop,
      px,
      py,
      a0: Math.atan2(e.clientY - py, e.clientX - px),
    });
  };

  const onMove = (e: PointerEvent<SVGSVGElement>) => {
    const d = dragRef.current;
    if (!d) return;
    if (d.kind === "move") {
      const p = toFrame(e.clientX, e.clientY);
      const next = moveBox(d.box, p.x - d.x, p.y - d.y, angle, size);
      emit(boxToCrop(next, angle, size), "Di chuyển vùng cắt");
    } else if (d.kind === "resize") {
      const p = toFrame(e.clientX, e.clientY);
      const ratio = e.shiftKey ? d.box.w / d.box.h : lockedRatio(aspect, d.box, size);
      const next = resizeBox(
        d.box,
        d.handle,
        p,
        { ratio, symmetric: e.altKey, minSize: Math.max(8, 24 / scale) },
        angle,
        size,
      );
      emit(boxToCrop(next, angle, size), "Đổi kích thước vùng cắt");
    } else {
      const a = Math.atan2(e.clientY - d.py, e.clientX - d.px);
      let delta = ((a - d.a0) * 180) / Math.PI;
      delta = ((((delta + 180) % 360) + 360) % 360) - 180;
      const quarter = quarterOf(d.crop.angle) * 90;
      let fine = d.crop.angle - quarter + delta;
      if (e.shiftKey) fine = Math.round(fine);
      fine = Math.max(-MAX_STRAIGHTEN, Math.min(MAX_STRAIGHTEN, fine));
      emit(rotateCrop(d.crop, quarter + fine, size), "Xoay ảnh");
    }
  };

  const onUp = () => {
    dragRef.current = null;
    setDragKind(null);
  };

  // Lưới hướng dẫn (toạ độ trong khung, 0..1).
  const lines: Array<[number, number, number, number]> = [];
  const effGuide: CropGuide | "fine" = dragKind === "rotate" ? "fine" : guide;
  if (effGuide === "thirds" || effGuide === "golden") {
    const t = effGuide === "thirds" ? 1 / 3 : PHI;
    for (const f of [t, 1 - t]) {
      lines.push([f, 0, f, 1], [0, f, 1, f]);
    }
  } else if (effGuide === "grid" || effGuide === "fine") {
    const n = effGuide === "fine" ? 12 : 6;
    for (let i = 1; i < n; i++) lines.push([i / n, 0, i / n, 1], [0, i / n, 1, i / n]);
  } else if (effGuide === "diagonal") {
    lines.push([0, 0, 1, 1], [1, 0, 0, 1]);
    const sq = Math.min(bw, bh);
    // Đường chéo 45° từ bốn góc (bố cục đường chéo kiểu nhiếp ảnh).
    lines.push(
      [0, 0, sq / bw, sq / bh],
      [1, 0, 1 - sq / bw, sq / bh],
      [0, 1, sq / bw, 1 - sq / bh],
      [1, 1, 1 - sq / bw, 1 - sq / bh],
    );
  }
  const guideOpacity = dragKind ? 0.75 : 0.35;

  const outW = Math.max(1, Math.round(crop.w * sourceSize.width));
  const outH = Math.max(1, Math.round(crop.h * sourceSize.height));
  const fine = angle - quarterOf(angle) * 90;
  const readout =
    dragKind === "rotate"
      ? `${fine > 0 ? "+" : ""}${fine.toFixed(1)}°`
      : dragKind
        ? `${outW} × ${outH} px`
        : null;

  const handleLen = 18;
  const thick = 3;

  return (
    <svg
      ref={rootRef}
      className="absolute inset-0 h-full w-full touch-none select-none"
      viewBox={`0 0 ${vw} ${vh}`}
      onPointerMove={onMove}
      onPointerUp={onUp}
      onPointerCancel={onUp}
      onDoubleClick={(e) => {
        if (e.target instanceof SVGElement && e.target.dataset.zone === "move") onCommit();
      }}
      role="application"
      aria-label="Vùng cắt ảnh"
    >
      <title>Cắt và xoay ảnh</title>
      {/* Nền ngoài khung: kéo để xoay */}
      <path
        d={`M0 0H${vw}V${vh}H0Z M${left} ${top}V${top + bh}H${left + bw}V${top}Z`}
        fillRule="evenodd"
        fill={dragKind ? "rgba(10,10,12,0.45)" : "rgba(10,10,12,0.68)"}
        style={{ cursor: ROTATE_CURSOR, transition: "fill 120ms" }}
        onPointerDown={onBackgroundDown}
      />

      {/* Trong khung: kéo để di chuyển, nhấp đúp để hoàn tất */}
      <rect
        x={left}
        y={top}
        width={bw}
        height={bh}
        fill="transparent"
        style={{ cursor: dragKind === "move" ? "grabbing" : "move" }}
        onPointerDown={(e) => {
          const p = toFrame(e.clientX, e.clientY);
          start(e, { kind: "move", box, x: p.x, y: p.y });
        }}
        data-zone="move"
      />

      {/* Lưới hướng dẫn */}
      <g pointerEvents="none" stroke="#fff" strokeWidth={1} opacity={guideOpacity}>
        {lines.map(([x1, y1, x2, y2]) => (
          <line
            key={`${x1}-${y1}-${x2}-${y2}`}
            x1={left + x1 * bw}
            y1={top + y1 * bh}
            x2={left + x2 * bw}
            y2={top + y2 * bh}
            vectorEffect="non-scaling-stroke"
            style={{ filter: "drop-shadow(0 0 1px rgba(0,0,0,0.6))" }}
          />
        ))}
      </g>

      {/* Viền khung */}
      <rect
        x={left + 0.5}
        y={top + 0.5}
        width={Math.max(0, bw - 1)}
        height={Math.max(0, bh - 1)}
        fill="none"
        stroke="rgba(0,0,0,0.55)"
        strokeWidth={3}
        pointerEvents="none"
      />
      <rect
        x={left + 0.5}
        y={top + 0.5}
        width={Math.max(0, bw - 1)}
        height={Math.max(0, bh - 1)}
        fill="none"
        stroke="rgba(255,255,255,0.95)"
        strokeWidth={1}
        pointerEvents="none"
      />

      {/* Tay nắm: góc hình chữ L, cạnh là thanh ngắn; vùng bắt chuột rộng hơn phần vẽ */}
      {HANDLES.map(({ h, cursor }) => {
        const x = left + ((h.hx + 1) / 2) * bw;
        const y = top + ((h.hy + 1) / 2) * bh;
        const corner = h.hx !== 0 && h.hy !== 0;
        const path = corner
          ? `M${x - h.hx * handleLen} ${y}H${x}V${y - h.hy * handleLen}`
          : h.hx === 0
            ? `M${x - handleLen / 2} ${y}H${x + handleLen / 2}`
            : `M${x} ${y - handleLen / 2}V${y + handleLen / 2}`;
        // Đẩy nét vào trong khung để không che mép ảnh.
        const inset = `translate(${-h.hx * (thick / 2)} ${-h.hy * (thick / 2)})`;
        return (
          <g key={`${h.hx},${h.hy}`}>
            <path
              d={path}
              transform={inset}
              fill="none"
              stroke="rgba(0,0,0,0.5)"
              strokeWidth={thick + 2}
              strokeLinecap="square"
              pointerEvents="none"
            />
            <path
              d={path}
              transform={inset}
              fill="none"
              stroke="#fff"
              strokeWidth={thick}
              strokeLinecap="square"
              pointerEvents="none"
            />
            <rect
              x={x - 11}
              y={y - 11}
              width={22}
              height={22}
              fill="transparent"
              style={{ cursor }}
              onPointerDown={(e) => start(e, { kind: "resize", box, handle: h })}
            />
          </g>
        );
      })}

      {/* Nhãn kích thước / góc trong lúc kéo */}
      {readout && (
        <g pointerEvents="none">
          <rect
            x={left + bw / 2 - 52}
            y={Math.max(4, top - 30)}
            width={104}
            height={22}
            rx={11}
            fill="rgba(0,0,0,0.72)"
          />
          <text
            x={left + bw / 2}
            y={Math.max(4, top - 30) + 15}
            textAnchor="middle"
            fill="#f5f5f5"
            fontSize={11}
            fontFamily="ui-monospace, SFMono-Regular, Menlo, monospace"
          >
            {readout}
          </text>
        </g>
      )}
    </svg>
  );
}
