/**
 * @module modules/develop/hooks/use-zoom
 * Phóng to và di chuyển trong vùng xem của Develop: "Vừa khung" hoặc tỉ lệ cố định theo điểm ảnh làm việc
 * (12,5–800%). Nhấp đúp hoặc `Z` để đổi Vừa khung ↔ 100%, `Ctrl` + lăn chuột để phóng quanh con trỏ, kéo để di
 * chuyển.
 *
 * Mức phóng và chỗ đang xem giữ nguyên khi chuyển ảnh, để so độ nét của cùng một chỗ giữa hai tấm chụp liền nhau.
 */
import {
  type PointerEvent,
  type RefObject,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { Size } from "../lib/crop-geometry";

/** Các mức phóng cố định. */
const ZOOM_STEPS = [0.125, 0.25, 1 / 3, 0.5, 2 / 3, 1, 2, 3, 4, 8] as const;
/** Khoảng đệm quanh ảnh khi Vừa khung (px CSS, cả hai phía). */
const FIT_PAD = 32;
/** Vừa khung phóng tối đa tới mức này: ảnh nhỏ không bị kéo to, trừ khi đang cắt. */
const MAX_FIT = { view: 1, crop: 4 } as const;

/** `"fit"` = vừa khung, số = tỉ lệ theo điểm ảnh làm việc. */
export type Zoom = "fit" | number;

/** Một điểm trên ảnh, theo tỉ lệ 0..1. */
interface ImagePoint {
  fx: number;
  fy: number;
}

/** Điểm ảnh cần nằm tại toạ độ `ox`, `oy` của vùng xem (px CSS); không có thì nằm giữa. */
interface ZoomAnchor extends ImagePoint {
  ox?: number;
  oy?: number;
}

/** Tham số của {@link useZoom}. */
export interface ZoomOptions {
  /** Khung cuộn chứa ảnh. */
  viewportRef: RefObject<HTMLDivElement | null>;
  /** Khung vừa khít ảnh. */
  stageRef: RefObject<HTMLDivElement | null>;
  /** Kích thước để tính Vừa khung (px ảnh làm việc). */
  fit: Size;
  /** Kích thước phần ảnh đang hiện (px ảnh làm việc). */
  content: Size;
  /** Đang mở công cụ Cắt: luôn Vừa khung, xong thì về mức phóng cũ. */
  cropping: boolean;
}

/** Kích thước bên trong của một phần tử (px CSS), cập nhật khi nó đổi cỡ. */
function useInnerSize(ref: RefObject<HTMLElement | null>): Size {
  const [size, setSize] = useState<Size>({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const read = () => setSize({ width: el.clientWidth, height: el.clientHeight });
    read();
    const observer = new ResizeObserver(read);
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref]);
  return size;
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** Trạng thái phóng to, kích thước ảnh trên màn hình và các hàm điều khiển. */
export function useZoom({ viewportRef, stageRef, fit, content, cropping }: ZoomOptions) {
  const viewport = useInnerSize(viewportRef);
  const [chosen, setChosen] = useState<Zoom>("fit");
  const [panning, setPanning] = useState(false);
  /** Điểm neo của lần đổi mức phóng vừa bấm. */
  const anchorRef = useRef<ZoomAnchor | null>(null);
  /** Chỗ đang xem ở lần phóng to gần nhất. */
  const centerRef = useRef<ImagePoint>({ fx: 0.5, fy: 0.5 });
  const panRef = useRef<{ x: number; y: number; left: number; top: number } | null>(null);

  const zoom: Zoom = cropping ? "fit" : chosen;
  const fitScale = Math.max(
    0.01,
    Math.min(
      cropping ? MAX_FIT.crop : MAX_FIT.view,
      (viewport.width - FIT_PAD) / Math.max(1, fit.width),
      (viewport.height - FIT_PAD) / Math.max(1, fit.height),
    ),
  );
  const scale = zoom === "fit" ? fitScale : zoom;
  const width = Math.round(content.width * scale);
  const height = Math.round(content.height * scale);

  // Đổi mức phóng thì đưa điểm neo về đúng chỗ; chuyển ảnh khác cỡ thì giữ chỗ đang xem.
  // biome-ignore lint/correctness/useExhaustiveDependencies: width và height là kích thước ảnh vừa được dựng
  useLayoutEffect(() => {
    const vp = viewportRef.current;
    const stage = stageRef.current;
    if (!vp || !stage || zoom === "fit") return;
    const { fx, fy, ox, oy }: ZoomAnchor = anchorRef.current ?? centerRef.current;
    anchorRef.current = null;
    vp.scrollLeft = stage.offsetLeft + fx * stage.offsetWidth - (ox ?? vp.clientWidth / 2);
    vp.scrollTop = stage.offsetTop + fy * stage.offsetHeight - (oy ?? vp.clientHeight / 2);
  }, [zoom, width, height]);

  /** Mức kế tiếp theo hướng `dir`; về "fit" khi nhỏ hơn mức vừa khung, `null` khi hết mức. */
  const nextZoom = (dir: 1 | -1): Zoom | null => {
    const next =
      dir > 0
        ? ZOOM_STEPS.find((s) => s > scale + 1e-3)
        : ZOOM_STEPS.filter((s) => s < scale - 1e-3).at(-1);
    if (next === undefined) return null;
    return dir < 0 && next <= fitScale ? "fit" : next;
  };

  const zoomTo = (next: Zoom | null, anchor?: ZoomAnchor) => {
    if (cropping || next === null) return;
    anchorRef.current = anchor ?? null;
    setChosen(next);
  };

  // Gắn tay thay vì qua `onWheel`: listener của React là thụ động, không chặn được trang tự phóng to.
  const onWheel = useEffectEvent((e: WheelEvent) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    const stage = stageRef.current?.getBoundingClientRect();
    const vp = viewportRef.current?.getBoundingClientRect();
    if (!stage || !vp || e.deltaY === 0) return;
    zoomTo(nextZoom(e.deltaY < 0 ? 1 : -1), {
      fx: clamp01((e.clientX - stage.left) / stage.width),
      fy: clamp01((e.clientY - stage.top) / stage.height),
      ox: e.clientX - vp.left,
      oy: e.clientY - vp.top,
    });
  });
  useEffect(() => {
    const vp = viewportRef.current;
    if (!vp) return;
    const listener = (e: WheelEvent) => onWheel(e);
    vp.addEventListener("wheel", listener, { passive: false });
    return () => vp.removeEventListener("wheel", listener);
  }, [viewportRef]);

  const endPan = () => {
    panRef.current = null;
    setPanning(false);
  };

  return {
    /** Mức phóng đang dùng. */
    zoom,
    /** Tỉ lệ thật trên màn hình (px CSS trên mỗi px ảnh làm việc). */
    scale,
    /** Bề rộng ảnh trên màn hình (px CSS). */
    width,
    /** Chiều cao ảnh trên màn hình (px CSS). */
    height,
    /** Đang kéo để di chuyển. */
    panning,
    /** Về Vừa khung. */
    toFit: () => zoomTo("fit"),
    /** Tới 100% điểm ảnh làm việc. */
    toActual: () => zoomTo(1),
    /** Phóng to (`1`) hoặc thu nhỏ (`-1`) một mức. */
    step: (dir: 1 | -1) => zoomTo(nextZoom(dir)),
    /** Đổi Vừa khung ↔ 100%. `at`: điểm trên ảnh cần đưa ra giữa; thiếu thì về chỗ xem lần trước. */
    toggle: (at?: ImagePoint) => zoomTo(zoom === "fit" ? 1 : "fit", at),
    /** Gắn vào khung cuộn. */
    viewportProps: {
      onScroll: () => {
        const vp = viewportRef.current;
        const stage = stageRef.current;
        if (!vp || !stage || zoom === "fit") return;
        centerRef.current = {
          fx: clamp01((vp.scrollLeft + vp.clientWidth / 2 - stage.offsetLeft) / stage.offsetWidth),
          fy: clamp01((vp.scrollTop + vp.clientHeight / 2 - stage.offsetTop) / stage.offsetHeight),
        };
      },
      onPointerDown: (e: PointerEvent<HTMLDivElement>) => {
        const vp = viewportRef.current;
        if (!vp || zoom === "fit" || e.button !== 0) return;
        panRef.current = { x: e.clientX, y: e.clientY, left: vp.scrollLeft, top: vp.scrollTop };
        e.currentTarget.setPointerCapture(e.pointerId);
        setPanning(true);
      },
      onPointerMove: (e: PointerEvent<HTMLDivElement>) => {
        const vp = viewportRef.current;
        const start = panRef.current;
        if (!vp || !start) return;
        vp.scrollLeft = start.left - (e.clientX - start.x);
        vp.scrollTop = start.top - (e.clientY - start.y);
      },
      onPointerUp: endPan,
      onPointerCancel: endPan,
    },
  };
}

/** Kiểu trả về của {@link useZoom}. */
export type ZoomControl = ReturnType<typeof useZoom>;
