/**
 * @module modules/develop/components/view-bar
 * Thanh dưới vùng xem của Develop: so sánh Trước/Sau bên trái, mức phóng ở giữa, tình trạng mở ảnh và kích thước
 * ảnh bên phải. Khi mở công cụ Cắt thì chỉ còn gợi ý phím, vì lúc đó ảnh luôn vừa khung; công cụ Xoá vật thể vẫn
 * phóng to được nên chỉ thay phần so sánh bằng gợi ý phím.
 */
import type { ReactNode } from "react";
import { type Command, useKeyHints } from "@/core/hotkeys";
import { Kbd } from "@/core/ui";
import type { DrawTool } from "../hooks/use-retouch-keys";
import type { ZoomControl } from "../hooks/use-zoom";
import type { Size } from "../lib/crop-geometry";
import { CROP_COMMANDS, DEVELOP_COMMANDS, TOOL_COMMANDS } from "../lib/shortcuts";

/** Thuộc tính của {@link ViewBar}. */
export interface ViewBarProps {
  /** Mức phóng và các hàm điều khiển. */
  zoom: ZoomControl;
  /** Đang mở công cụ Cắt. */
  cropping: boolean;
  /** Công cụ vẽ lên ảnh đang mở, không kể Cắt. */
  tool: DrawTool | null;
  /** Đang hiện JPEG của máy trong lúc file gốc chưa giải mã xong. */
  opening: boolean;
  /** Kích thước ảnh khi xuất đủ cỡ (px); `null` khi chưa có ảnh. */
  output: Size | null;
  /** Ảnh đã được cắt. */
  cropped: boolean;
  /** Đang xem ảnh trước khi chỉnh. */
  before: boolean;
  /** Bật hoặc tắt xem ảnh trước khi chỉnh. */
  onToggleBefore: () => void;
  /** Đang mở thanh quét Trước/Sau. */
  split: boolean;
  /** Bật hoặc tắt thanh quét. */
  onToggleSplit: () => void;
  /** Thanh quét đang tự chạy. */
  sweeping: boolean;
  /** Cho thanh quét tự chạy hoặc dừng. */
  onToggleSweeping: () => void;
}

/** Thanh công cụ dưới vùng xem. */
export function ViewBar({
  zoom,
  cropping,
  tool,
  opening,
  output,
  cropped,
  before,
  onToggleBefore,
  split,
  onToggleSplit,
  sweeping,
  onToggleSweeping,
}: ViewBarProps) {
  const { hint } = useKeyHints();
  return (
    <div className="bg-panel flex h-8 shrink-0 items-center gap-2 border-t border-black/40 px-3 text-[12px]">
      <div className="flex min-w-0 flex-1 items-center gap-2 overflow-hidden">
        {cropping ? (
          <ToolHints title="Cắt & Xoay" keys={CROP_KEYS} />
        ) : tool === "waist" ? (
          <ToolHints title="Bóp eo" keys={WAIST_KEYS} />
        ) : tool === "local" ? (
          <ToolHints title="Chỉnh từng vùng" keys={LOCAL_KEYS} />
        ) : tool === "retouch" ? (
          <ToolHints title="Xoá vật thể" keys={RETOUCH_KEYS} />
        ) : (
          <>
            <BarButton
              active={before}
              onClick={onToggleBefore}
              title={hint("Xem toàn ảnh trước khi chỉnh", DEVELOP_COMMANDS.before)}
            >
              <BarIcon>
                <rect x="2" y="3" width="12" height="10" rx="1" />
                <path d="M8 3v10" />
                <path d="M8 3h5a1 1 0 011 1v8a1 1 0 01-1 1H8z" fill="currentColor" opacity="0.35" />
              </BarIcon>
              Trước / Sau
            </BarButton>
            <BarButton
              active={split}
              onClick={onToggleSplit}
              title={hint("Thanh quét so sánh Trước/Sau", DEVELOP_COMMANDS.split)}
            >
              <BarIcon>
                <path d="M8 1.5v13" />
                <path d="M5 6L3 8l2 2M11 6l2 2-2 2" />
              </BarIcon>
              Thanh quét
            </BarButton>
            {split ? (
              <BarButton
                active={sweeping}
                onClick={onToggleSweeping}
                title={sweeping ? "Dừng quét tự động" : "Tự động quét qua lại"}
                label="Tự động quét"
              >
                <BarIcon>
                  <path
                    d={sweeping ? "M4 3h3v10H4zM9 3h3v10H9z" : "M4 2.5v11l9-5.5z"}
                    fill="currentColor"
                    stroke="none"
                  />
                </BarIcon>
              </BarButton>
            ) : null}
          </>
        )}
      </div>

      <div className={cropping ? "hidden" : "flex items-center gap-0.5"}>
        <ZoomButton
          active={zoom.zoom === "fit"}
          onClick={zoom.toFit}
          title={hint("Vừa khung", DEVELOP_COMMANDS.zoom)}
        >
          Vừa
        </ZoomButton>
        <ZoomButton
          active={zoom.zoom === 1}
          onClick={zoom.toActual}
          title={hint("100% điểm ảnh làm việc", DEVELOP_COMMANDS.zoom)}
        >
          1:1
        </ZoomButton>
        <span className="mx-1 h-3.5 w-px bg-neutral-700/60" />
        <ZoomButton onClick={() => zoom.step(-1)} title="Thu nhỏ (Ctrl + lăn chuột)">
          −
        </ZoomButton>
        <span className="w-11 text-center text-neutral-400 tabular-nums">
          {output ? `${Math.round(zoom.scale * 100)}%` : ""}
        </span>
        <ZoomButton onClick={() => zoom.step(1)} title="Phóng to (Ctrl + lăn chuột)">
          +
        </ZoomButton>
      </div>

      <div className="flex min-w-0 flex-1 items-center justify-end gap-3 text-neutral-500 tabular-nums">
        {opening ? (
          <span
            role="status"
            title="Đang hiện JPEG của máy. Vẫn chỉnh được ngay trong lúc chờ."
            className="flex items-center gap-1.5 text-neutral-400"
          >
            <span className="bg-lamp-400 h-1.5 w-1.5 animate-pulse rounded-full" />
            Đang mở file gốc…
          </span>
        ) : null}
        {output && !cropping ? (
          <span className="truncate" title="Kích thước ảnh khi xuất đủ cỡ">
            {output.width} × {output.height} px{cropped ? ", đã cắt" : ""}
          </span>
        ) : null}
      </div>
    </div>
  );
}

