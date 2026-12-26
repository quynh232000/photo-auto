/**
 * @module modules/develop/components/skin-people-picker
 * Hàng ảnh đại diện những người trong ảnh, từ trái sang phải, để chọn người cần chỉnh da. Chấm màu ở góc: người này có
 * mức riêng. Rê chuột thì vòng tròn của người đó hiện trên ảnh lớn.
 */
import type { SkinPlace, SkinRetouch } from "@photo-auto/gl-pipeline";
import { useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { levelOf, type NamedFace, portraitStyle } from "../lib/skin-people";
import { useDevelopStore } from "../store/develop.store";

/** Thuộc tính của {@link SkinPeople}. */
export interface SkinPeopleProps {
  /** Ảnh và các khuôn mặt; `null` khi chưa tìm xong. */
  place: SkinPlace | null;
  /** Các khuôn mặt của `place` từ trái sang. */
  faces: readonly NamedFace[];
  /** Phần chỉnh da của recipe. */
  skin: SkinRetouch;
  /** Mã băm của ảnh; `null` khi chưa biết. */
  fileHash: string | null;
}

/** JPEG xem trước lệch tỉ lệ khung quá mức này so với ảnh thì không cắt được khuôn mặt từ nó (máy đã tự cắt 16:9). */
const MAX_ASPECT_DIFF = 0.02;

/** Hàng chọn người. */
export function SkinPeople({ place, faces, skin, fileHash }: SkinPeopleProps) {
  const selected = useDevelopStore((s) => s.skinFace);
  const selectSkinFace = useDevelopStore((s) => s.selectSkinFace);
  const pointSkinFace = useDevelopStore((s) => s.pointSkinFace);
  // Cao bằng nhau lúc đang chờ và lúc đã có một hàng, để thanh trượt không nhảy.
  return (
    // biome-ignore lint/a11y/useSemanticElements: `fieldset` không nhận `overflow` và `flex` đúng trên WebView2
    <div
      role="group"
      aria-label="Chọn người"
      className="-mx-1 mb-2 flex max-h-[144px] min-h-12 flex-wrap content-start gap-1 overflow-y-auto p-1"
    >
      {place
        ? faces.map(({ face, index, number }) => {
            const on = index === selected;
            const { own } = levelOf(skin, face, place);
            return (
              <button
                key={index}
                type="button"
                aria-pressed={on}
                aria-label={`Người ${number}${own ? ", có mức riêng" : ""}`}
                title={`Người ${number} từ trái sang`}
                onClick={() => selectSkinFace(index)}
                onPointerEnter={() => pointSkinFace(index)}
                onPointerLeave={() => pointSkinFace(null)}
                className={`relative h-10 w-10 shrink-0 rounded-full border-2 p-px transition-colors ${
                  on ? "border-lamp-400" : "border-transparent hover:border-neutral-500"
                }`}
              >
                <span className="bg-well relative flex h-full w-full items-center justify-center overflow-hidden rounded-full text-[12px] text-neutral-300 tabular-nums">
                  {number}
                  {fileHash ? <Portrait place={place} face={face} fileHash={fileHash} /> : null}
                </span>
                {own ? (
                  <span className="bg-lamp-400 border-panel absolute -right-0.5 -bottom-0.5 h-3 w-3 rounded-full border-2" />
                ) : null}
              </button>
            );
          })
        : null}
    </div>
  );
}

/** Khuôn mặt cắt từ JPEG xem trước, phủ lên số thứ tự khi tải xong. */
function Portrait({
  place,
  face,
  fileHash,
}: { place: SkinPlace; fileHash: string } & Pick<NamedFace, "face">) {
  const [usable, setUsable] = useState(false);
  return (
    <img
      src={paAssetUrl("previews", fileHash)}
      alt=""
      draggable={false}
      onLoad={({ currentTarget: { naturalWidth, naturalHeight } }) => {
        const ratio = (naturalWidth * place.height) / (naturalHeight * place.width);
        setUsable(Math.abs(ratio - 1) <= MAX_ASPECT_DIFF);
      }}
      style={portraitStyle(face, place)}
      className={`absolute max-w-none transition-opacity duration-150 ${usable ? "opacity-100" : "opacity-0"}`}
    />
  );
}
