/**
 * @module core/lib/recipe-clipboard
 * Chỉnh sửa đang sao chép, dùng chung để dán ở màn Chỉnh màu và Thư viện mà không cần các module domain import chéo
 * nhau.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";

/** Chỉnh sửa đã sao chép từ một ảnh. */
export interface CopiedEdits {
  /** Recipe của ảnh đó. */
  recipe: EditRecipe;
  /**
   * Chiều rộng chia chiều cao của ảnh đó sau khi xoay đúng chiều, để biết ảnh nào dùng chung được khung cắt; `null`
   * khi không biết.
   */
  aspect: number | null;
}

let copied: CopiedEdits | null = null;
const listeners = new Set<() => void>();

/** Giữ một bản sao sâu của chỉnh sửa, thay cho bản đang giữ. */
export function copyEdits(edits: CopiedEdits): void {
  copied = structuredClone(edits);
  for (const fn of listeners) fn();
}

/** Chỉnh sửa đang giữ; `null` khi chưa sao chép gì. */
export const getCopiedEdits = (): CopiedEdits | null => structuredClone(copied);

/**
 * Nghe lúc có bản sao chép mới.
 * @returns hàm thôi nghe
 */
export function subscribeCopiedEdits(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
