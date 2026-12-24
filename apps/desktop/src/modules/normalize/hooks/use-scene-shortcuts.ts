/**
 * @module modules/normalize/hooks/use-scene-shortcuts
 * Bắt phím của màn Cảnh. Mô tả phím cho bảng phím tắt nằm ở `lib/shortcuts`: đổi phím thì sửa cả hai.
 */
import { useEffect, useEffectEvent } from "react";

/** Việc của từng phím; thiếu hàm nào thì phím đó không làm gì. */
export interface SceneShortcuts {
  /** `↑` / `↓`: chuyển cảnh. */
  onStepScene: (step: -1 | 1) => void;
  /** `←` / `→`: chuyển ảnh đang trỏ. */
  onStepPhoto: (step: -1 | 1) => void;
  /** `\`: đổi trước / sau khi cân. */
  onToggleBefore: () => void;
  /** `L`: khoá hoặc mở khoá cảnh. */
  onToggleLock?: () => void;
  /** `S`: tách cảnh từ ảnh đang trỏ. */
  onSplit?: () => void;
  /** `R`: lấy ảnh đang trỏ làm màu da chuẩn. */
  onReference?: () => void;
  /** `D` / `Enter`: mở ảnh đang trỏ ở Chỉnh màu. */
  onDevelop?: () => void;
  /** `Esc`: bỏ chọn. */
  onEscape: () => void;
}

/** Đang ở trong một ô mà phím có nghĩa riêng: ô nhập liệu, danh sách chọn, thanh trượt (mũi tên). */
function belongsToControl(target: EventTarget | null, key: string): boolean {
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  if (!(target instanceof HTMLInputElement)) return false;
  return target.type !== "range" || key.startsWith("Arrow");
}

/** Gắn phím tắt khi màn đang hiện. */
export function useSceneShortcuts(shortcuts: SceneShortcuts): void {
  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey || belongsToControl(e.target, e.key)) return;
    // Nút đang focus giữ phím Enter của nó; ô ảnh (`data-photo`) thì không, để Enter mở ảnh.
    const onButton = e.target instanceof HTMLButtonElement && !e.target.dataset.photo;
    if (e.key === "Enter" && onButton) return;
    const actions: Record<string, (() => void) | undefined> = {
      ArrowUp: () => shortcuts.onStepScene(-1),
      ArrowDown: () => shortcuts.onStepScene(1),
      ArrowLeft: () => shortcuts.onStepPhoto(-1),
      ArrowRight: () => shortcuts.onStepPhoto(1),
      "\\": shortcuts.onToggleBefore,
      l: shortcuts.onToggleLock,
      s: shortcuts.onSplit,
      r: shortcuts.onReference,
      d: shortcuts.onDevelop,
      Enter: shortcuts.onDevelop,
      Escape: shortcuts.onEscape,
    };
    const action = actions[e.key.length === 1 ? e.key.toLowerCase() : e.key];
    if (!action) return;
    e.preventDefault();
    action();
  });

  useEffect(() => {
    const listener = (e: KeyboardEvent) => onKeyDown(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);
}
