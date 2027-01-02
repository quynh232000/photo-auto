/**
 * @module modules/develop/hooks/use-retouch-keys
 * Phím của công cụ Xoá vật thể, Bóp eo và Chỉnh từng vùng: `Enter` hoặc phím mở công cụ (`Q`, `W`, `M`) để xong, `Esc`
 * bỏ nét đang vẽ rồi mới đóng, `[` `]` đổi cỡ cọ, `Delete` bỏ vùng đang chọn, `H` ẩn hoặc hiện ghim (Chỉnh từng vùng: tô
 * đỏ vùng), `Ctrl+Z` bỏ nét chưa xong trước khi hoàn tác, giữ phím cách để kéo ảnh.
 *
 * Bắt ở pha capture và chặn lại những phím mình dùng; phím khác (chuyển ảnh, phóng to, so sánh) chạy như thường. Mô
 * tả phím nằm ở `lib/shortcuts`: đổi phím thì sửa cả hai.
 */
import { useEffect, useEffectEvent, useState } from "react";
import { isTyping } from "@/core/lib/shortcuts";
import { BRUSH_STEP } from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";
import type { RetouchBrush } from "./use-retouch-brush";

/** Công cụ vẽ lên ảnh dùng chung bộ phím này. */
export type DrawTool = "retouch" | "waist" | "local";

/** Phím mở, cũng là phím đóng của từng công cụ. */
const OPEN_KEY: Record<DrawTool, string> = { retouch: "q", waist: "w", local: "m" };

/**
 * Gắn phím khi một công cụ đang mở.
 * @param tool công cụ đang mở, `null` = không có
 * @param brush cọ hoặc đường đang vẽ: bỏ bước cuối, bỏ hết, hoặc nhận
 * @returns `panning`: đang giữ phím cách; `pinsHidden`: người dùng đã ẩn ghim
 */
export function useRetouchKeys(
  tool: DrawTool | null,
  brush: Pick<RetouchBrush, "stepBack" | "cancel" | "commit">,
) {
  const active = tool !== null;
  const [panning, setPanning] = useState(false);
  const [pinsHidden, setPinsHidden] = useState(false);

  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (isTyping(e.target) || tool === null) return;
    const store = useDevelopStore.getState();
    const finish = {
      retouch: store.finishRetouch,
      waist: store.finishWaist,
      local: store.finishLocal,
    }[tool];
    /** Đổi cỡ cọ đang dùng chừng `by` lần. */
    const resize = (by: number) =>
      tool === "local"
        ? store.setLocalRadius(store.localRadius * by)
        : store.setBrushRadius(store.brushRadius * by);
    const key = e.key.toLowerCase();
    const mod = e.ctrlKey || e.metaKey;
    if (mod || e.altKey) {
      if (!(mod && key === "z" && !e.shiftKey && brush.stepBack())) return;
    } else if (key === "enter" || key === OPEN_KEY[tool]) {
      brush.commit();
      finish();
    } else if (key === "escape") {
      if (!brush.cancel()) finish();
    } else if (tool !== "waist" && key === "[") resize(1 / BRUSH_STEP);
    else if (tool !== "waist" && key === "]") resize(BRUSH_STEP);
    else if (key === "delete" || key === "backspace") {
      const selected = tool === "local" ? store.localSelected : store.retouchSelected;
      if (selected === null) return;
      if (tool === "local") store.removeLocal(selected);
      else store.removeRetouch(selected);
    } else if (key === "h") {
      if (tool === "local") store.toggleLocalShown();
      else setPinsHidden((on) => !on);
    } else if (key === " ") setPanning(true);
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
