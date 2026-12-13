/**
 * @module modules/develop/components/develop-canvas
 * Canvas WebGL2 hiển thị ảnh làm việc `RGBA16F` real-time qua `@photo-auto/gl-pipeline`.
 * Tự tải mảng byte từ `FrameServer` (ADR-09), nạp lên texture `RGBA16F`, và vẽ lại mỗi khi
 * `recipe`, `beforeMode` hoặc `creativeLut` thay đổi.
 */
import { defaultRecipe, GlColorPipeline } from "@photo-auto/gl-pipeline";
import { useEffect, useRef, useState } from "react";
import { useDevelopStore } from "../store/develop.store";
import type { FrameDescriptor } from "../types";

/** Thuộc tính của {@link DevelopCanvas}. */
export interface DevelopCanvasProps {
  /** Mô tả khung ảnh làm việc đang mở. */
  frame: FrameDescriptor;
}

const IDENTITY_RECIPE = defaultRecipe();

/** Canvas WebGL2 giữ nguyên tỉ lệ khung hình của ảnh làm việc và render ở 60 fps. */
export function DevelopCanvas({ frame }: DevelopCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const pipelineRef = useRef<GlColorPipeline | null>(null);
  const loadedRef = useRef(false);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const recipe = useDevelopStore((s) => s.recipe);
  const beforeMode = useDevelopStore((s) => s.beforeMode);
  const creativeLut = useDevelopStore((s) => s.creativeLut);

  // Khởi tạo WebGL2 + tải ảnh RGBA16F mỗi khi đổi `frame.url`.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    let cancelled = false;
    loadedRef.current = false;
    setStatus("loading");
    setErrorMsg(null);

    let pipeline: GlColorPipeline;
    try {
      pipeline = new GlColorPipeline(canvas);
      pipelineRef.current = pipeline;
    } catch (e) {
      setStatus("error");
      setErrorMsg(e instanceof Error ? e.message : String(e));
      return;
    }

    canvas.width = frame.width;
    canvas.height = frame.height;

    void fetch(frame.url)
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.arrayBuffer();
      })
      .then((buf) => {
        if (cancelled) return;
        const rgbaHalf = new Uint16Array(buf);
        pipeline.uploadWorkingImageF16(frame.width, frame.height, rgbaHalf);
        const state = useDevelopStore.getState();
        if (state.creativeLut) {
          pipeline.uploadCreativeLut(state.creativeLut.lut);
        }
        loadedRef.current = true;
        const activeRecipe = state.beforeMode ? IDENTITY_RECIPE : state.recipe;
        pipeline.render(activeRecipe);
        state.setHistogram(pipeline.computeHistogram(activeRecipe));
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
  }, [frame.url, frame.width, frame.height]);

  // Nạp lại Creative LUT khi người dùng chọn/bỏ file `.cube`.
  useEffect(() => {
    const pipeline = pipelineRef.current;
    if (!pipeline) return;
    pipeline.uploadCreativeLut(creativeLut?.lut ?? null);
    if (loadedRef.current) {
      pipeline.render(beforeMode ? IDENTITY_RECIPE : recipe);
    }
  }, [creativeLut, beforeMode, recipe]);

  // Vẽ lại khung hình bằng requestAnimationFrame khi kéo thanh trượt.
  useEffect(() => {
    const pipeline = pipelineRef.current;
    if (!pipeline || !loadedRef.current) return;
    const rafId = requestAnimationFrame(() => {
      const activeRecipe = beforeMode ? IDENTITY_RECIPE : recipe;
      pipeline.render(activeRecipe);
      useDevelopStore.getState().setHistogram(pipeline.computeHistogram(activeRecipe));
    });
    return () => cancelAnimationFrame(rafId);
  }, [recipe, beforeMode]);

  return (
    <div className="relative flex flex-1 items-center justify-center overflow-hidden bg-neutral-950 p-4">
      <canvas
        ref={canvasRef}
        className={`max-h-full max-w-full object-contain shadow-2xl ${
          status === "ready" ? "opacity-100" : "opacity-0"
        }`}
        style={{ aspectRatio: `${frame.width} / ${frame.height}` }}
      />

      {beforeMode && status === "ready" && (
        <span className="pointer-events-none absolute top-6 left-6 rounded bg-neutral-900/85 px-2.5 py-1 text-xs font-medium text-amber-300">
          Trước (Ảnh gốc)
        </span>
      )}

      {status === "loading" && (
        <div className="absolute inset-0 flex items-center justify-center text-sm text-neutral-400">
          Đang tải khung ảnh làm việc ({frame.width}×{frame.height})...
        </div>
      )}

      {status === "error" && (
        <div className="absolute inset-0 flex items-center justify-center p-6">
          <div className="max-w-md rounded border border-red-900/70 bg-red-950/50 p-4 text-xs text-red-300">
            Lỗi WebGL2 / tải ảnh: {errorMsg}
          </div>
        </div>
      )}
    </div>
  );
}
