/**
 * @module modules/normalize/hooks/use-scene-shortcuts
 * Bắt phím của màn Cảnh. Lệnh và phím mặc định khai báo ở `lib/shortcuts`; người dùng đổi được.
 */
import { useEffect, useEffectEvent } from "react";
import { hasModifier, pressed, sliderOwns } from "@/core/hotkeys";
import { SCENE_COMMANDS } from "../lib/shortcuts";

/** Việc của từng phím (`lib/shortcuts`); thiếu hàm nào thì phím đó không làm gì. */
export interface SceneShortcuts {
  /** `↑` / `↓`: chuyển cảnh. */
  onStepScene: (step: -1 | 1) => void;
  /** `←` / `→`: chuyển ảnh đang trỏ. */
  onStepPhoto: (step: -1 | 1) => void;
  /** Đổi trước / sau khi cân. */
  onToggleBefore: () => void;
  /** Khoá hoặc mở khoá cảnh. */
  onToggleLock?: () => void;
  /** Tách cảnh từ ảnh đang trỏ. */
  onSplit?: () => void;
  /** Lấy ảnh đang trỏ làm màu da chuẩn. */
  onReference?: () => void;
  /** Mở ảnh đang trỏ ở Chỉnh màu. */
  onDevelop?: () => void;
  /** `Esc`: bỏ chọn. */
  onEscape: () => void;
}

/** Đang ở trong một ô mà phím có nghĩa riêng: ô nhập liệu, danh sách chọn, thanh trượt (mũi tên). */
function belongsToControl(e: KeyboardEvent): boolean {
  const { target } = e;
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement) return true;
  if (!(target instanceof HTMLInputElement)) return false;
  return target.type !== "range" || sliderOwns(e);
}

/** Gắn phím tắt khi màn đang hiện. */
export function useSceneShortcuts(shortcuts: SceneShortcuts): void {
  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (belongsToControl(e)) return;
    // Nút đang focus giữ phím Enter của nó; ô ảnh (`data-photo`) thì không, để Enter mở ảnh.
    const onButton = e.target instanceof HTMLButtonElement && !e.target.dataset.photo;
    if (e.key === "Enter" && onButton) return;
    const actions: Record<keyof typeof SCENE_COMMANDS, (() => void) | undefined> = {
      before: shortcuts.onToggleBefore,
      lock: shortcuts.onToggleLock,
      split: shortcuts.onSplit,
      reference: shortcuts.onReference,
      develop: shortcuts.onDevelop,
    };
    const fixed: Record<string, () => void> = {
      ArrowUp: () => shortcuts.onStepScene(-1),
      ArrowDown: () => shortcuts.onStepScene(1),
      ArrowLeft: () => shortcuts.onStepPhoto(-1),
      ArrowRight: () => shortcuts.onStepPhoto(1),
      Escape: shortcuts.onEscape,
    };
    const command = pressed(e, SCENE_COMMANDS);
    const action = command ? actions[command] : hasModifier(e) ? undefined : fixed[e.key];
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
