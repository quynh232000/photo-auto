/**
 * @module modules/develop/hooks/use-waist-line
 * Kẻ và kéo đường eo của công cụ Bóp eo: kéo trên ảnh để kẻ đường mới, kéo hai đầu để chỉnh mép, kéo thân đường để
 * dời. Recipe chỉ đổi khi nhả chuột, nên AI không chạy giữa chừng.
 */
import type { CropRect } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useEffect, useMemo, useRef, useState } from "react";
import type { Size } from "../lib/crop-geometry";
import { type Point, viewTransform } from "../lib/retouch-geometry";
import {
  DEFAULT_AMOUNT,
  DEFAULT_REACH,
  type Line,
  lengthOf,
  MIN_LINE,
  moveLine,
  toStored,
} from "../lib/waist-geometry";
import { useDevelopStore } from "../store/develop.store";

/** Phần của đường eo đang được kéo. */
export type LinePart = "from" | "to" | "whole";

/** Đường đang kẻ hoặc đang kéo. */
export interface DraftLine {
  /** Lần bóp eo đang sửa; `null` = đường mới. */
  id: string | null;
  /** Vị trí hiện tại (px ảnh làm việc). */
  line: Line;
}

/** Tham số của {@link useWaistLine}. */
export interface WaistLineOptions {
  /** Công cụ đang mở và ảnh đang hiện vẽ lên được. */
  active: boolean;
  /** Ảnh đang chỉnh; đổi ảnh thì bỏ đường đang kẻ. */
  photoId: number | null;
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Tỉ lệ hiển thị (px màn hình trên mỗi px ảnh làm việc). */
  scale: number;
}

/** Thao tác kéo đang diễn ra. */
interface Drag {
  id: string | null;
  part: LinePart;
  start: Point;
  line: Line;
}

const clamp = (v: number, max: number) => Math.min(max, Math.max(0, v));

/** Đường eo đang kẻ và các hàm xử lý con trỏ; `stage` là lớp phủ khít khung ảnh. */
export function useWaistLine({ active, photoId, size, crop, content, scale }: WaistLineOptions) {
  const drag = useRef<Drag | null>(null);
  const [draft, setDraft] = useState<DraftLine | null>(null);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);

  const pointAt = (e: PointerEvent<HTMLElement>): Point => {
    const box = e.currentTarget.getBoundingClientRect();
    const [x, y] = view.toImage([
      ((e.clientX - box.left) / box.width) * content.width,
      ((e.clientY - box.top) / box.height) * content.height,
    ]);
    return [clamp(x, size.width), clamp(y, size.height)];
  };
  const cancel = () => {
    const had = drag.current !== null;
    drag.current = null;
    setDraft(null);
    return had;
  };

  // Đóng công cụ hoặc sang ảnh khác: bỏ đường đang kẻ.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `photoId` đổi là lúc phải bỏ đường cũ
  useEffect(() => {
    if (!active) return;
    return () => {
      drag.current = null;
      setDraft(null);
    };
  }, [active, photoId]);

  return {
    /** Đường đang kẻ hoặc đang kéo, `null` khi không kéo gì. */
    draft,
    /** Bỏ thao tác đang dở. Trả `false` khi không có gì để bỏ. */
    cancel,
    /** Như `cancel`, cho `Ctrl+Z`. */
    stepBack: cancel,
    /** Đường chỉ được nhận khi nhả chuột, nên không có gì để nhận ở đây. */
    commit: () => false,
    /**
     * Bắt đầu kéo; gọi từ `onPointerDown` của lớp phủ.
     * @param grabbed phần của đường đang có mà con trỏ chạm vào, `null` = kẻ đường mới
     */
    begin: (
      e: PointerEvent<HTMLElement>,
      grabbed: { id: string; part: LinePart; line: Line } | null,
    ) => {
      if (e.button !== 0) return;
      // Không để khung cuộn bên ngoài bắt đầu kéo ảnh.
      e.stopPropagation();
      e.currentTarget.setPointerCapture(e.pointerId);
      const start = pointAt(e);
      drag.current = grabbed
        ? { ...grabbed, start }
        : { id: null, part: "to", start, line: { from: start, to: start } };
      if (!grabbed) useDevelopStore.getState().selectRetouch(null);
      setDraft({ id: drag.current.id, line: drag.current.line });
    },
    /** Kéo tiếp. */
    move: (e: PointerEvent<HTMLElement>) => {
      const now = drag.current;
      if (!now) return;
      const p = pointAt(e);
      const { line, start, part } = now;
      setDraft({
        id: now.id,
        line:
          part === "whole"
            ? moveLine(line, p[0] - start[0], p[1] - start[1], size)
            : { ...line, [part]: p },
      });
    },
    /** Nhả chuột: ghi đường vào recipe. Đường quá ngắn thì bỏ. */
    end: () => {
      const now = drag.current;
      const line = draft?.line;
      cancel();
      if (!now || !line || lengthOf(line) * scale < MIN_LINE) return;
      const { addRetouch, updateWaist } = useDevelopStore.getState();
      const place = toStored(line, size);
      if (now.id === null) {
        addRetouch({
          kind: "waist",
          id: crypto.randomUUID().slice(0, 8),
          ...place,
          reach: DEFAULT_REACH,
          amount: DEFAULT_AMOUNT,
        });
      } else if (line !== now.line) updateWaist(now.id, place, "Chỉnh đường eo", true);
    },
  };
}

/** Kết quả của {@link useWaistLine}. */
export type WaistLine = ReturnType<typeof useWaistLine>;
