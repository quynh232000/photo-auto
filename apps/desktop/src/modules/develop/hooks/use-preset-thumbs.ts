/**
 * @module modules/develop/hooks/use-preset-thumbs
 * Ảnh nhỏ của ảnh đang mở dưới từng preset. Vùng xem vẽ giúp trên GPU của nó (`renderThumb` trong store), mỗi lúc một
 * ô, nên ảnh lớn vẫn chỉnh được mượt trong lúc các ô đang vẽ.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { type RefObject, useEffect, useState } from "react";
import { deepEqual } from "@/core/lib/deep-equal";
import { applyPreset, thumbBase } from "../lib/presets";
import { type RenderThumb, useDevelopStore } from "../store/develop.store";
import type { PresetItem } from "../types";
import { useLutLoader } from "./use-creative-lut-sync";

/** Ảnh đang mở đứng yên chừng này rồi mới vẽ lại các ô (ms): lướt qua nhiều ảnh hay đang kéo thanh trượt thì chưa vẽ. */
const SETTLE_MS = 200;

/** Ảnh nguồn của các ô. Đổi tham chiếu là mọi ô phải vẽ lại. */
export interface ThumbScene {
  /** Recipe của ảnh, đã bỏ những gì preset quản ({@link thumbBase}). */
  base: EditRecipe;
  /** Cách vẽ. */
  render: RenderThumb;
}

/** Ảnh nguồn hiện tại cho các ô; `null` khi chưa mở được ảnh nào. */
export function useThumbScene(): ThumbScene | null {
  const [scene, setScene] = useState<ThumbScene | null>(null);
  useEffect(() => {
    let timer = 0;
    const settle = () => {
      const { recipe, renderThumb: render } = useDevelopStore.getState();
      // Đang mở ảnh khác: để yên các ô cũ tới khi có hình mới.
      if (!render) return;
      const base = thumbBase(recipe);
      setScene((old) =>
        old && old.render === render && deepEqual(old.base, base) ? old : { base, render },
      );
    };
    const schedule = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(settle, SETTLE_MS);
    };
    schedule();
    const unsubscribe = useDevelopStore.subscribe((now, before) => {
      if (now.recipe !== before.recipe || now.renderThumb !== before.renderThumb) schedule();
    });
    return () => {
      window.clearTimeout(timer);
      unsubscribe();
    };
  }, []);
  return scene;
}

/** Ô đang vẽ; ô sau chờ ô trước xong. */
let turn: Promise<void> = Promise.resolve();

/**
 * Vẽ ô của một preset lên `canvasRef`, chỉ khi ô đang nằm trong tầm nhìn.
 * @param canvasRef canvas 2D của ô; cỡ điểm ảnh theo ảnh, CSS tự cắt cho vừa khung
 * @param preset preset của ô
 * @param scene ảnh nguồn
 * @param edge cạnh dài của ảnh vẽ ra (px màn hình thật)
 * @returns `true` khi ô đã có hình
 */
export function usePresetThumb(
  canvasRef: RefObject<HTMLCanvasElement | null>,
  preset: PresetItem,
  scene: ThumbScene | null,
  edge: number,
): boolean {
  const loadLut = useLutLoader();
  const [visible, setVisible] = useState(false);
  const [drawn, setDrawn] = useState(false);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const watcher = new IntersectionObserver(([entry]) =>
      setVisible(entry?.isIntersecting ?? false),
    );
    watcher.observe(canvas);
    return () => watcher.disconnect();
  }, [canvasRef]);

  useEffect(() => {
    if (!visible || !scene) return;
    let stale = false;
    const draw = async () => {
      if (stale) return;
      const recipe = applyPreset(scene.base, preset);
      const lut = await loadLut(recipe.lut_ref);
      if (stale) return;
      const pixels = await scene.render(recipe, lut, edge);
      const canvas = canvasRef.current;
      if (stale || !pixels || !canvas) return;
      canvas.width = pixels.width;
      canvas.height = pixels.height;
      canvas.getContext("2d")?.putImageData(pixels, 0, 0);
      setDrawn(true);
    };
    // Ô lỗi thì giữ hình cũ, không chặn các ô sau.
    turn = turn.then(draw).catch(() => {});
    return () => {
      stale = true;
    };
  }, [visible, scene, preset, edge, loadLut, canvasRef]);

  return drawn;
}
