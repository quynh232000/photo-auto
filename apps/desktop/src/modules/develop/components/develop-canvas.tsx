/**
 * @module modules/develop/components/develop-canvas
 * Vùng xem ảnh của Develop: canvas WebGL2 hiển thị ảnh làm việc `RGBA16F` real-time qua
 * `@photo-auto/gl-pipeline`. Tự tải mảng byte từ `FrameServer` (ADR-09), nạp lên texture
 * `RGBA16F`, vẽ lại mỗi khi `recipe`, `beforeMode` hoặc `creativeLut` thay đổi.
 *
 * Xem: "Vừa khung" (mặc định) hoặc tỉ lệ cố định theo pixel ảnh làm việc (25–400%).
 * Nhấp đúp hoặc phím `Z` để chuyển Vừa khung ↔ 100% (giữ điểm đã nhấp ở giữa);
 * khi phóng to thì kéo chuột để di chuyển ảnh. Thanh dưới ảnh có Trước/Sau và zoom.
 *
 * So sánh Trước/Sau có hai kiểu:
 * - Toàn ảnh (`\`): cả canvas vẽ recipe gốc.
 * - Thanh quét (`Y`, {@link CompareSplit}): bên trái là ảnh "Trước", bên phải là ảnh đang chỉnh.
 *   Ảnh "Trước" được chụp **một lần mỗi ảnh** ngay sau khi vẽ recipe gốc lên canvas WebGL2
 *   (`drawImage` trong cùng tác vụ, nên không cần `preserveDrawingBuffer`), sau đó chỉ có
 *   ảnh "Sau" vẽ lại khi kéo thanh trượt: chi phí GPU khi chỉnh không đổi.
 */
import { defaultRecipe, GlColorPipeline } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useDevelopStore } from "../store/develop.store";
import type { FrameDescriptor } from "../types";
import { CompareSplit } from "./compare-split";

/** Thuộc tính của {@link DevelopCanvas}. */
export interface DevelopCanvasProps {
  /** Khung ảnh làm việc đang mở; `null` khi đang giải mã RAW. */
  frame: FrameDescriptor | null;
  /** Thông báo lỗi khi không chuẩn bị được khung ảnh. */
  frameError: string | null;
}

const IDENTITY_RECIPE = defaultRecipe();

/** Mức zoom cố định (tỉ lệ theo pixel ảnh làm việc). */
const ZOOM_STEPS = [0.25, 0.5, 1, 2, 4] as const;

/** `"fit"` = vừa khung, số = tỉ lệ pixel. */
type Zoom = "fit" | number;

