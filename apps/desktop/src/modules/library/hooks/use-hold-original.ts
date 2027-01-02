/**
 * @module modules/library/hooks/use-hold-original
 * Giữ phím để xem ảnh gốc, ở lưới cũng như ở ảnh xem lớn; thả phím ra thì về lại bản đã chỉnh.
 */
import { useEffect } from "react";
import { isTyping, pressed } from "@/core/hotkeys";
import { LIBRARY_COMMANDS } from "../lib/shortcuts";
import { useLibraryStore } from "../store/library.store";

const { original } = LIBRARY_COMMANDS;

/**
 * Bắt phím xem ảnh gốc. Gọi một lần ở gốc màn Thư viện.
 * @param enabled đã mở dự án
 */
export function useHoldOriginal(enabled: boolean): void {
  useEffect(() => {
    if (!enabled) return;
    const { setShowOriginal } = useLibraryStore.getState();
    /** Phím đang giữ (`KeyboardEvent.code`): thả thêm `Shift` hay phím khác thì chưa phải là thả nó. */
    let held: string | null = null;
    const release = () => {
      if (held === null) return;
      held = null;
      setShowOriginal(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (held !== null || isTyping(e.target) || !pressed(e, { original })) return;
      held = e.code;
      setShowOriginal(true);
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === held) release();
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", release);
      release();
    };
  }, [enabled]);
}
