/**
 * @module modules/develop/hooks/use-crop-keys
 * Phím của công cụ Cắt & Xoay: `Enter`/`R` xong, `Esc` huỷ, `X` đảo dọc/ngang, `O` đổi lưới, mũi tên dịch khung
 * một điểm ảnh màn hình (`Shift` ×10).
 *
 * Bắt ở pha capture và chặn lại, để `Esc` và mũi tên không chạy phím tắt của màn (quay lại, chuyển ảnh).
 * Phím mặc định khai báo ở `lib/shortcuts`; người dùng đổi được, trừ `Enter`, `Esc` và mũi tên.
 */
import { FULL_CROP } from "@photo-auto/gl-pipeline";
import { useEffect, useEffectEvent } from "react";
import { hasModifier, isTyping, pressed, sliderOwns } from "@/core/hotkeys";
import { boxToCrop, cropToBox, moveBox, type Size, swapOrientation } from "../lib/crop-geometry";
import { CROP_COMMANDS } from "../lib/shortcuts";
import { useDevelopStore } from "../store/develop.store";

/** Hướng dịch khung của từng phím mũi tên. */
const ARROWS: Record<string, { x: number; y: number }> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
};

/**
 * Gắn phím khi công cụ Cắt đang mở.
 * @param active công cụ đang mở
 * @param size kích thước ảnh làm việc (px)
 * @param scale tỉ lệ hiển thị (px màn hình trên mỗi px ảnh làm việc)
 */
export function useCropKeys(active: boolean, size: Size, scale: number): void {
  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (isTyping(e.target) || sliderOwns(e)) return;
    const { recipe, updateRecipe, finishCrop, cancelCrop, cycleCropGuide } =
      useDevelopStore.getState();
    const crop = recipe.crop ?? FULL_CROP;
    const box = cropToBox(crop, size);
    const command = pressed(e, CROP_COMMANDS);
    const plain = !hasModifier(e);
    const arrow = plain ? ARROWS[e.key] : undefined;

    if (command === "finish") finishCrop();
    else if (plain && e.key === "Escape") cancelCrop();
    else if (command === "guide") cycleCropGuide();
    else if (command === "swap") {
      const next = boxToCrop(swapOrientation(box, crop.angle, size), crop.angle, size);
      updateRecipe((p) => ({ ...p, crop: next }), "Đảo hướng khung cắt", true, "none");
    } else if (arrow && !(e.target instanceof HTMLInputElement)) {
      const step = (e.shiftKey ? 10 : 1) / Math.max(scale, 1e-3);
      const moved = moveBox(box, arrow.x * step, arrow.y * step, crop.angle, size);
      const next = boxToCrop(moved, crop.angle, size);
      updateRecipe((p) => ({ ...p, crop: next }), "Dịch vùng cắt", !e.repeat, "none");
    } else return;
    e.preventDefault();
    e.stopImmediatePropagation();
  });

  useEffect(() => {
    if (!active) return;
    const listener = (e: KeyboardEvent) => onKeyDown(e);
    window.addEventListener("keydown", listener, { capture: true });
    return () => window.removeEventListener("keydown", listener, { capture: true });
  }, [active]);
}
