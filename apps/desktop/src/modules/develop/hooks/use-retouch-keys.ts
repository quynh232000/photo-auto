/**
 * @module modules/develop/hooks/use-retouch-keys
 * Phím của công cụ Xoá vật thể, Bóp eo và Chỉnh từng vùng: `Enter` hoặc phím mở công cụ (`Q`, `W`, `M`) để xong, `Esc`
 * bỏ nét đang vẽ rồi mới đóng, `[` `]` đổi cỡ cọ, `Delete` bỏ vùng đang chọn, `H` ẩn hoặc hiện ghim (Chỉnh từng vùng: tô
 * đỏ vùng), `Ctrl+Z` bỏ nét chưa xong trước khi hoàn tác, giữ phím cách để kéo ảnh.
 *
 * Bắt ở pha capture và chặn lại những phím mình dùng; phím khác (chuyển ảnh, phóng to, so sánh) chạy như thường.
 * Phím kể trên là mặc định, khai báo ở `lib/shortcuts`; người dùng đổi được, trừ `Enter`, `Esc` và phím cách.
 */
import { useEffect, useEffectEvent, useState } from "react";
import { hasModifier, isTyping, pressed, sliderOwns } from "@/core/hotkeys";
import { BRUSH_STEP } from "../lib/retouch-geometry";
import { FINISH_COMMANDS, TOOL_COMMANDS } from "../lib/shortcuts";
import { useDevelopStore } from "../store/develop.store";
import type { RetouchBrush } from "./use-retouch-brush";

/** Công cụ vẽ lên ảnh dùng chung bộ phím này. */
export type DrawTool = "retouch" | "waist" | "local";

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
    if (isTyping(e.target) || sliderOwns(e) || tool === null) return;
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
    const plain = !hasModifier(e);
    const command = pressed(e, { finish: FINISH_COMMANDS[tool], ...TOOL_COMMANDS });
    if (plain && e.key === "Escape") {
      if (!brush.cancel()) finish();
    } else if (plain && e.key === " ") setPanning(true);
    else if (command === "finish") {
      brush.commit();
      finish();
    } else if (command === "undo") {
      if (!brush.stepBack()) return;
    } else if (command === "smaller" || command === "larger") {
      if (tool === "waist") return;
      resize(command === "larger" ? BRUSH_STEP : 1 / BRUSH_STEP);
    } else if (command === "remove") {
      const selected = tool === "local" ? store.localSelected : store.retouchSelected;
      if (selected === null) return;
      if (tool === "local") store.removeLocal(selected);
      else store.removeRetouch(selected);
    } else if (command === "marks") {
      if (tool === "local") store.toggleLocalShown();
      else setPinsHidden((on) => !on);
    } else return;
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
