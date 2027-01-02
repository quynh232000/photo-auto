/**
 * @module modules/develop/lib/auto-edit
 * Hai cách chỉnh nhanh: tự động chỉnh sáng cả ảnh, và cân bằng trắng theo một điểm người dùng bấm. Cả hai chỉ đặt
 * giá trị cho thanh trượt sẵn có, ghi một mốc Hoàn tác. Các ảnh đang chỉnh cùng đổi theo như khi kéo chính những thanh đó.
 */
import {
  type AutoTone,
  autoTone,
  averageAt,
  type EditRecipe,
  neutralOffsets,
} from "@photo-auto/gl-pipeline";
import { useDevelopStore } from "../store/develop.store";

/** Cạnh dài ảnh đọc về để tự động chỉnh sáng (px). */
const AUTO_EDGE = 256;
/** Cạnh dài ảnh đọc về để hút màu (px), và nửa cạnh ô lấy trung bình trên đó: trung hoà nhiễu mà vẫn trúng vật nhỏ. */
const PICK_EDGE = 1024;
const PICK_RADIUS = 2;
/** Kênh sáng nhất vượt mức này (1 = cảm biến bão hoà) thì màu thật đã mất. */
const CLIPPED = 0.97;
/** Kênh tối nhất dưới mức này thì màu chủ yếu là nhiễu. */
const TOO_DARK = 0.002;

/** Kết quả của {@link applyAutoTone}: đã chỉnh, ảnh đã ổn nên không đổi gì, hoặc chưa có ảnh. */
export type AutoResult = "changed" | "fine" | "no-image";

/** Tự động chỉnh sáng ảnh đang mở. */
export function applyAutoTone(): AutoResult {
  const { readScene, recipe, updateRecipe } = useDevelopStore.getState();
  const scene = readScene?.(AUTO_EDGE);
  if (!scene) return "no-image";
  const tone = autoTone(scene, recipe);
  const same = (Object.keys(tone) as (keyof AutoTone)[]).every(
    (key) => tone[key] === recipe.basic[key],
  );
  if (same) return "fine";
  const set = (p: EditRecipe) => ({ ...p, basic: { ...p.basic, ...tone } });
  updateRecipe(set, "Tự động chỉnh sáng", true, "shift");
  return "changed";
}

/**
 * Cân bằng trắng để điểm vừa bấm thành trung tính.
 * @param u vị trí ngang trên ảnh chưa cắt, 0..1
 * @param v vị trí dọc trên ảnh chưa cắt, 0..1
 * @returns lý do không dùng được điểm đó, hiện cho người dùng; `null` khi đã chỉnh
 */
export function pickWhite(u: number, v: number): string | null {
  const { readScene, recipe, updateRecipe } = useDevelopStore.getState();
  const scene = readScene?.(PICK_EDGE);
  if (!scene) return "Chưa đọc được ảnh. Chờ ảnh mở xong rồi thử lại.";
  const rgb = averageAt(scene, u, v, PICK_RADIUS);
  if (!rgb) return "Điểm đó nằm ngoài ảnh.";
  if (Math.max(...rgb) > CLIPPED) return "Chỗ này cháy sáng nên mất màu. Chọn chỗ trắng dịu hơn.";
  if (Math.min(...rgb) < TOO_DARK) return "Chỗ này tối quá. Chọn chỗ sáng hơn.";
  const offsets = neutralOffsets(recipe, rgb);
  updateRecipe(
    (p) => ({ ...p, basic: { ...p.basic, ...offsets } }),
    "Cân bằng trắng theo điểm chọn",
    true,
    "shift",
  );
  return null;
}
