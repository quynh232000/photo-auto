/**
 * @module modules/batch-edit/components/parts-menu
 * Bảng chọn những phần chỉnh sửa được mang sang ảnh khác, mở từ nút đứng cạnh nút Dán hoặc Áp.
 */
import type { ReactNode } from "react";
import { Popover } from "@/core/ui";
import { PARTS } from "../lib/parts";
import { usePartsStore } from "../store/parts.store";

/** Thuộc tính của {@link PartsMenu}. */
export interface PartsMenuProps {
  /**
   * Nút mở bảng.
   * @param toggle gắn vào `onClick` của nút
   * @param open bảng đang mở
   */
  trigger: (toggle: () => void, open: boolean) => ReactNode;
  /** Mép bảng thẳng hàng với mép nào của nút. */
  align?: "left" | "right";
}

/** Nút kèm bảng chọn phần mang theo. */
export function PartsMenu({ trigger, align }: PartsMenuProps) {
  const parts = usePartsStore((s) => s.parts);
  const toggle = usePartsStore((s) => s.toggle);
  return (
    <Popover trigger={trigger} align={align} label="Phần chỉnh sửa mang theo" className="w-[296px]">
      <p className="px-3 pt-2.5 pb-1 text-[12px] leading-4 text-neutral-500">
        Mang những phần này sang ảnh khác
      </p>
      <ul className="px-1.5">
        {PARTS.map(({ part, label, hint }) => (
          <li key={part}>
            <label className="hover:bg-raised flex cursor-pointer items-start gap-2 rounded-md px-1.5 py-1">
              <input
                type="checkbox"
                checked={parts.includes(part)}
                onChange={() => toggle(part)}
                className="mt-0.5"
              />
              <span className="min-w-0">
                <span className="block text-[13px] leading-[18px] text-neutral-100">{label}</span>
                <span className="block text-[11.5px] leading-4 text-neutral-500">{hint}</span>
              </span>
            </label>
          </li>
        ))}
      </ul>
      <p className="mt-1.5 border-t border-neutral-800 px-3 py-2 text-[11.5px] leading-4 text-neutral-500">
        Vật đã xoá, bóp eo, vùng tự vẽ và mức da từng người luôn ở lại ảnh của nó.
      </p>
    </Popover>
  );
}
