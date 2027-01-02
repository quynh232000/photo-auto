/**
 * @module modules/develop/hooks/use-group-apply
 * Áp chỉnh sửa của ảnh đang mở cho các ảnh khác trong nhóm. Rust ghi mọi ảnh trong một giao dịch, rồi store nhận kết quả
 * thành một bước Hoàn tác; kết quả hiện ở thẻ của module Áp hàng loạt.
 */
import { unchangedText, useApplyEdits, usePartsStore } from "@/modules/batch-edit";
import { aspectOf } from "../lib/photo-source";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";
import { readRecipes } from "./use-companions";

/**
 * Lệnh áp cho nhóm, mang theo những phần người dùng đã chọn.
 * @param flush lưu mọi chỉnh sửa đang chờ
 * @param onNotice báo khi không ảnh nào đổi hoặc không áp được
 */
export function useGroupApply(flush: () => Promise<void>, onNotice: (message: string) => void) {
  const { mutateAsync, isPending } = useApplyEdits();

  /**
   * Áp cho các ảnh.
   * @param photo ảnh đang mở
   * @param name tên hiện trong lịch sử của các ảnh nhận
   * @param photoIds các ảnh nhận
   */
  const apply = async (photo: DevelopPhoto, name: string, photoIds: readonly number[]) => {
    const { recipe } = useDevelopStore.getState();
    try {
      await flush();
      const before = await readRecipes(photoIds);
      const result = await mutateAsync({
        photoIds,
        source: { recipe, aspect: aspectOf(photo) },
        parts: usePartsStore.getState().parts,
        label: `Áp chỉnh sửa của ${name}`,
        onWritten: async () =>
          useDevelopStore.getState().recordBatch(before, await readRecipes(photoIds)),
      });
      if (result.changed === 0) onNotice(unchangedText(result));
    } catch (e) {
      onNotice(`Chưa áp được cho nhóm: ${e instanceof Error ? e.message : e}`);
    }
  };
  return { apply, applying: isPending };
}