/** Phím nhắc khi mở một công cụ: phím cố định, hoặc lệnh đổi phím được; kèm việc nó làm. */
type ToolHint = readonly [string | Command, string];

const CROP_KEYS: ReadonlyArray<ToolHint> = [
  ["Enter", "xong"],
  ["Esc", "huỷ"],
  [CROP_COMMANDS.swap, "đảo hướng"],
  [CROP_COMMANDS.guide, "lưới"],
];

const RETOUCH_KEYS: ReadonlyArray<ToolHint> = [
  ["Shift", "tô nhiều nét"],
  ["Enter", "xong"],
  ["Space", "kéo ảnh"],
];

const WAIST_KEYS: ReadonlyArray<ToolHint> = [
  ["Enter", "xong"],
  [TOOL_COMMANDS.remove, "bỏ đường đang chọn"],
  ["Space", "kéo ảnh"],
];

const LOCAL_KEYS: ReadonlyArray<ToolHint> = [
  ["Enter", "xong"],
  [TOOL_COMMANDS.marks, "tô đỏ vùng"],
  [TOOL_COMMANDS.remove, "bỏ vùng đang chọn"],
  ["Space", "kéo ảnh"],
];

/** Tên công cụ đang mở và các phím chính của nó; phím nào không đủ chỗ thì ẩn hẳn, không cắt cụt. */
function ToolHints({ title, keys }: { title: string; keys: ReadonlyArray<ToolHint> }) {
  const { keyOf } = useKeyHints();
  return (
    <span className="flex h-6 flex-wrap items-center gap-x-4 gap-y-2 overflow-hidden whitespace-nowrap text-neutral-400">
      <span className="bg-lamp-500/15 text-lamp-300 rounded px-2 py-0.5 font-medium">{title}</span>
      {keys.map(([source, label]) => {
        const key = typeof source === "string" ? source : keyOf(source);
        return key ? (
          <span key={label} className="flex items-center gap-1.5">
            <Kbd>{key}</Kbd> {label}
          </span>
        ) : null;
      })}
    </span>
  );
}

/** Nút bật/tắt có biểu tượng và chữ; chỉ có biểu tượng thì phải có `label` cho trình đọc màn hình. */
function BarButton({
  active,
  onClick,
  title,
  label,
  children,
}: {
  active: boolean;
  onClick: () => void;
  title: string;
  label?: string;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      aria-label={label}
      onClick={onClick}
      title={title}
      className={`flex items-center gap-1.5 rounded px-2 py-0.5 whitespace-nowrap transition-colors ${
        active
          ? "bg-lamp-500/15 text-lamp-300"
          : "text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
      }`}
    >
      {children}
    </button>
  );
}

/** Khung vẽ biểu tượng 16×16 nét mảnh. */
function BarIcon({ children }: { children: ReactNode }) {
  return (
    <svg
      className="h-3.5 w-3.5 shrink-0"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

/** Nút nhỏ ở cụm phóng to. */
function ZoomButton({
  active = false,
  onClick,
  title,
  children,
}: {
  active?: boolean;
  onClick: () => void;
  title: string;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={title}
      className={`min-w-6 rounded px-1.5 py-0.5 transition-colors ${
        active
          ? "bg-neutral-700/70 text-neutral-100"
          : "text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
      }`}
    >
      {children}
    </button>
  );
}
