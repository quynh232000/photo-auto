/**
 * @module core/lib/selection
 * Vùng chọn trên một danh sách có thứ tự, theo thói quen của trình quản lý file: bấm để chọn một,
 * `Ctrl` + bấm để thêm hoặc bớt, `Shift` + bấm để chọn cả dải. Hàm thuần, trả vùng chọn mới.
 */

/** Vùng chọn: các mục được chọn và mục đang trỏ. */
export interface Selection {
  /** Id các mục được chọn. */
  selectedIds: number[];
  /** Mục đang trỏ: gốc của phím mũi tên và của lần chọn dải kế tiếp. */
  activeId: number | null;
}

/** Chưa chọn gì. */
export const NO_SELECTION: Selection = { selectedIds: [], activeId: null };

/** Chỉ chọn một mục. */
export function selectOne(id: number): Selection {
  return { selectedIds: [id], activeId: id };
}

/** Thêm một mục vào vùng chọn, hoặc bỏ nó ra nếu đã được chọn. */
export function toggleOne({ selectedIds }: Selection, id: number): Selection {
  const without = selectedIds.filter((x) => x !== id);
  return {
    selectedIds: without.length < selectedIds.length ? without : [...selectedIds, id],
    activeId: id,
  };
}

/**
 * Chọn mọi mục từ mục đang trỏ tới `id`.
 * @param selection vùng chọn hiện tại; chưa trỏ mục nào thì chỉ chọn `id`
 * @param orderedIds thứ tự đang hiển thị
 * @param id đầu kia của dải
 */
export function selectRange(
  { activeId }: Selection,
  orderedIds: readonly number[],
  id: number,
): Selection {
  const from = activeId === null ? -1 : orderedIds.indexOf(activeId);
  const to = orderedIds.indexOf(id);
  if (from < 0 || to < 0) return selectOne(id);
  return {
    selectedIds: orderedIds.slice(Math.min(from, to), Math.max(from, to) + 1),
    activeId: id,
  };
}

/**
 * Vùng chọn sau một lần bấm chuột, theo phím đang giữ.
 * @param selection vùng chọn hiện tại
 * @param orderedIds thứ tự đang hiển thị
 * @param id mục được bấm
 * @param e sự kiện chuột
 */
export function selectByClick(
  selection: Selection,
  orderedIds: readonly number[],
  id: number,
  e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean },
): Selection {
  if (e.shiftKey) return selectRange(selection, orderedIds, id);
  if (e.ctrlKey || e.metaKey) return toggleOne(selection, id);
  return selectOne(id);
}
