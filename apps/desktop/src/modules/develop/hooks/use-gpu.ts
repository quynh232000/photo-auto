/**
 * @module modules/develop/hooks/use-gpu
 * Pipeline màu và kho hình của một canvas: dựng một lần khi canvas xuất hiện và dùng cho mọi ảnh, dựng lại khi
 * driver đồ hoạ khởi động lại.
 */
import { type EditRecipe, GlColorPipeline } from "@photo-auto/gl-pipeline";
import { type RefObject, useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { NO_IMAGE, type PhotoImage, PhotoImages } from "../lib/photo-images";
import { useDevelopStore } from "../store/develop.store";

/** Màu nền vùng xem (sRGB `#131313`, khớp token `canvas`), cho phần ngoài ảnh khi xoay trong công cụ Cắt. */
const VIEW_BG = 0x13 / 255;

/** Tài nguyên đồ hoạ của một canvas. */
export interface Gpu {
  /** Pipeline màu. */
  pipeline: GlColorPipeline;
  /** Hình của các ảnh đang xem. */
  images: PhotoImages;
  /** Đếm histogram của hình vừa vẽ rồi ghi vào store; không chặn luồng chính. */
  countHistogram: (recipe: EditRecipe) => void;
}

/** Đếm lần lượt: GPU đang đếm mà hình lại đổi thì chỉ nhớ lần đổi mới nhất, xong lượt này mới đếm tiếp. */
function histogramCounter(pipeline: GlColorPipeline): Gpu["countHistogram"] {
  let next: EditRecipe | null = null;
  let counting = false;
  const run = async () => {
    counting = true;
    while (next) {
      const recipe: EditRecipe = next;
      next = null;
      const histogram = await pipeline.computeHistogram(recipe);
      if (histogram) useDevelopStore.getState().setHistogram(histogram);
    }
    counting = false;
  };
  return (recipe) => {
    next = recipe;
    if (!counting) void run();
  };
}

/**
 * Dựng pipeline trên `canvasRef`.
 * @returns `gpu` là `null` khi chưa dựng xong, đang mất ngữ cảnh đồ hoạ, hoặc có `error`
 */
export function useGpu(canvasRef: RefObject<HTMLCanvasElement | null>): {
  gpu: Gpu | null;
  error: string | null;
} {
  const [gpu, setGpu] = useState<Gpu | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let current: Gpu | null = null;
    const open = () => {
      try {
        const pipeline = new GlColorPipeline(canvas);
        pipeline.setOutsideColor(VIEW_BG, VIEW_BG, VIEW_BG);
        current = {
          pipeline,
          images: new PhotoImages(pipeline),
          countHistogram: histogramCounter(pipeline),
        };
        setGpu(current);
        setError(null);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    };
    const close = () => {
      current?.images.dispose();
      current?.pipeline.dispose();
      current = null;
      setGpu(null);
    };
    // Trình duyệt chỉ trả lại ngữ cảnh đồ hoạ khi trang chặn xử lý mặc định của sự kiện mất.
    const onLost = (e: Event) => {
      e.preventDefault();
      close();
    };
    canvas.addEventListener("webglcontextlost", onLost);
    canvas.addEventListener("webglcontextrestored", open);
    open();
    return () => {
      canvas.removeEventListener("webglcontextlost", onLost);
      canvas.removeEventListener("webglcontextrestored", open);
      close();
      // Rời màn hình: trả ngữ cảnh ngay, vì trình duyệt chỉ cho mở khoảng 16 cái cùng lúc. StrictMode chạy lại
      // effect trên cùng canvas thì phải giữ.
      setTimeout(() => {
        if (canvas.isConnected) return;
        canvas.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
      });
    };
  }, [canvasRef]);

  return { gpu, error };
}

/**
 * Hình hiện có của một ảnh; component vẽ lại khi hình đổi.
 * @param images kho hình, `null` khi chưa có
 * @param key khoá hình (`PhotoSource.key`), `null` khi chưa biết ảnh nào
 */
export function usePhotoImage(images: PhotoImages | null, key: string | null): PhotoImage {
  const subscribe = useCallback(
    (listener: () => void) => images?.subscribe(listener) ?? (() => {}),
    [images],
  );
  return useSyncExternalStore(subscribe, () =>
    images && key !== null ? images.get(key) : NO_IMAGE,
  );
}
