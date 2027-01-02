/**
 * @module modules/edited-photo/api/recipe.api
 * Lệnh IPC đọc recipe đã lưu và LUT của dự án.
 */
import { command } from "@/core/ipc";
import type { LoadedCubeLut, StoredRecipe } from "../types";

/**
 * Lấy recipe hiện tại của nhiều ảnh, cùng thứ tự với `photoIds` (`null` nếu ảnh chưa có recipe).
 * @param photoIds định danh các ảnh
 */
export const getRecipes = (photoIds: readonly number[]) =>
  command<Array<StoredRecipe | null>>("develop_get_recipes", { photoIds });

/** Lượt đọc sắp gửi; `null` khi chưa ai hỏi. */
let nextRead: { ids: number[]; reply: Promise<Array<StoredRecipe | null>> } | null = null;

/** Mở một lượt đọc mới, gửi đi ngay khi mọi chỗ hỏi trong cùng nhịp đã ghi tên. */
function openRead() {
  const ids: number[] = [];
  const send = () => {
    nextRead = null;
    return getRecipes(ids);
  };
  return { ids, reply: Promise.resolve().then(send) };
}

/**
 * Lấy recipe hiện tại của ảnh (`null` nếu chưa có). Nhiều chỗ hỏi cùng lúc, như các ô của lưới ảnh, thì gộp thành một
 * lệnh.
 * @param photoId định danh ảnh
 */
export async function getRecipe(photoId: number): Promise<StoredRecipe | null> {
  nextRead ??= openRead();
  const { ids, reply } = nextRead;
  const index = ids.push(photoId) - 1;
  return (await reply)[index] ?? null;
}

/**
 * Đọc LUT trong kho của dự án theo `lut_ref.hash` (mở ảnh, áp preset, hoàn tác…).
 * @param hash hash nội dung dạng `sha256:<hex>`
 * @param name tên hiển thị (`lut_ref.name`), trả lại nguyên vẹn
 * @throws khi hash sai định dạng (recipe cũ `local:<tên>`) hoặc LUT không có trong dự án
 */
export const loadLut = (hash: string, name: string) =>
  command<LoadedCubeLut>("develop_load_lut", { hash, name });
