/**
 * @module modules/develop/components/waist-overlay
 * Lớp phủ của công cụ Bóp eo, khít khung ảnh đang hiện: kéo từ mép eo này sang mép kia để kẻ, kéo hai đầu để chỉnh,
 * kéo thân đường để dời. Đưa chuột ra khỏi ảnh (vd. để kéo thanh trượt) thì mọi đường ẩn đi cho dễ xem kết quả.
 * {@link WaistActions} là các nút của đường đang chọn.
 */
import type { CropRect, RetouchOp, WaistOp } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useMemo, useRef, useState } from "react";
import { useKeyHints } from "@/core/hotkeys";
import type { LinePart, WaistLine } from "../hooks/use-waist-line";
import type { Size } from "../lib/crop-geometry";
import { type Point, viewTransform } from "../lib/retouch-geometry";
import { TOOL_COMMANDS } from "../lib/shortcuts";
import { type Line, lineOf, middleOf, outlineOf } from "../lib/waist-geometry";
import { useDevelopStore } from "../store/develop.store";
import { ActionButton, Pin } from "./retouch-overlay";

/** Thuộc tính của {@link WaistOverlay}. */
export interface WaistOverlayProps {
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Tỉ lệ hiển thị (px màn hình trên mỗi px ảnh làm việc). */
  scale: number;
  /** Các lần bóp eo của ảnh. */
  ops: readonly WaistOp[];
  /** Đường đang kẻ và thao tác con trỏ. */
  line: WaistLine;
  /** Đang giữ phím cách: kéo để di chuyển ảnh, không kẻ. */
  panning: boolean;
  /** Người dùng đã ẩn các đường. */
  hidden: boolean;
}

/** Con trỏ cách đường trong chừng này (px màn hình) là chạm vào nó. */
const GRAB = 12;

const distance = (a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1]);

/** Phần của đường nằm dưới con trỏ (cùng hệ toạ độ, `reach` là tầm chạm). */
function partAt(p: Point, { from, to }: Line, reach: number): LinePart | null {
  const [a, b] = [distance(p, from), distance(p, to)];
  if (Math.min(a, b) <= reach) return a < b ? "from" : "to";
  const [dx, dy] = [to[0] - from[0], to[1] - from[1]];
  const t = ((p[0] - from[0]) * dx + (p[1] - from[1]) * dy) / (dx * dx + dy * dy || 1);
  const near: Point = [from[0] + t * dx, from[1] + t * dy];
  return t > 0 && t < 1 && distance(p, near) <= reach ? "whole" : null;
}

/** Đã có kết quả của đường này trên hình, dù ở mức bóp khác. */
const placed = (op: WaistOp, shown: readonly RetouchOp[]) =>
  shown.some(
    (other) =>
      other.kind === "waist" &&
      other.id === op.id &&
      other.reach === op.reach &&
      [0, 1].every((i) => other.from[i] === op.from[i] && other.to[i] === op.to[i]),
  );

