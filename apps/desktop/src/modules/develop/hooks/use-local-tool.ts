/**
 * @module modules/develop/hooks/use-local-tool
 * Thao tác con trỏ của công cụ Chỉnh từng vùng: tô cọ thêm hoặc bớt khỏi vùng đang chọn, và kéo tay nắm của dải chuyển,
 * vùng tròn.
 *
 * Nét đang tô ghi thẳng vào DOM (`liveRef`), tới khi nhả chuột mới vào recipe. Kéo hình thì recipe đổi theo ngay, cả lần
 * kéo là một mốc Undo.
 */
import type { CropRect, LocalArea, LocalShape } from "@photo-auto/gl-pipeline";
import { type PointerEvent, type RefObject, useEffect, useMemo, useRef, useState } from "react";
import type { Size } from "../lib/crop-geometry";
import { dragShape, type ShapePart } from "../lib/local-geometry";
import { extendStroke, type Point, pathOf, toStroke, viewTransform } from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";

/** Tham số của {@link useLocalTool}. */
export interface LocalToolOptions {
  /** Công cụ đang mở và ảnh đang hiện vẽ lên được. */
  active: boolean;
  /** Ảnh đang chỉnh; đổi ảnh thì bỏ thao tác đang dở. */
  photoId: number | null;
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Vùng đang chọn, `null` = không có. */
  area: LocalArea | null;
}

/** Nét đang tô. */
interface Live {
  areaId: string;
  points: Point[];
  erase: boolean;
  /** Bán kính cọ, theo tỉ lệ cạnh dài và px ảnh làm việc. */
  radius: number;
  px: number;
}

/** Hình đang kéo. */
interface Drag {
  areaId: string;
  part: ShapePart;
  shape: LocalShape;
  start: Point;
  moved: boolean;
}

/** Thao tác con trỏ trên phần ảnh đang hiện; `stageRef` gắn vào lớp phủ khít khung ảnh. */
export function useLocalTool({ active, photoId, size, crop, content, area }: LocalToolOptions) {
  const stageRef = useRef<HTMLDivElement>(null);
  const liveRef: RefObject<SVGPathElement | null> = useRef(null);
  const live = useRef<Live | null>(null);
  const drag = useRef<Drag | null>(null);
  const [drawing, setDrawing] = useState<"add" | "erase" | null>(null);
  const [dragging, setDragging] = useState(false);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);

  /** Điểm ảnh dưới con trỏ; có thể nằm ngoài ảnh. */
  const pointAt = (e: { clientX: number; clientY: number }): Point => {
    const box = stageRef.current?.getBoundingClientRect();
    if (!box) return [0, 0];
    return view.toImage([
      ((e.clientX - box.left) / box.width) * content.width,
      ((e.clientY - box.top) / box.height) * content.height,
    ]);
  };
  const paint = () => {
    const path = liveRef.current;
    path?.setAttribute("d", live.current ? pathOf(live.current.points, false) : "");
    path?.setAttribute("stroke-width", String(2 * (live.current?.px ?? 0)));
  };
  /** Bỏ nét đang tô, hoặc trả hình đang kéo về chỗ cũ. Trả `false` khi không có gì để bỏ. */
  const stepBack = () => {
    const { current: pulled } = drag;
    const had = live.current !== null || pulled !== null;
    live.current = null;
    drag.current = null;
    setDrawing(null);
    setDragging(false);
    paint();
    if (pulled?.moved) useDevelopStore.getState().undo();
    return had;
  };

  // Đóng công cụ hoặc sang ảnh khác: bỏ thao tác đang dở.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `photoId` đổi là lúc phải bỏ
  useEffect(() => {
    if (!active) return;
    return () => {
      live.current = null;
      drag.current = null;
      setDrawing(null);
      setDragging(false);
    };
  }, [active, photoId]);

  const begin = (e: PointerEvent<HTMLElement>) => {
    // Không để khung cuộn bên ngoài bắt đầu kéo ảnh.
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
  };

  return {
    stageRef,
    liveRef,
    /** Đang tô thêm hay bớt đi, `null` = không tô. */
    drawing,
    /** Đang kéo hình. */
    dragging,
    stepBack,
    /** `Esc`: bỏ thao tác đang dở, hoặc buông cọ. Trả `false` khi không có gì để bỏ. */
    cancel: () => {
      if (stepBack()) return true;
      const { localBrush, setLocalBrush } = useDevelopStore.getState();
      if (localBrush === null) return false;
      setLocalBrush(null);
      return true;
    },
    /** Nét được nhận ngay khi nhả chuột, nên không có gì để nhận ở đây. */
    commit: () => false,
    /** Cọ: gắn vào lớp phủ khi đang cầm cọ. */
    brush: {
      onPointerDown: (e: PointerEvent<HTMLElement>) => {
        const { localBrush, localRadius: radius } = useDevelopStore.getState();
        if (e.button !== 0 || !area || localBrush === null) return;
        begin(e);
        const erase = (localBrush === "erase") !== e.altKey;
        const px = radius * Math.max(size.width, size.height);
        live.current = { areaId: area.id, points: [pointAt(e)], erase, radius, px };
        setDrawing(erase ? "erase" : "add");
        paint();
      },
      onPointerMove: (e: PointerEvent<HTMLElement>) => {
        const stroke = live.current;
        if (!stroke) return;
        // Chuột nhanh gửi nhiều điểm trong một khung hình: lấy đủ để đường cong không bị gãy.
        const events = e.nativeEvent.getCoalescedEvents();
        for (const event of events.length > 0 ? events : [e.nativeEvent]) {
          extendStroke(stroke.points, pointAt(event), stroke.px);
        }
        paint();
      },
      onPointerUp: () => {
        const stroke = live.current;
        if (!stroke) return;
        stepBack();
        const { radius, points } = toStroke(stroke.points, stroke.radius, size);
        const { addLocalStroke } = useDevelopStore.getState();
        addLocalStroke(stroke.areaId, { erase: stroke.erase, radius, points });
      },
      onPointerCancel: () => void stepBack(),
    },
    /** Tay nắm `part` của hình đang chọn. */
    handle: (part: ShapePart) => ({
      onPointerDown: (e: PointerEvent<HTMLElement>) => {
        if (e.button !== 0 || !area) return;
        begin(e);
        drag.current = {
          areaId: area.id,
          part,
          shape: area.shape,
          start: pointAt(e),
          moved: false,
        };
        setDragging(true);
      },
      onPointerMove: (e: PointerEvent<HTMLElement>) => {
        const now = drag.current;
        if (!now) return;
        const shape = dragShape(now.shape, now.part, now.start, pointAt(e), size, e.shiftKey);
        const { updateLocal } = useDevelopStore.getState();
        updateLocal(now.areaId, { shape }, "Dời vùng chỉnh", !now.moved);
        now.moved = true;
      },
      onPointerUp: () => {
        drag.current = null;
        setDragging(false);
      },
      onPointerCancel: () => void stepBack(),
    }),
  };
}

/** Kết quả của {@link useLocalTool}. */
export type LocalTool = ReturnType<typeof useLocalTool>;
