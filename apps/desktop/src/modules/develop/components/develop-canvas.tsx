/**
 * @module modules/develop/components/develop-canvas
 * Vùng xem ảnh của Develop: canvas WebGL2 hiển thị ảnh làm việc `RGBA16F` real-time qua
 * `@photo-auto/gl-pipeline`. Tự tải ảnh và mask Highlights/Shadows của nó từ `FrameServer`
 * (ADR-09), nạp lên texture `RGBA16F` + `RG32F`, vẽ lại mỗi khi `recipe`, `beforeMode`,
 * `creativeLut` hoặc công cụ Cắt thay đổi.
 *
 * Vùng cắt (`recipe.crop`): canvas có đúng kích thước vùng đã cắt (px ảnh làm việc), nên
 * zoom/Vừa khung/1:1 tính trên ảnh sau cắt. Khi mở công cụ Cắt (`R`), canvas vẽ toàn bộ ảnh đã
 * xoay (hình bao, `viewCrop`) và {@link CropOverlay} phủ lên trên; tỉ lệ Vừa khung tính theo
 * ảnh xoay bội 90° nên khi căn thẳng ảnh xoay tại chỗ, không co giãn.
 *
 * Xem: "Vừa khung" (mặc định) hoặc tỉ lệ cố định theo pixel ảnh làm việc (12,5–800%).
 * Nhấp đúp hoặc phím `Z` để chuyển Vừa khung ↔ 100% (giữ điểm đã nhấp ở giữa);
 * `Ctrl` + lăn chuột để phóng/thu quanh con trỏ; khi phóng to thì kéo chuột để di chuyển ảnh.
 *
 * So sánh Trước/Sau có hai kiểu:
 * - Toàn ảnh (`\`): cả canvas vẽ recipe gốc.
 * - Thanh quét (`Y`, {@link CompareSplit}): bên trái là ảnh "Trước", bên phải là ảnh đang chỉnh.
 *   Ảnh "Trước" được chụp **một lần mỗi ảnh và vùng cắt** ngay sau khi vẽ recipe gốc lên canvas
 *   (`drawImage` trong cùng tác vụ, nên không cần `preserveDrawingBuffer`), sau đó chỉ có ảnh
 *   "Sau" vẽ lại khi kéo thanh trượt: chi phí GPU khi chỉnh không đổi.
 *
 * Phím trong công cụ Cắt (bắt ở pha capture, chặn các phím tắt khác của màn): `Enter`/`R` xong,
 * `Esc` huỷ, `X` đảo dọc/ngang, `O` đổi lưới, mũi tên dịch khung 1 px màn hình (`Shift` ×10).
 */
import { cropOutputSize, defaultRecipe, FULL_CROP, GlColorPipeline } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  boxToCrop,
  cropToBox,
  moveBox,
  quarterOf,
  rotatedBounds,
  type Size,
  swapOrientation,
  viewCrop,
} from "../lib/crop-geometry";
import { useDevelopStore } from "../store/develop.store";
import type { FrameDescriptor } from "../types";
import { CompareSplit } from "./compare-split";
import { CropOverlay } from "./crop-overlay";

/** Thuộc tính của {@link DevelopCanvas}. */
export interface DevelopCanvasProps {
  /** Khung ảnh làm việc đang mở; `null` khi đang giải mã RAW. */
  frame: FrameDescriptor | null;
  /** Thông báo lỗi khi không chuẩn bị được khung ảnh. */
  frameError: string | null;
  /** Kích thước ảnh gốc cùng hướng (px), để hiện kích thước file xuất khi cắt. */
  sourceSize: Size | null;
}

const IDENTITY_RECIPE = defaultRecipe();

/** Mức zoom cố định (tỉ lệ theo pixel ảnh làm việc). */
const ZOOM_STEPS = [0.125, 0.25, 1 / 3, 0.5, 2 / 3, 1, 2, 3, 4, 8] as const;

/** Màu nền vùng xem (sRGB `#131313`, khớp token `canvas`), dùng cho phần ngoài ảnh khi xoay trong công cụ Cắt. */
const VIEW_BG: [number, number, number] = [0x13 / 255, 0x13 / 255, 0x13 / 255];

