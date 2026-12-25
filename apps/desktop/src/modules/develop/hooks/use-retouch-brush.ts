/**
 * @module modules/develop/hooks/use-retouch-brush
 * Cọ của công cụ Xoá vật thể. Tô xong một nét thì vật bị xoá ngay khi nhả chuột; giữ `Shift` thì gom nhiều nét, nhả
 * `Shift` mới xoá. Khoanh một vòng kín quanh vật thì cả phần bên trong được chọn.
 *
 * Nét đang vẽ ghi thẳng vào DOM (`liveRef`), không qua React, để cọ theo kịp tay trên ảnh lớn.
 */
import type { BrushStroke, CropRect } from "@photo-auto/gl-pipeline";
import {
  type PointerEvent,
  type RefObject,
  useCallback,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
} from "react";
import type { Size } from "../lib/crop-geometry";
import {
  extendStroke,
  isLoop,
  type Point,
  pathOf,
  toStroke,
  viewTransform,
} from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";

/** Tham số của {@link useRetouchBrush}. */
export interface RetouchBrushOptions {
  /** Công cụ đang mở và ảnh đang hiện vẽ lên được. */
  active: boolean;
  /** Ảnh đang chỉnh; đổi ảnh thì bỏ các nét chưa xoá. */
  photoId: number | null;
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
}

/** Cọ của công cụ Xoá vật thể. */
export interface RetouchBrush {
  /** Đường SVG của nét đang vẽ. */
  liveRef: RefObject<SVGPathElement | null>;
  /** Đang tô. */
  drawing: boolean;
  /** Các nét đã tô khi giữ `Shift`, chờ xoá cùng một lượt. */
  pending: readonly BrushStroke[];
  /** Bỏ nét đang vẽ, hoặc nét chờ gần nhất. Trả `false` khi không có gì để bỏ. */
  stepBack: () => boolean;
  /** Bỏ mọi nét chưa xoá. Trả `false` khi không có nét nào. */
  cancel: () => boolean;
  /** Xoá các vật dưới những nét đang chờ. Trả `false` khi không có nét nào. */
  commit: () => boolean;
  /** Gắn vào lớp phủ khít khung ảnh. */
  handlers: {
    onPointerDown: (e: PointerEvent<HTMLElement>) => void;
    onPointerMove: (e: PointerEvent<HTMLElement>) => void;
    onPointerUp: (e: PointerEvent<HTMLElement>) => void;
    onPointerCancel: () => void;
  };
}

/** Nét đang vẽ. */
interface Live {
  points: Point[];
  /** Bán kính cọ, theo tỉ lệ cạnh dài và px ảnh làm việc. */
  radius: number;
  px: number;
}

const NONE: readonly BrushStroke[] = [];
const clamp = (v: number, max: number) => Math.min(max, Math.max(0, v));

/** Cọ xoá vật thể trên phần ảnh đang hiện. */
export function useRetouchBrush({
  active,
  photoId,
  size,
  crop,
  content,
}: RetouchBrushOptions): RetouchBrush {
  const liveRef = useRef<SVGPathElement>(null);
  const live = useRef<Live | null>(null);
  const [drawing, setDrawing] = useState(false);
  const [pending, setPending] = useState(NONE);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);

  const paint = () => {
    const path = liveRef.current;
    if (!path) return;
    const stroke = live.current;
    const loop = stroke !== null && isLoop(stroke.points, stroke.px);
    path.setAttribute("d", stroke ? pathOf(stroke.points, loop) : "");
    path.setAttribute("fill", loop ? "currentColor" : "none");
    path.setAttribute("stroke-width", String(2 * (stroke?.px ?? 0)));
  };
  const drop = () => {
    live.current = null;
    setDrawing(false);
    paint();
  };

  /** Điểm ảnh dưới con trỏ, không ra ngoài ảnh. */
  const pointAt = (e: { clientX: number; clientY: number }, stage: HTMLElement): Point => {
    const box = stage.getBoundingClientRect();
    const [x, y] = view.toImage([
      ((e.clientX - box.left) / box.width) * content.width,
      ((e.clientY - box.top) / box.height) * content.height,
    ]);
    return [clamp(x, size.width), clamp(y, size.height)];
  };

  const erase = (strokes: readonly BrushStroke[]) => {
    setPending(NONE);
    useDevelopStore.getState().addRetouch({
      kind: "inpaint",
      id: crypto.randomUUID().slice(0, 8),
      strokes: [...strokes],
      variant: 0,
    });
  };

  const commit = () => {
    if (live.current || pending.length === 0) return false;
    erase(pending);
    return true;
  };
  const cancel = () => {
    const had = live.current !== null || pending.length > 0;
    drop();
    setPending(NONE);
    return had;
  };
  const stepBack = () => {
    if (live.current) drop();
    else if (pending.length > 0) setPending(pending.slice(0, -1));
    else return false;
    return true;
  };

  // Nhả Shift, hoặc rời cửa sổ trong lúc giữ Shift: xoá những gì đã tô.
  const onRelease = useEffectEvent(() => {
    commit();
  });
  // Đóng công cụ hoặc sang ảnh khác: bỏ những nét chưa xoá.
  const reset = useCallback(() => {
    live.current = null;
    setDrawing(false);
    setPending(NONE);
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `photoId` đổi là lúc phải bỏ nét cũ
  useEffect(() => {
    if (!active) return;
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.key === "Shift") onRelease();
    };
    const onBlur = () => onRelease();
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
      reset();
    };
  }, [active, photoId, reset]);

  return {
    liveRef,
    drawing,
    pending,
    stepBack,
    cancel,
    commit,
    handlers: {
      onPointerDown: (e) => {
        if (e.button !== 0) return;
        const { brushRadius: radius, selectRetouch } = useDevelopStore.getState();
        // Không để khung cuộn bên ngoài bắt đầu kéo ảnh.
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        const px = radius * Math.max(size.width, size.height);
        live.current = { points: [pointAt(e, e.currentTarget)], radius, px };
        selectRetouch(null);
        setDrawing(true);
        paint();
      },
      onPointerMove: (e) => {
        const stroke = live.current;
        if (!stroke) return;
        const stage = e.currentTarget;
        // Chuột nhanh gửi nhiều điểm trong một khung hình: lấy đủ để đường cong không bị gãy.
        const events = e.nativeEvent.getCoalescedEvents();
        for (const event of events.length > 0 ? events : [e.nativeEvent]) {
          extendStroke(stroke.points, pointAt(event, stage), stroke.px);
        }
        paint();
      },
      onPointerUp: (e) => {
        const stroke = live.current;
        if (!stroke) return;
        drop();
        const strokes = [...pending, toStroke(stroke.points, stroke.radius, size)];
        if (e.shiftKey) setPending(strokes);
        else erase(strokes);
      },
      onPointerCancel: drop,
    },
  };
}