/** Lớp phủ kẻ và chọn đường eo. */
export function WaistOverlay({
  size,
  crop,
  content,
  scale,
  ops,
  line,
  panning,
  hidden,
}: WaistOverlayProps) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [inside, setInside] = useState(true);
  const [hovered, setHovered] = useState<string | null>(null);
  const [part, setPart] = useState<LinePart | null>(null);
  const selected = useDevelopStore((s) => s.retouchSelected);
  const status = useDevelopStore((s) => s.retouchStatus);
  const selectRetouch = useDevelopStore((s) => s.selectRetouch);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);

  const toView = ({ from, to }: Line): Line => ({ from: view.toView(from), to: view.toView(to) });
  const chosen = ops.find((op) => op.id === selected);
  const visible = (inside || line.draft !== null) && !hidden;

  /** Phần của đường đang chọn nằm dưới con trỏ. */
  const under = (e: PointerEvent<HTMLElement>): LinePart | null => {
    if (!chosen || hidden) return null;
    const box = e.currentTarget.getBoundingClientRect();
    const p: Point = [
      ((e.clientX - box.left) / box.width) * content.width,
      ((e.clientY - box.top) / box.height) * content.height,
    ];
    return partAt(p, toView(lineOf(chosen, size)), GRAB / scale);
  };

  const peeked = ops.find((op) => op.id === hovered);
  const drawn = line.draft
    ? { line: line.draft.line, reach: ops.find((op) => op.id === line.draft?.id)?.reach }
    : visible && chosen
      ? { line: lineOf(chosen, size), reach: chosen.reach }
      : visible && peeked
        ? { line: lineOf(peeked, size), reach: peeked.reach }
        : null;
  const working = status.error
    ? []
    : ops.filter((op) => op.amount > 0 && !placed(op, status.shown));
  const cursor = panning
    ? ""
    : line.draft?.id || part === "whole"
      ? "cursor-move"
      : part
        ? "cursor-grab"
        : "cursor-crosshair";

  return (
    <div
      ref={rootRef}
      data-waist-overlay
      className={`absolute inset-0 touch-none ${cursor}`}
      onPointerDown={
        panning
          ? undefined
          : (e) => {
              const grabbed = under(e);
              line.begin(
                e,
                chosen && grabbed
                  ? { id: chosen.id, part: grabbed, line: lineOf(chosen, size) }
                  : null,
              );
            }
      }
      onPointerMove={(e) => {
        if (line.draft) line.move(e);
        else setPart(under(e));
      }}
      onPointerUp={line.end}
      onPointerCancel={line.cancel}
      onPointerEnter={() => setInside(true)}
      onPointerLeave={() => {
        setInside(false);
        setHovered(null);
      }}
    >
      <svg
        className="pointer-events-none absolute inset-0 h-full w-full"
        viewBox={`0 0 ${content.width} ${content.height}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        {line.draft
          ? null
          : working.map((op) => (
              <path
                key={op.id}
                d={outlineOf(toView(lineOf(op, size)), op.reach)}
                className="stroke-lamp-300 animate-pulse"
                fill="none"
                strokeWidth={3}
                vectorEffect="non-scaling-stroke"
              />
            ))}
        {drawn ? <LineShape line={toView(drawn.line)} reach={drawn.reach} /> : null}
      </svg>
      {drawn
        ? [toView(drawn.line).from, toView(drawn.line).to].map(([x, y], i) => (
            <span
              // biome-ignore lint/suspicious/noArrayIndexKey: luôn đúng hai đầu, không đổi thứ tự
              key={i}
              className="bg-lamp-400 pointer-events-none absolute h-3 w-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_0_1px_rgba(0,0,0,0.5)]"
              style={{
                left: `${(100 * x) / content.width}%`,
                top: `${(100 * y) / content.height}%`,
              }}
            />
          ))
        : null}

      {visible && !line.draft
        ? ops.map((op, i) =>
            op.id === selected ? null : (
              <Pin
                key={op.id}
                label={`Đường eo ${i + 1}`}
                title="Bấm để chỉnh đường eo này"
                at={view.toView(middleOf(lineOf(op, size)))}
                content={content}
                active={false}
                onSelect={() => {
                  setHovered(null);
                  selectRetouch(op.id);
                }}
                onHover={(on) => setHovered(on ? op.id : null)}
              />
            ),
          )
        : null}
      <span role="status" className="sr-only">
        {working.length > 0 ? "Đang bóp eo" : ""}
      </span>
    </div>
  );
}

/** Đường eo và hai mép thân; viền tối bên dưới để thấy được trên nền sáng. */
function LineShape({ line, reach }: { line: Line; reach: number | undefined }) {
  const [a, b] = [line.from, line.to];
  const straight = `M${a[0]} ${a[1]}L${b[0]} ${b[1]}`;
  const sides = outlineOf(line, reach ?? 0.8);
  return (
    <g fill="none" strokeLinecap="round">
      <path
        d={straight + sides}
        stroke="#000"
        strokeOpacity={0.4}
        strokeWidth={3}
        vectorEffect="non-scaling-stroke"
      />
      <path
        d={sides}
        stroke="#fff"
        strokeOpacity={0.75}
        strokeWidth={1}
        strokeDasharray="4 4"
        vectorEffect="non-scaling-stroke"
      />
      <path d={straight} stroke="#fff" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
    </g>
  );
}

/** Các nút của đường đang chọn, đặt cố định dưới vùng xem; kèm lời nhắc khi mép người không rõ. */
export function WaistActions({ ops }: { ops: readonly WaistOp[] }) {
  const { hint } = useKeyHints();
  const selected = useDevelopStore((s) => s.retouchSelected);
  const unclear = useDevelopStore((s) => s.retouchStatus.unclear);
  const removeRetouch = useDevelopStore((s) => s.removeRetouch);
  const op = ops.find((op) => op.id === selected);
  if (!op) return null;
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-4">
      <div className="bg-bar/95 pointer-events-auto flex items-center rounded-lg p-1 shadow-[0_4px_16px_rgba(0,0,0,0.5)] transition-opacity duration-150 starting:opacity-0">
        {unclear.includes(op.id) ? (
          <span role="status" className="text-lamp-300 px-2 text-[12.5px]">
            Mép áo khó phân biệt với nền, nên phóng to xem kỹ
          </span>
        ) : null}
        <ActionButton
          icon="undo"
          title={hint("Trả eo về như cũ", TOOL_COMMANDS.remove)}
          onClick={() => removeRetouch(op.id)}
        >
          Bỏ bóp eo
        </ActionButton>
      </div>
    </div>
  );
}
