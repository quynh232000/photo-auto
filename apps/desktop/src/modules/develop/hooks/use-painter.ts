/**
 * @module modules/develop/hooks/use-painter
 * Vẽ ảnh đang mở lên canvas của vùng xem, ngay trong lúc React ghi ra DOM: khung ảnh và điểm ảnh luôn đổi cùng
 * một khung hình, không có lúc ảnh mới nằm trong khung của ảnh cũ.
 *
 * Kèm theo mỗi lần vẽ:
 * - **chuyển êm** từ bản nháp sang bản đầy đủ: chép hình nháp sang một canvas phủ lên trên rồi cho mờ dần;
 * - **ảnh "Trước"** của thanh quét: chụp lại khi hình, vùng cắt hoặc cỡ canvas đổi; kéo thanh trượt thì không,
 *   nên chi phí GPU lúc chỉnh như khi không so sánh;
 * - **histogram**, đếm ở nền.
 */
import {
  type CropRect,
  defaultRecipe,
  type EditRecipe,
  type GlColorPipeline,
  type Lut3DData,
} from "@photo-auto/gl-pipeline";
import { type RefObject, useLayoutEffect, useRef } from "react";
import { prefersReducedMotion } from "../lib/motion";
import type { PhotoImage } from "../lib/photo-images";
import type { Gpu } from "./use-gpu";

/** Thời gian mờ dần từ bản nháp sang bản đầy đủ (ms). */
const FADE_MS = 180;

/** Các canvas của vùng xem, xếp chồng khít nhau. */
export interface PainterCanvases {
  /** Canvas WebGL2 của pipeline. */
  canvasRef: RefObject<HTMLCanvasElement | null>;
  /** Lớp phủ để chuyển êm từ bản nháp; phải trong suốt khi đứng yên. */
  fadeRef: RefObject<HTMLCanvasElement | null>;
  /** Ảnh "Trước" của thanh quét. */
  beforeRef: RefObject<HTMLCanvasElement | null>;
}

/** Những gì cần vẽ. */
export interface Painting {
  /** Khoá hình (`PhotoSource.key`). */
  key: string;
  /** Hình của ảnh; vẽ bản đầy đủ khi đã có. */
  image: PhotoImage;
  /** Công thức chỉnh sửa. */
  recipe: EditRecipe;
  /** LUT sáng tạo của `recipe`, `null` khi không dùng. */
  lut: Lut3DData | null;
  /** Phần ảnh cần hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Bề rộng canvas (px). */
  width: number;
  /** Chiều cao canvas (px). */
  height: number;
  /** Vẽ ảnh trước khi chỉnh thay cho `recipe`. */
  before: boolean;
  /** Đang mở thanh quét, cần ảnh "Trước" ở `beforeRef`. */
  split: boolean;
  /** Vùng chỉnh riêng cần tô đỏ cho người dùng thấy, `null` = không tô. */
  shownArea: string | null;
}

/** Chép nguyên một canvas sang canvas 2D khác. */
function copyCanvas(from: HTMLCanvasElement, to: HTMLCanvasElement): void {
  to.width = from.width;
  to.height = from.height;
  to.getContext("2d")?.drawImage(from, 0, 0);
}

/**
 * Vẽ `painting` mỗi khi nó đổi.
 * @param gpu tài nguyên đồ hoạ của `canvasRef`
 * @param canvases các canvas của vùng xem
 * @param painting những gì cần vẽ, giữ nguyên tham chiếu khi không đổi; `null` = để yên hình đang có
 */
export function usePainter(
  gpu: Gpu | null,
  { canvasRef, fadeRef, beforeRef }: PainterCanvases,
  painting: Painting | null,
): void {
  const lutOnGpu = useRef<{ pipeline: GlColorPipeline; lut: Lut3DData | null } | null>(null);
  /** Những thứ quyết định ảnh "Trước" đang có ở `beforeRef`. */
  const snapshot = useRef<readonly unknown[]>([]);
  const fade = useRef<{ animation: Animation; key: string; crop: CropRect | null } | null>(null);

  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!gpu || !canvas || !painting) return;
    const { pipeline, images, countHistogram } = gpu;
    const { key, image, recipe, lut, crop, width, height, before, split, shownArea } = painting;
    const { draft, full } = image;
    const picture = full ?? draft;
    if (!picture) return;

    if (lutOnGpu.current?.pipeline !== pipeline || lutOnGpu.current.lut !== lut) {
      pipeline.uploadCreativeLut(lut);
      lutOnGpu.current = { pipeline, lut };
    }
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    pipeline.setCrop(crop);
    pipeline.setShownArea(null);
    const original: EditRecipe = { ...defaultRecipe(), engine_version: recipe.engine_version };
    const active = before ? original : recipe;

    // Lớp phủ còn đang mờ dần mà ảnh hoặc vùng cắt đã đổi thì nó không còn khớp hình bên dưới.
    if (fade.current && (fade.current.key !== key || fade.current.crop !== crop)) {
      fade.current.animation.cancel();
      fade.current = null;
    }
    if (draft && full) {
      const cover = fadeRef.current;
      if (cover && !prefersReducedMotion()) {
        pipeline.bindImage(draft);
        pipeline.render(active);
        copyCanvas(canvas, cover);
        const animation = cover.animate([{ opacity: 1 }, { opacity: 0 }], {
          duration: FADE_MS,
          easing: "ease-out",
        });
        fade.current = { animation, key, crop };
      }
      images.dropDraft(key);
    }

    pipeline.bindImage(picture);
    // "Trước" là ảnh chưa chỉnh gì, kể cả các vật đã xoá.
    if (split && !before && beforeRef.current) {
      const wanted = [picture, crop, width, height, recipe.engine_version];
      if (wanted.some((v, i) => v !== snapshot.current[i])) {
        pipeline.showRetouch(picture, false);
        pipeline.render(original);
        copyCanvas(canvas, beforeRef.current);
        snapshot.current = wanted;
      }
    }
    pipeline.showRetouch(picture, !before);
    pipeline.setShownArea(before ? null : shownArea);
    pipeline.render(active);
    countHistogram(active);
  }, [gpu, painting, canvasRef, fadeRef, beforeRef]);
}