/** Khoảng đệm quanh ảnh khi Vừa khung (px CSS). */
const FIT_PAD = 32;

/** Tải một mảng byte từ `FrameServer`; ném lỗi khi máy chủ không trả 2xx. */
async function fetchArray(url: string): Promise<ArrayBuffer> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.arrayBuffer();
}

/** `"fit"` = vừa khung, số = tỉ lệ pixel. */
type Zoom = "fit" | number;

/**
 * Điểm neo khi đổi zoom: phần trăm vị trí trên ảnh (`fx`, `fy`) cần nằm tại toạ độ `ox`, `oy`
 * (px CSS tính từ góc trên-trái vùng xem); không có `ox`/`oy` thì đặt giữa vùng xem.
 */
interface ZoomAnchor {
  fx: number;
  fy: number;
  ox?: number;
  oy?: number;
}

/** Vùng xem ảnh WebGL2 kèm thanh Trước/Sau, zoom và công cụ Cắt. */
export function DevelopCanvas({ frame, frameError, sourceSize }: DevelopCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const viewportRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const pipelineRef = useRef<GlColorPipeline | null>(null);
  const loadedRef = useRef(false);
  const anchorRef = useRef<ZoomAnchor | null>(null);
  const panRef = useRef<{ x: number; y: number; left: number; top: number } | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [zoom, setZoom] = useState<Zoom>("fit");
  const [fitScale, setFitScale] = useState(1);
  const [panning, setPanning] = useState(false);
  const [split, setSplit] = useState(false);
  const [splitAuto, setSplitAuto] = useState(false);
  const beforeCanvasRef = useRef<HTMLCanvasElement>(null);
  /** Khoá (khung ảnh + vùng cắt) của ảnh "Trước" đã chụp, để chỉ chụp lại khi cần. */
  const snapshotKeyRef = useRef<string | null>(null);

  const recipe = useDevelopStore((s) => s.recipe);
  const beforeMode = useDevelopStore((s) => s.beforeMode);
  const creativeLut = useDevelopStore((s) => s.creativeLut);
  const toggleBeforeMode = useDevelopStore((s) => s.toggleBeforeMode);
  const cropMode = useDevelopStore((s) => s.cropMode);
  const cropAspect = useDevelopStore((s) => s.cropAspect);
  const cropGuide = useDevelopStore((s) => s.cropGuide);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const finishCrop = useDevelopStore((s) => s.finishCrop);

  const frameUrl = frame?.url ?? null;
  const frameW = frame?.width ?? 0;
  const frameH = frame?.height ?? 0;
  const mask = frame?.mask ?? null;
  const size: Size = { width: frameW, height: frameH };

  // Vùng đang vẽ: vùng đã cắt, hoặc toàn ảnh đã xoay khi đang mở công cụ Cắt.
  const workCrop = recipe.crop ?? FULL_CROP;
  const displayCrop = cropMode ? viewCrop(workCrop.angle, size) : recipe.crop;
  const display = cropOutputSize(displayCrop, frameW, frameH);
  // Kích thước dùng để tính Vừa khung.
  const fitBase = cropMode ? rotatedBounds(quarterOf(workCrop.angle) * 90, size) : display;
  const cropKey = JSON.stringify(recipe.crop);

  /** Áp vùng đang vẽ cho pipeline, chỉnh kích thước canvas, vẽ lại và cập nhật histogram. */
  const paint = () => {
    const pipeline = pipelineRef.current;
    const canvas = canvasRef.current;
    if (!pipeline || !canvas || !loadedRef.current) return;
    const st = useDevelopStore.getState();
    const dims = { width: frameW, height: frameH };
    const crop = st.cropMode ? viewCrop((st.recipe.crop ?? FULL_CROP).angle, dims) : st.recipe.crop;
    pipeline.setCrop(crop);
    const out = cropOutputSize(crop, frameW, frameH);
    if (canvas.width !== out.width || canvas.height !== out.height) {
      canvas.width = out.width;
      canvas.height = out.height;
    }
    const active = st.beforeMode ? IDENTITY_RECIPE : st.recipe;
    pipeline.render(active);
    st.setHistogram(pipeline.computeHistogram(active));
  };

  /**
   * Chụp ảnh "Trước" (recipe gốc, cùng vùng cắt) sang canvas 2D của thanh quét, rồi vẽ lại
   * recipe đang chỉnh. Bỏ qua nếu đã chụp cho khung ảnh và vùng cắt hiện tại.
   */
  const takeBeforeSnapshot = () => {
    const pipeline = pipelineRef.current;
    const glCanvas = canvasRef.current;
    const dst = beforeCanvasRef.current;
    if (!pipeline || !glCanvas || !dst || !loadedRef.current || !frameUrl) return;
    const key = `${frameUrl}|${cropKey}`;
    if (snapshotKeyRef.current === key) return;
    const ctx = dst.getContext("2d");
    if (!ctx) return;
    dst.width = glCanvas.width;
    dst.height = glCanvas.height;
    pipeline.render(IDENTITY_RECIPE);
    ctx.drawImage(glCanvas, 0, 0);
    const state = useDevelopStore.getState();
    pipeline.render(state.beforeMode ? IDENTITY_RECIPE : state.recipe);
    snapshotKeyRef.current = key;
  };

  const toggleSplit = () => {
    setSplit((on) => !on);
    setSplitAuto(false);
    if (useDevelopStore.getState().beforeMode) toggleBeforeMode();
  };

  // Tải ảnh làm việc và mask lên GPU mỗi khi đổi khung ảnh.
  // biome-ignore lint/correctness/useExhaustiveDependencies: paint đọc state mới nhất qua getState; mask đi cùng frameUrl
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !frameUrl || !mask) return;

    let cancelled = false;
    loadedRef.current = false;
    snapshotKeyRef.current = null;
    setStatus("loading");
    setErrorMsg(null);
    setZoom("fit");

    let pipeline: GlColorPipeline;
    try {
      pipeline = new GlColorPipeline(canvas);
      pipeline.setOutsideColor(...VIEW_BG);
      pipelineRef.current = pipeline;
    } catch (e) {
      setStatus("error");
      setErrorMsg(e instanceof Error ? e.message : String(e));
      return;
    }

    canvas.width = frameW;
    canvas.height = frameH;

    void Promise.all([fetchArray(frameUrl), fetchArray(mask.url)])
      .then(([pixels, coeffs]) => {
        if (cancelled) return;
        pipeline.uploadWorkingImageF16(frameW, frameH, new Uint16Array(pixels), {
          width: mask.width,
          height: mask.height,
          data: new Float32Array(coeffs),
        });
        const state = useDevelopStore.getState();
        if (state.creativeLut) pipeline.uploadCreativeLut(state.creativeLut.lut);
        loadedRef.current = true;
        paint();
        setStatus("ready");
      })
      .catch((e) => {
        if (cancelled) return;
        setStatus("error");
        setErrorMsg(e instanceof Error ? e.message : String(e));
      });

    return () => {
      cancelled = true;
      loadedRef.current = false;
      pipelineRef.current = null;
      pipeline.dispose();
    };
  }, [frameUrl, frameW, frameH]);

  // Nạp/bỏ LUT sáng tạo: chỉ tải texture khi LUT đổi (không phải mỗi lần kéo thanh trượt).
  // biome-ignore lint/correctness/useExhaustiveDependencies: paint đọc state mới nhất qua getState
  useEffect(() => {
    const pipeline = pipelineRef.current;
    if (!pipeline) return;
    pipeline.uploadCreativeLut(creativeLut?.lut ?? null);
    paint();
  }, [creativeLut]);

  // Vẽ lại + tính histogram theo nhịp khung hình khi recipe hoặc chế độ xem đổi.
  // biome-ignore lint/correctness/useExhaustiveDependencies: paint đọc state mới nhất qua getState
  useEffect(() => {
    if (!pipelineRef.current || !loadedRef.current) return;
    const rafId = requestAnimationFrame(paint);
    return () => cancelAnimationFrame(rafId);
  }, [recipe, beforeMode, cropMode]);

  // Chụp ảnh "Trước" khi bật thanh quét, khi ảnh mới tải xong hoặc khi vùng cắt đổi.
  // biome-ignore lint/correctness/useExhaustiveDependencies: takeBeforeSnapshot đọc ref, tự kiểm tra trùng
  useEffect(() => {
    if (!split || status !== "ready" || cropMode) return;
    const rafId = requestAnimationFrame(takeBeforeSnapshot);
    return () => cancelAnimationFrame(rafId);
  }, [split, status, frameUrl, cropKey, cropMode]);

  // Công cụ Cắt luôn xem Vừa khung.
  useEffect(() => {
    if (cropMode) setZoom("fit");
  }, [cropMode]);

  // Theo dõi kích thước vùng xem để biết tỉ lệ "Vừa khung" thực tế.
  useEffect(() => {
    const vp = viewportRef.current;
    const bw = fitBase.width;
    const bh = fitBase.height;
    if (!vp || !bw || !bh) return;
    const update = () => {
      const s = Math.min((vp.clientWidth - FIT_PAD) / bw, (vp.clientHeight - FIT_PAD) / bh);
      setFitScale(Math.max(0.01, Math.min(cropMode ? 4 : 1, s)));
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(vp);
    return () => ro.disconnect();
  }, [fitBase.width, fitBase.height, cropMode]);

  // Sau khi đổi zoom: cuộn để điểm neo nằm đúng chỗ (giữa vùng xem hoặc dưới con trỏ).
  useLayoutEffect(() => {
    const vp = viewportRef.current;
    const stage = stageRef.current;
    const anchor = anchorRef.current;
    if (!vp || !stage || zoom === "fit") return;
    anchorRef.current = null;
    const fx = anchor?.fx ?? 0.5;
    const fy = anchor?.fy ?? 0.5;
    const ox = anchor?.ox ?? vp.clientWidth / 2;
    const oy = anchor?.oy ?? vp.clientHeight / 2;
    vp.scrollLeft = stage.offsetLeft + fx * stage.offsetWidth - ox;
    vp.scrollTop = stage.offsetTop + fy * stage.offsetHeight - oy;
  }, [zoom]);

  /** Điểm ảnh đang nằm giữa vùng xem (tỉ lệ trên ảnh), để giữ nguyên khi đổi mức zoom. */
  const currentCenter = (): ZoomAnchor => {
    const vp = viewportRef.current;
    const stage = stageRef.current;
    if (!vp || !stage || zoom === "fit") return { fx: 0.5, fy: 0.5 };
    return {
      fx: (vp.scrollLeft + vp.clientWidth / 2 - stage.offsetLeft) / stage.offsetWidth,
      fy: (vp.scrollTop + vp.clientHeight / 2 - stage.offsetTop) / stage.offsetHeight,
    };
  };

  const effectiveScale = zoom === "fit" ? fitScale : zoom;

  /** Mức zoom kế tiếp theo hướng `dir` (về "fit" khi nhỏ hơn mức vừa khung). */
  const nextZoom = (dir: 1 | -1): Zoom | null => {
    const cur = effectiveScale;
    const next =
      dir > 0
        ? ZOOM_STEPS.find((s) => s > cur + 1e-3)
        : [...ZOOM_STEPS].reverse().find((s) => s < cur - 1e-3);
    if (next === undefined) return null;
    return dir < 0 && next <= fitScale ? "fit" : next;
  };

  const stepZoom = (dir: 1 | -1) => {
    if (cropMode) return;
    const next = nextZoom(dir);
    if (next === null) return;
    anchorRef.current = currentCenter();
    setZoom(next);
  };

  const toggleFit = (fx = 0.5, fy = 0.5) => {
    if (cropMode) return;
    if (zoom === "fit") {
      anchorRef.current = { fx, fy };
      setZoom(1);
    } else {
      setZoom("fit");
    }
  };

  // Ctrl + lăn chuột: phóng/thu quanh con trỏ. Gắn listener không thụ động để chặn zoom trang.
  // biome-ignore lint/correctness/useExhaustiveDependencies: đọc state mới nhất mỗi lần render
  useEffect(() => {
    const vp = viewportRef.current;
    if (!vp) return;
    const onWheel = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      const stage = stageRef.current;
      if (cropMode || !stage || e.deltaY === 0) return;
      const next = nextZoom(e.deltaY < 0 ? 1 : -1);
      if (next === null) return;
      const r = stage.getBoundingClientRect();
      const v = vp.getBoundingClientRect();
      anchorRef.current = {
        fx: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)),
        fy: Math.min(1, Math.max(0, (e.clientY - r.top) / r.height)),
        ox: e.clientX - v.left,
        oy: e.clientY - v.top,
      };
      setZoom(next);
    };
    vp.addEventListener("wheel", onWheel, { passive: false });
    return () => vp.removeEventListener("wheel", onWheel);
  }, [zoom, fitScale, cropMode]);

  // Phím ngoài công cụ Cắt: Z (Vừa khung ↔ 100%), Y (thanh quét), R (mở công cụ Cắt).
  // biome-ignore lint/correctness/useExhaustiveDependencies: toggleFit đọc state mới nhất mỗi lần render
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const st = useDevelopStore.getState();
      if (st.cropMode) return;
      const key = e.key.toLowerCase();
      if (key === "z") {
        e.preventDefault();
        toggleFit();
      } else if (key === "y") {
        e.preventDefault();
        toggleSplit();
      } else if (key === "r" && status === "ready") {
        e.preventDefault();
        setSplit(false);
        st.enterCrop();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [zoom, status]);

  // Phím trong công cụ Cắt: bắt ở pha capture để Esc/mũi tên không kích hoạt phím tắt của màn.
  useEffect(() => {
    if (!cropMode) return;
    const onKey = (e: KeyboardEvent) => {
      const t = e.target;
      if (t instanceof HTMLTextAreaElement) return;
      if (t instanceof HTMLInputElement && t.type !== "range" && t.type !== "checkbox") return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const st = useDevelopStore.getState();
      const dims = { width: frameW, height: frameH };
      const crop = st.recipe.crop ?? FULL_CROP;
      const key = e.key.toLowerCase();
      const consume = () => {
        e.preventDefault();
        e.stopImmediatePropagation();
      };
      if (e.key === "Enter" || key === "r") {
        consume();
        st.finishCrop();
      } else if (e.key === "Escape") {
        consume();
        st.cancelCrop();
      } else if (key === "x") {
        consume();
        const next = swapOrientation(cropToBox(crop, dims), crop.angle, dims);
        st.updateRecipe(
          (p) => ({ ...p, crop: boxToCrop(next, crop.angle, dims) }),
          "Đảo hướng khung cắt",
          true,
        );
      } else if (key === "o") {
        consume();
        st.cycleCropGuide();
      } else if (e.key.startsWith("Arrow") && !(t instanceof HTMLInputElement)) {
        consume();
        const stepPx = (e.shiftKey ? 10 : 1) / Math.max(effectiveScale, 1e-3);
        const dx = e.key === "ArrowLeft" ? -stepPx : e.key === "ArrowRight" ? stepPx : 0;
        const dy = e.key === "ArrowUp" ? -stepPx : e.key === "ArrowDown" ? stepPx : 0;
        const moved = moveBox(cropToBox(crop, dims), dx, dy, crop.angle, dims);
        st.updateRecipe(
          (p) => ({ ...p, crop: boxToCrop(moved, crop.angle, dims) }),
          "Dịch vùng cắt",
          !e.repeat,
        );
      }
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () => window.removeEventListener("keydown", onKey, { capture: true });
  }, [cropMode, frameW, frameH, effectiveScale]);

  const handleDoubleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    toggleFit((e.clientX - rect.left) / rect.width, (e.clientY - rect.top) / rect.height);
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    const vp = viewportRef.current;
    if (!vp || zoom === "fit" || cropMode || e.button !== 0) return;
    panRef.current = { x: e.clientX, y: e.clientY, left: vp.scrollLeft, top: vp.scrollTop };
    e.currentTarget.setPointerCapture(e.pointerId);
    setPanning(true);
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    const vp = viewportRef.current;
    const start = panRef.current;
    if (!vp || !start) return;
    vp.scrollLeft = start.left - (e.clientX - start.x);
    vp.scrollTop = start.top - (e.clientY - start.y);
  };

  const handlePointerUp = () => {
    panRef.current = null;
    setPanning(false);
  };

  const showSpinner = !frameError && (frame === null || status === "loading");
  const errorText = frameError ?? (status === "error" ? errorMsg : null);
  const ready = status === "ready" && frame !== null;
  const stageW = Math.round(display.width * effectiveScale);
  const stageH = Math.round(display.height * effectiveScale);
  const cropped = recipe.crop !== null;

  return (
    <div
      data-shortcuts={cropMode ? "crop" : undefined}
      className="bg-canvas relative flex min-w-0 flex-1 flex-col overflow-hidden"
    >
      {/* Vùng xem ảnh */}
      <div
        ref={viewportRef}
        className={`relative min-h-0 flex-1 ${
          zoom === "fit"
            ? "overflow-hidden"
            : `overflow-auto ${panning ? "cursor-grabbing" : "cursor-grab"}`
        }`}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
      >
        <div className="flex min-h-full min-w-full items-center justify-center p-4">
          <div
            ref={stageRef}
            className={`shrink-0 transition-opacity duration-150 ${
              cropMode
                ? "absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2"
                : "relative shadow-[0_4px_24px_rgba(0,0,0,0.6)]"
            } ${ready ? "opacity-100" : "opacity-0"}`}
            style={{
              width: `${stageW}px`,
              height: `${stageH}px`,
              imageRendering: effectiveScale > 1 ? "pixelated" : "auto",
            }}
          >
            <canvas
              ref={canvasRef}
              onDoubleClick={handleDoubleClick}
              className={`block h-full w-full ${zoom === "fit" && !cropMode ? "cursor-zoom-in" : ""}`}
            />
            <CompareSplit
              beforeCanvasRef={beforeCanvasRef}
              visible={split && !beforeMode && !cropMode && status === "ready"}
              auto={splitAuto}
              onAutoStop={() => setSplitAuto(false)}
            />
            {cropMode && ready && (
              <CropOverlay
                size={size}
                sourceSize={sourceSize ?? size}
                scale={effectiveScale}
                crop={workCrop}
                aspect={cropAspect}
                guide={cropGuide}
                onChange={(next, commit, label) =>
                  updateRecipe((p) => ({ ...p, crop: next }), label, commit)
                }
                onCommit={finishCrop}
              />
            )}
          </div>
        </div>

        {status === "ready" && !cropMode && (beforeMode || split) && (
          <>
            <span className="pointer-events-none absolute top-3 left-3 rounded-full bg-black/65 px-3 py-1 text-[12px] font-medium text-neutral-100 backdrop-blur-sm">
              Trước
            </span>
            {split && !beforeMode && (
              <span className="pointer-events-none absolute top-3 right-3 rounded-full bg-black/65 px-3 py-1 text-[12px] font-medium text-neutral-100 backdrop-blur-sm">
                Sau
              </span>
            )}
          </>
        )}

        {showSpinner && (
          <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2">
            <div className="border-t-lamp-500 h-5 w-5 animate-spin rounded-full border-2 border-neutral-700" />
            <span className="text-[12.5px] text-neutral-500">
              {frame
                ? `Đang tải ảnh làm việc (${frame.width}×${frame.height})`
                : "Đang giải mã RAW sang ảnh làm việc (Rec.2020 f16)…"}
            </span>
          </div>
        )}

        {errorText && (
          <div className="absolute inset-0 flex items-center justify-center p-6">
            <div className="max-w-md rounded-lg border border-red-900/50 bg-red-950/40 p-4 text-[12.5px] text-red-300">
              Không mở được ảnh: {errorText}
            </div>
          </div>
        )}
      </div>

      {/* Thanh dưới ảnh: Trước/Sau · zoom · thông tin (công cụ Cắt: gợi ý phím) */}
      <div className="bg-panel flex h-8 shrink-0 items-center gap-2 border-t border-black/40 px-3 text-[12px]">
        {cropMode ? (
          <span className="flex items-center gap-2 text-neutral-400">
            <span className="bg-lamp-500/15 text-lamp-300 rounded px-2 py-0.5 font-medium">
              Cắt & Xoay
            </span>
            <Kbd>Enter</Kbd> xong <Kbd>Esc</Kbd> huỷ <Kbd>X</Kbd> đảo hướng <Kbd>O</Kbd> lưới
          </span>
        ) : (
          <>
            <button
              type="button"
              onClick={() => {
                if (!beforeMode) setSplitAuto(false);
                toggleBeforeMode();
              }}
              title="Xem toàn ảnh trước khi chỉnh (\)"
              className={`flex items-center gap-1.5 rounded px-2 py-0.5 transition-colors ${
                beforeMode
                  ? "bg-amber-500/15 text-amber-300"
                  : "text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
              }`}
            >
              <svg
                className="h-3.5 w-3.5"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.4"
                aria-hidden="true"
              >
                <rect x="2" y="3" width="12" height="10" rx="1" />
                <path d="M8 3v10" />
                <path d="M8 3h5a1 1 0 011 1v8a1 1 0 01-1 1H8z" fill="currentColor" opacity="0.35" />
              </svg>
              Trước / Sau
            </button>

            <button
              type="button"
              onClick={toggleSplit}
              title="Thanh quét so sánh Trước/Sau (Y)"
              className={`flex items-center gap-1.5 rounded px-2 py-0.5 transition-colors ${
                split
                  ? "bg-lamp-500/15 text-lamp-300"
                  : "text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
              }`}
            >
              <svg
                className="h-3.5 w-3.5"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinecap="round"
                aria-hidden="true"
              >
                <path d="M8 1.5v13" />
                <path d="M5 6L3 8l2 2M11 6l2 2-2 2" />
              </svg>
              Thanh quét
            </button>

            {split && (
              <button
                type="button"
                onClick={() => setSplitAuto((v) => !v)}
                title={splitAuto ? "Dừng quét tự động" : "Tự động quét qua lại"}
                className={`flex items-center gap-1.5 rounded px-2 py-0.5 transition-colors ${
                  splitAuto
                    ? "bg-lamp-500/15 text-lamp-300"
                    : "text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
                }`}
              >
                <svg className="h-3 w-3" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                  {splitAuto ? (
                    <path d="M4 3h3v10H4zM9 3h3v10H9z" />
                  ) : (
                    <path d="M4 2.5v11l9-5.5z" />
                  )}
                </svg>
                Tự động
              </button>
            )}
          </>
        )}

        <div className="flex-1" />

        <div
          className={`flex items-center gap-0.5 ${cropMode ? "pointer-events-none opacity-35" : ""}`}
        >
          <ZoomBtn active={zoom === "fit"} onClick={() => setZoom("fit")} title="Vừa khung">
            Vừa
          </ZoomBtn>
          <ZoomBtn
            active={zoom === 1}
            onClick={() => {
              anchorRef.current = currentCenter();
              setZoom(1);
            }}
            title="100% pixel ảnh làm việc (Z)"
          >
            1:1
          </ZoomBtn>
          <div className="mx-1 h-3.5 w-px bg-neutral-700/60" />
          <ZoomBtn onClick={() => stepZoom(-1)} title="Thu nhỏ (Ctrl + lăn chuột)">
            −
          </ZoomBtn>
          <span className="w-11 text-center text-neutral-400 tabular-nums">
            {Math.round(effectiveScale * 100)}%
          </span>
          <ZoomBtn onClick={() => stepZoom(1)} title="Phóng to (Ctrl + lăn chuột)">
            +
          </ZoomBtn>
        </div>

        <div className="flex flex-1 justify-end">
          {frame && !cropMode && (
            <span className="truncate text-neutral-500 tabular-nums">
              {cropped
                ? `${display.width}×${display.height} · đã cắt`
                : `${frame.width}×${frame.height}`}{" "}
              · Rec.2020 f16
            </span>
          )}
        </div>
      </div>
    </div>
  );
}

/** Nhãn phím nhỏ trong thanh gợi ý. */
function Kbd({ children }: { children: React.ReactNode }) {
  return (
    <kbd className="rounded border border-neutral-700 bg-neutral-800 px-1 text-[11px] text-neutral-300 tabular-nums">
      {children}
    </kbd>
  );
}

/** Nút nhỏ trên thanh zoom. */
function ZoomBtn({
  children,
  onClick,
  active,
  title,
}: {
  children: React.ReactNode;
  onClick: () => void;
  active?: boolean;
  title: string;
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