/** Vùng xem ảnh WebGL2 kèm thanh Trước/Sau và zoom. */
export function DevelopCanvas({ frame, frameError }: DevelopCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const viewportRef = useRef<HTMLDivElement>(null);
  const pipelineRef = useRef<GlColorPipeline | null>(null);
  const loadedRef = useRef(false);
  const anchorRef = useRef<{ fx: number; fy: number } | null>(null);
  const panRef = useRef<{ x: number; y: number; left: number; top: number } | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [zoom, setZoom] = useState<Zoom>("fit");
  const [fitScale, setFitScale] = useState(1);
  const [panning, setPanning] = useState(false);
  const [split, setSplit] = useState(false);
  const [splitAuto, setSplitAuto] = useState(false);
  const beforeCanvasRef = useRef<HTMLCanvasElement>(null);
  /** URL khung ảnh đã chụp ảnh "Trước" (để chỉ chụp một lần mỗi ảnh). */
  const snapshotUrlRef = useRef<string | null>(null);

  const recipe = useDevelopStore((s) => s.recipe);
  const beforeMode = useDevelopStore((s) => s.beforeMode);
  const creativeLut = useDevelopStore((s) => s.creativeLut);
  const toggleBeforeMode = useDevelopStore((s) => s.toggleBeforeMode);

  const frameUrl = frame?.url ?? null;
  const frameW = frame?.width ?? 0;
  const frameH = frame?.height ?? 0;

  /**
   * Chụp ảnh "Trước" (recipe gốc) sang canvas 2D của thanh quét, rồi vẽ lại recipe đang chỉnh.
   * Bỏ qua nếu đã chụp cho khung ảnh hiện tại.
   */
  const takeBeforeSnapshot = () => {
    const pipeline = pipelineRef.current;
    const glCanvas = canvasRef.current;
    const dst = beforeCanvasRef.current;
    if (!pipeline || !glCanvas || !dst || !loadedRef.current || !frameUrl) return;
    if (snapshotUrlRef.current === frameUrl) return;
    const ctx = dst.getContext("2d");
    if (!ctx) return;
    dst.width = glCanvas.width;
    dst.height = glCanvas.height;
    pipeline.render(IDENTITY_RECIPE);
    ctx.drawImage(glCanvas, 0, 0);
    const state = useDevelopStore.getState();
    pipeline.render(state.beforeMode ? IDENTITY_RECIPE : state.recipe);
    snapshotUrlRef.current = frameUrl;
  };

  const toggleSplit = () => {
    setSplit((on) => !on);
    setSplitAuto(false);
    if (useDevelopStore.getState().beforeMode) toggleBeforeMode();
  };

  // Tải ảnh làm việc lên GPU mỗi khi đổi khung ảnh.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !frameUrl) return;

    let cancelled = false;
    loadedRef.current = false;
    snapshotUrlRef.current = null;
    setStatus("loading");
    setErrorMsg(null);
    setZoom("fit");

    let pipeline: GlColorPipeline;
    try {
      pipeline = new GlColorPipeline(canvas);
      pipelineRef.current = pipeline;
    } catch (e) {
      setStatus("error");
      setErrorMsg(e instanceof Error ? e.message : String(e));
      return;
    }

    canvas.width = frameW;
    canvas.height = frameH;

    void fetch(frameUrl)
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.arrayBuffer();
      })
      .then((buf) => {
        if (cancelled) return;
        pipeline.uploadWorkingImageF16(frameW, frameH, new Uint16Array(buf));
        const state = useDevelopStore.getState();
        if (state.creativeLut) pipeline.uploadCreativeLut(state.creativeLut.lut);
        loadedRef.current = true;
        const active = state.beforeMode ? IDENTITY_RECIPE : state.recipe;
        pipeline.render(active);
        state.setHistogram(pipeline.computeHistogram(active));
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
  useEffect(() => {
    const pipeline = pipelineRef.current;
    if (!pipeline) return;
    pipeline.uploadCreativeLut(creativeLut?.lut ?? null);
    if (!loadedRef.current) return;
    const state = useDevelopStore.getState();
    const active = state.beforeMode ? IDENTITY_RECIPE : state.recipe;
    pipeline.render(active);
    state.setHistogram(pipeline.computeHistogram(active));
  }, [creativeLut]);

  // Vẽ lại + tính histogram theo nhịp khung hình khi recipe đổi.
  useEffect(() => {
    const pipeline = pipelineRef.current;
    if (!pipeline || !loadedRef.current) return;
    const rafId = requestAnimationFrame(() => {
      const active = beforeMode ? IDENTITY_RECIPE : recipe;
      pipeline.render(active);
      useDevelopStore.getState().setHistogram(pipeline.computeHistogram(active));
    });
    return () => cancelAnimationFrame(rafId);
  }, [recipe, beforeMode]);

  // Chụp ảnh "Trước" khi bật thanh quét hoặc khi ảnh mới tải xong trong lúc thanh quét đang bật.
  // biome-ignore lint/correctness/useExhaustiveDependencies: takeBeforeSnapshot đọc ref, tự kiểm tra trùng
  useEffect(() => {
    if (split && status === "ready") takeBeforeSnapshot();
  }, [split, status, frameUrl]);

  // Theo dõi kích thước vùng xem để biết tỉ lệ "Vừa khung" thực tế.
  useEffect(() => {
    const vp = viewportRef.current;
    if (!vp || !frameW || !frameH) return;
    const update = () => {
      const pad = 32;
      const s = Math.min((vp.clientWidth - pad) / frameW, (vp.clientHeight - pad) / frameH);
      setFitScale(Math.max(0.01, Math.min(1, s)));
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(vp);
    return () => ro.disconnect();
  }, [frameW, frameH]);

  // Sau khi đổi zoom: cuộn để điểm neo (điểm đã nhấp) nằm giữa vùng xem.
  useLayoutEffect(() => {
    const vp = viewportRef.current;
    const anchor = anchorRef.current;
    if (!vp || zoom === "fit") return;
    const fx = anchor?.fx ?? 0.5;
    const fy = anchor?.fy ?? 0.5;
    anchorRef.current = null;
    vp.scrollLeft = fx * vp.scrollWidth - vp.clientWidth / 2;
    vp.scrollTop = fy * vp.scrollHeight - vp.clientHeight / 2;
  }, [zoom]);

  /** Tâm vùng đang xem theo tỉ lệ ảnh, để giữ nguyên khi đổi mức zoom. */
  const currentCenter = (): { fx: number; fy: number } => {
    const vp = viewportRef.current;
    if (!vp || zoom === "fit") return { fx: 0.5, fy: 0.5 };
    return {
      fx: (vp.scrollLeft + vp.clientWidth / 2) / vp.scrollWidth,
      fy: (vp.scrollTop + vp.clientHeight / 2) / vp.scrollHeight,
    };
  };

  const effectiveScale = zoom === "fit" ? fitScale : zoom;

  const stepZoom = (dir: 1 | -1) => {
    anchorRef.current = currentCenter();
    const cur = effectiveScale;
    const next =
      dir > 0
        ? ZOOM_STEPS.find((s) => s > cur + 1e-3)
        : [...ZOOM_STEPS].reverse().find((s) => s < cur - 1e-3);
    if (next === undefined) return;
    setZoom(dir < 0 && next <= fitScale ? "fit" : next);
  };

  const toggleFit = (fx = 0.5, fy = 0.5) => {
    if (zoom === "fit") {
      anchorRef.current = { fx, fy };
      setZoom(1);
    } else {
      setZoom("fit");
    }
  };

  // Phím Z: Vừa khung ↔ 100%.
  // biome-ignore lint/correctness/useExhaustiveDependencies: toggleFit đọc state mới nhất mỗi lần render
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const key = e.key.toLowerCase();
      if (key === "z") {
        e.preventDefault();
        toggleFit();
      } else if (key === "y") {
        e.preventDefault();
        toggleSplit();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [zoom]);

  const handleDoubleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    toggleFit((e.clientX - rect.left) / rect.width, (e.clientY - rect.top) / rect.height);
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    const vp = viewportRef.current;
    if (!vp || zoom === "fit" || e.button !== 0) return;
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

  return (
    <div className="relative flex min-w-0 flex-1 flex-col overflow-hidden bg-[#121214]">
      {/* Vùng xem ảnh */}
      <div
        ref={viewportRef}
        className={`relative min-h-0 flex-1 ${
          zoom === "fit"
            ? "overflow-hidden"
            : `scrollbar-thin overflow-auto ${panning ? "cursor-grabbing" : "cursor-grab"}`
        }`}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
      >
        <div className="flex min-h-full min-w-full items-center justify-center p-4">
          <div
            className={`relative shrink-0 shadow-[0_4px_24px_rgba(0,0,0,0.6)] transition-opacity duration-150 ${
              status === "ready" && frame ? "opacity-100" : "opacity-0"
            }`}
            style={{
              width: `${Math.round(frameW * effectiveScale)}px`,
              height: `${Math.round(frameH * effectiveScale)}px`,
              imageRendering: effectiveScale > 1 ? "pixelated" : "auto",
            }}
          >
            <canvas
              ref={canvasRef}
              onDoubleClick={handleDoubleClick}
              className={`block h-full w-full ${zoom === "fit" ? "cursor-zoom-in" : ""}`}
            />
            <CompareSplit
              beforeCanvasRef={beforeCanvasRef}
              visible={split && !beforeMode && status === "ready"}
              auto={splitAuto}
              onAutoStop={() => setSplitAuto(false)}
            />
          </div>
        </div>

        {status === "ready" && (beforeMode || split) && (
          <>
            <span className="pointer-events-none absolute top-3 left-3 rounded-full bg-black/65 px-3 py-1 text-[10.5px] font-medium text-neutral-100 backdrop-blur-sm">
              Trước
            </span>
            {split && !beforeMode && (
              <span className="pointer-events-none absolute top-3 right-3 rounded-full bg-black/65 px-3 py-1 text-[10.5px] font-medium text-neutral-100 backdrop-blur-sm">
                Sau
              </span>
            )}
          </>
        )}

        {showSpinner && (
          <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2">
            <div className="h-5 w-5 animate-spin rounded-full border-2 border-neutral-700 border-t-sky-500" />
            <span className="text-[11px] text-neutral-500">
              {frame
                ? `Đang tải ảnh làm việc (${frame.width}×${frame.height})`
                : "Đang giải mã RAW sang ảnh làm việc (Rec.2020 f16)…"}
            </span>
          </div>
        )}

        {errorText && (
          <div className="absolute inset-0 flex items-center justify-center p-6">
            <div className="max-w-md rounded-lg border border-red-900/50 bg-red-950/40 p-4 text-[11px] text-red-300">
              Không mở được ảnh: {errorText}
            </div>
          </div>
        )}
      </div>

      {/* Thanh dưới ảnh: Trước/Sau · zoom · thông tin */}
      <div className="flex h-8 shrink-0 items-center gap-2 border-t border-black/40 bg-[#1b1b1f] px-3 text-[10.5px]">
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
              ? "bg-sky-500/15 text-sky-300"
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
                ? "bg-sky-500/15 text-sky-300"
                : "text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
            }`}
          >
            <svg className="h-3 w-3" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
              {splitAuto ? <path d="M4 3h3v10H4zM9 3h3v10H9z" /> : <path d="M4 2.5v11l9-5.5z" />}
            </svg>
            Tự động
          </button>
        )}

        <div className="flex-1" />

        <div className="flex items-center gap-0.5">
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
          <ZoomBtn onClick={() => stepZoom(-1)} title="Thu nhỏ">
            −
          </ZoomBtn>
          <span className="w-11 text-center font-mono text-neutral-400">
            {Math.round(effectiveScale * 100)}%
          </span>
          <ZoomBtn onClick={() => stepZoom(1)} title="Phóng to">
            +
          </ZoomBtn>
        </div>

        <div className="flex flex-1 justify-end">
          {frame && (
            <span className="font-mono text-neutral-600">
              {frame.width}×{frame.height} · Rec.2020 f16
            </span>
          )}
        </div>
      </div>
    </div>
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
