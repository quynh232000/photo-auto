/**
 * @module modules/develop/hooks/use-retouch-keys
 * Phím của công cụ Xoá vật thể: `Enter`/`Q` xong, `Esc` bỏ nét đang vẽ rồi mới đóng, `[` `]` đổi cỡ cọ, `Delete` khôi
 * phục vùng đang chọn, `H` ẩn hoặc hiện ghim, `Ctrl+Z` bỏ nét chưa xoá trước khi hoàn tác, giữ phím cách để kéo ảnh.
 *
 * Bắt ở pha capture và chặn lại những phím mình dùng; phím khác (chuyển ảnh, phóng to, so sánh) chạy như thường. Mô
 * tả phím nằm ở `lib/shortcuts`: đổi phím thì sửa cả hai.
 */
import { useEffect, useEffectEvent, useState } from "react";
import { isTyping } from "@/core/lib/shortcuts";
import { BRUSH_STEP } from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";
import type { RetouchBrush } from "./use-retouch-brush";

/**
 * Gắn phím khi công cụ đang mở.
 * @param active công cụ đang mở
 * @param brush cọ đang dùng
 * @returns `panning`: đang giữ phím cách; `pinsHidden`: người dùng đã ẩn ghim
 */
export function useRetouchKeys(active: boolean, brush: RetouchBrush) {
  const [panning, setPanning] = useState(false);
  const [pinsHidden, setPinsHidden] = useState(false);

  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (isTyping(e.target)) return;
    const store = useDevelopStore.getState();
    const key = e.key.toLowerCase();
    const mod = e.ctrlKey || e.metaKey;
    if (mod || e.altKey) {
      if (!(mod && key === "z" && !e.shiftKey && brush.stepBack())) return;
    } else if (key === "enter" || key === "q") {
      brush.commit();
      store.finishRetouch();
    } else if (key === "escape") {
      if (!brush.cancel()) store.finishRetouch();
    } else if (key === "[") store.setBrushRadius(store.brushRadius / BRUSH_STEP);
    else if (key === "]") store.setBrushRadius(store.brushRadius * BRUSH_STEP);
    else if (key === "delete" || key === "backspace") {
      if (store.retouchSelected === null) return;
      store.removeRetouch(store.retouchSelected);
    } else if (key === "h") setPinsHidden((on) => !on);
    else if (key === " ") setPanning(true);
    else return;
    e.preventDefault();
    e.stopImmediatePropagation();
  });

  useEffect(() => {
    if (!active) return;
    const down = (e: KeyboardEvent) => onKeyDown(e);
    const up = (e: KeyboardEvent) => {
      if (e.key === " ") setPanning(false);
    };
    const release = () => setPanning(false);
    window.addEventListener("keydown", down, { capture: true });
    window.addEventListener("keyup", up);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("keydown", down, { capture: true });
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", release);
      release();
    };
  }, [active]);

  return { panning, pinsHidden };
}
