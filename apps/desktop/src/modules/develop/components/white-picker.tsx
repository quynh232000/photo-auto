/**
 * @module modules/develop/components/white-picker
 * Ống hút cân bằng trắng: phủ lên ảnh, bấm vào chỗ đáng lẽ phải trắng hoặc xám thì cả ảnh được cân theo. Xong là tự
 * đóng; điểm không dùng được thì nói lý do và cho bấm lại. `Esc` hoặc phím đã mở nó (`I`) để thôi.
 */
import type { CropRect } from "@photo-auto/gl-pipeline";
import { type PointerEvent, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { hasModifier, pressed } from "@/core/hotkeys";
import { Button } from "@/core/ui";
import { pickWhite } from "../lib/auto-edit";
import type { Size } from "../lib/crop-geometry";
import { viewTransform } from "../lib/retouch-geometry";
import { DEVELOP_COMMANDS } from "../lib/shortcuts";
import { useDevelopStore } from "../store/develop.store";

/** Thuộc tính của {@link WhitePicker}. */
export interface WhitePickerProps {
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Nơi đặt dòng hướng dẫn: khung ngoài của vùng xem, để không trôi theo ảnh khi phóng to. */
  hintHost: HTMLElement | null;
}

/** Con trỏ đi quá chừng này (px) giữa lúc nhấn và thả là kéo ảnh, không phải bấm. */
const CLICK_SLOP = 4;

/** Lớp phủ của ống hút cân bằng trắng. */
export function WhitePicker({ size, crop, content, hintHost }: WhitePickerProps) {
  const finish = useDevelopStore((s) => s.finishWhite);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const close = e.key === "Escape" && !hasModifier(e);
      if (!close && !pressed(e, { white: DEVELOP_COMMANDS.white })) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      finish();
    };
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () => window.removeEventListener("keydown", onKeyDown, { capture: true });
  }, [finish]);

  /** Vùng xem giữ con trỏ để kéo ảnh, nên `click` không về tới đây: tự nhận ra cú bấm từ lúc nhấn và thả. */
  const press = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    const { clientX, clientY, pointerId } = e;
    const box = e.currentTarget.getBoundingClientRect();
    const stop = new AbortController();
    const release = (up: globalThis.PointerEvent) => {
      if (up.pointerId !== pointerId) return;
      stop.abort();
      if (up.type !== "pointerup") return;
      if (Math.hypot(up.clientX - clientX, up.clientY - clientY) > CLICK_SLOP) return;
      const [x, y] = viewTransform(crop, size).toImage([
        ((clientX - box.left) / box.width) * content.width,
        ((clientY - box.top) / box.height) * content.height,
      ]);
      const failure = pickWhite(x / size.width, y / size.height);
      setProblem(failure);
      if (failure === null) finish();
    };
    window.addEventListener("pointerup", release, { signal: stop.signal });
    window.addEventListener("pointercancel", release, { signal: stop.signal });
  };

  const hint = (
    <div className="pointer-events-none absolute inset-x-0 top-3 z-10 flex justify-center px-4">
      <div
        role="status"
        className="bg-bar/95 pointer-events-auto flex max-w-2xl items-center gap-3 rounded-lg py-1.5 pr-1.5 pl-3.5 text-[12.5px] text-neutral-200 shadow-lg"
      >
        {problem ? (
          <span className="text-amber-300">{problem}</span>
        ) : (
          <span>Bấm vào chỗ phải là màu trắng hoặc xám: váy cưới, áo sơ mi, khăn bàn…</span>
        )}
        <Button onClick={finish} title="Esc">
          Thôi
        </Button>
      </div>
    </div>
  );

  return (
    <>
      <div
        data-white-picker
        onPointerDown={press}
        className="absolute inset-0 cursor-crosshair touch-none"
      />
      {hintHost ? createPortal(hint, hintHost) : null}
    </>
  );
}
