/**
 * @module modules/develop/components/skin-overlay
 * Vòng tròn quanh từng khuôn mặt khi đang chỉnh da từng người, khít khung ảnh đang hiện: bấm vào ai thì hai thanh trượt
 * ở mục Da chỉnh người đó.
 *
 * Vòng chỉ hiện khi con trỏ ở trên ảnh, nên lúc kéo thanh trượt da không bị gì che. Rê chuột vào ảnh đại diện ở mục Da
 * thì riêng vòng của người đó hiện lên. Kéo để di chuyển và nhấp đúp để phóng to vẫn chạy khi con trỏ nằm trên vòng.
 */
import { type CropRect, type SkinPlace, skinOf } from "@photo-auto/gl-pipeline";
import { type MouseEvent, type PointerEvent, useMemo } from "react";
import type { Size } from "../lib/crop-geometry";
import { viewTransform } from "../lib/retouch-geometry";
import { leftToRight, levelOf } from "../lib/skin-people";
import { useDevelopStore } from "../store/develop.store";

/** Thuộc tính của {@link SkinOverlay}. */
export interface SkinOverlayProps {
  /** Các khuôn mặt của ảnh. */
  place: SkinPlace;
  /** Kích thước cả ảnh (px ảnh làm việc). */
  size: Size;
  /** Phần ảnh đang hiện, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần đang hiện (px ảnh làm việc). */
  content: Size;
  /** Tỉ lệ hiển thị (px màn hình trên mỗi px ảnh làm việc). */
  scale: number;
  /** Nhấp đúp, như trên ảnh. */
  onDoubleClick: (e: MouseEvent<HTMLElement>) => void;
}

/** Đường kính vòng, theo cỡ mặt. */
const RING = 1.4;
/** Vòng không nhỏ hơn mức này trên màn hình (px), để mặt ở xa vẫn bấm trúng. */
const MIN_RING = 26;
/** Con trỏ đi quá chừng này (px) giữa lúc nhấn và thả là kéo ảnh, không phải bấm. */
const CLICK_SLOP = 4;

/** Lớp phủ chọn người. */
export function SkinOverlay({
  place,
  size,
  crop,
  content,
  scale,
  onDoubleClick,
}: SkinOverlayProps) {
  const recipe = useDevelopStore((s) => s.recipe);
  const selected = useDevelopStore((s) => s.skinFace);
  const pointed = useDevelopStore((s) => s.skinPointed);
  const selectSkinFace = useDevelopStore((s) => s.selectSkinFace);
  const view = useMemo(() => viewTransform(crop, size), [crop, size]);
  // Mặt lớn trước, để vòng của mặt nhỏ nằm trên và luôn bấm được.
  const faces = useMemo(() => leftToRight(place).sort((a, b) => a.index - b.index), [place]);
  const skin = skinOf(recipe);

  /** Vùng xem giữ con trỏ để kéo ảnh, nên `click` không về tới vòng: tự nhận ra cú bấm từ lúc nhấn và thả. */
  const press = (index: number) => (e: PointerEvent) => {
    if (e.button !== 0) return;
    const { clientX, clientY, pointerId } = e;
    const stop = new AbortController();
    const release = (up: globalThis.PointerEvent) => {
      if (up.pointerId !== pointerId) return;
      stop.abort();
      const moved = Math.hypot(up.clientX - clientX, up.clientY - clientY);
      if (up.type === "pointerup" && moved <= CLICK_SLOP) selectSkinFace(index);
    };
    window.addEventListener("pointerup", release, { signal: stop.signal });
    window.addEventListener("pointercancel", release, { signal: stop.signal });
  };

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: chỉ chuyển tiếp cú nhấp đúp rơi vào vòng
    <div
      data-skin-overlay
      className="pointer-events-none absolute inset-0 overflow-hidden"
      onDoubleClick={onDoubleClick}
    >
      {faces.map(({ face, index, number }) => {
        const [x, y] = view.toView([face.at[0] * size.width, face.at[1] * size.height]);
        const ring = Math.max(
          RING * face.size * Math.max(size.width, size.height),
          MIN_RING / scale,
        );
        if (x < 0 || y < 0 || x > content.width || y > content.height) return null;
        const level = levelOf(skin, face, place);
        const active = index === selected;
        return (
          <button
            key={index}
            type="button"
            aria-label={`Người ${number}`}
            aria-pressed={active}
            title={`Người ${number}: Làm mịn ${Math.round(level.smooth)}, Đều màu ${Math.round(level.even)}${level.own ? " (mức riêng)" : ""}`}
            onPointerDown={press(index)}
            onClick={(e) => {
              // Bấm bằng bàn phím; chuột đã xử lý ở trên.
              if (e.detail === 0) selectSkinFace(index);
            }}
            className={`pointer-events-auto absolute aspect-square -translate-x-1/2 -translate-y-1/2 cursor-pointer rounded-full border-2 shadow-[0_0_0_1px_rgba(0,0,0,0.45),inset_0_0_0_1px_rgba(0,0,0,0.45)] transition-[opacity,border-color] duration-150 group-hover/stage:opacity-100 focus-visible:opacity-100 ${
              pointed === index ? "opacity-100" : "opacity-0"
            } ${active ? "border-lamp-400" : "border-white/70 hover:border-white"}`}
            style={{
              left: `${(100 * x) / content.width}%`,
              top: `${(100 * y) / content.height}%`,
              width: `${(100 * ring) / content.width}%`,
            }}
          >
            <span
              className={`absolute -bottom-0.5 left-1/2 flex h-4 min-w-4 -translate-x-1/2 translate-y-1/2 items-center justify-center rounded-full px-1 text-[10.5px] leading-none font-medium tabular-nums shadow-[0_0_0_1px_rgba(0,0,0,0.45)] ${
                active ? "bg-lamp-400 text-neutral-950" : "bg-neutral-800 text-neutral-100"
              }`}
            >
              {number}
            </span>
          </button>
        );
      })}
    </div>
  );
}
