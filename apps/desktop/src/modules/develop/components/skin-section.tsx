/**
 * @module modules/develop/components/skin-section
 * Mục "Da" ở panel phải: làm mịn da và đều màu da. Chỉ tác động lên da của những người có khuôn mặt trong ảnh;
 * mắt, môi, tóc và áo được giữ nguyên.
 *
 * Vùng da do AI tìm một lần cho mỗi ảnh (khoảng một giây ở lần đầu). Rê chuột vào mục này đã bắt đầu tìm, nên khi
 * kéo thanh trượt thường không phải chờ.
 */
import { type EditRecipe, type SkinRetouch, skinOf } from "@photo-auto/gl-pipeline";
import { useEffect, useRef } from "react";
import { Button, SliderRow } from "@/core/ui";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";

/** Thuộc tính của {@link SkinSection}. */
export interface SkinSectionProps {
  /** Recipe đang chỉnh. */
  recipe: EditRecipe;
  /** Bắt đầu một thao tác kéo (ghi mốc Hoàn tác). */
  onCommitStart: () => void;
  /** Sửa recipe. */
  onEdit: (updater: (prev: EditRecipe) => EditRecipe, label: string) => void;
  /** Mở hộp thoại áp mức da của ảnh này cho nhiều ảnh. */
  onApplyToMany: () => void;
}

/** Rê chuột lâu chừng này trong mục thì mới tìm vùng da (ms), để lướt ngang qua không bắt máy làm việc. */
const HOVER_MS = 200;

const SLIDERS: ReadonlyArray<{ key: keyof SkinRetouch; label: string; hint: string }> = [
  {
    key: "smooth",
    label: "Làm mịn",
    hint: "Giảm vết thâm, nếp loang và lỗ chân lông; giữ nốt ruồi và đường nét của mặt.",
  },
  {
    key: "even",
    label: "Đều màu",
    hint: "Giảm mảng đỏ, vàng không đều trên da; giữ má hồng.",
  },
];

/** Mục chỉnh da. */
export function SkinSection({ recipe, onCommitStart, onEdit, onApplyToMany }: SkinSectionProps) {
  const status = useDevelopStore((s) => s.skinStatus);
  const requestSkin = useDevelopStore((s) => s.requestSkin);
  const hover = useRef(0);
  useEffect(() => () => window.clearTimeout(hover.current), []);

  const skin = skinOf(recipe);
  const set = (change: Partial<SkinRetouch>, label: string) =>
    onEdit((p) => ({ ...p, skin: { ...skinOf(p), ...change } }), label);

  return (
    <CollapsibleSection
      title="Da"
      modified={skin.smooth > 0 || skin.even > 0}
      trailing={status.state === "loading" && <Searching />}
      onReset={() => {
        onCommitStart();
        set({ smooth: 0, even: 0 }, "Đặt lại Da");
      }}
    >
      <div
        className="flex flex-col gap-1.5"
        onPointerEnter={() => {
          // Lần trước lỗi thì để người dùng tự bấm Thử lại.
          if (status.state === "idle") hover.current = window.setTimeout(requestSkin, HOVER_MS);
        }}
        onPointerLeave={() => window.clearTimeout(hover.current)}
      >
        {SLIDERS.map(({ key, label, hint }) => (
          <SliderRow
            key={key}
            label={label}
            hint={hint}
            value={skin[key]}
            min={0}
            max={100}
            onCommitStart={onCommitStart}
            onChange={(v) => set({ [key]: v }, `${label} da ${v}`)}
            onReset={() => {
              onCommitStart();
              set({ [key]: 0 }, `Đặt lại ${label.toLowerCase()} da`);
            }}
          />
        ))}
      </div>
      {status.state === "no-face" ? (
        <p role="status" className="mt-2 text-[12px] leading-4 text-neutral-400">
          Ảnh này không có khuôn mặt đủ rõ nên không có da để chỉnh.
        </p>
      ) : status.state === "error" ? (
        <div role="alert" className="mt-2 flex flex-col items-start gap-2">
          <p className="w-full text-[12px] leading-4 [overflow-wrap:anywhere] text-red-300 select-text">
            Không tìm được vùng da: {status.message}
          </p>
          <Button onClick={requestSkin}>Thử lại</Button>
        </div>
      ) : null}
      <Button className="mt-2.5 w-full" onClick={onApplyToMany}>
        Áp cho nhiều ảnh…
      </Button>
    </CollapsibleSection>
  );
}

/**
 * Báo đang tìm da, nằm trên thanh tiêu đề để các mục bên dưới không bị đẩy đi khi đang kéo. Hiện chậm một nhịp
 * để không nháy khi vùng da đã có sẵn.
 */
function Searching() {
  return (
    <span
      role="status"
      className="flex items-center gap-1.5 text-[11.5px] leading-4 text-neutral-400 transition-opacity delay-150 duration-150 starting:opacity-0"
    >
      <span className="border-t-lamp-500 h-3 w-3 shrink-0 animate-spin rounded-full border-2 border-neutral-700" />
      Đang tìm vùng da…
    </span>
  );
}
