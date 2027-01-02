/**
 * @module modules/develop/lib/parts
 * Mang chỉnh sửa sang ảnh khác theo từng phần (thuần hàm): dán, áp preset, chỉnh cùng lúc nhiều ảnh. Cùng quy tắc với
 * `crates/pa-color/src/parts.rs` (05-pipeline-spec §3.1); đổi một bên là phải đổi bên kia.
 */
import {
  type BasicAdjust,
  defaultRecipe,
  type EditRecipe,
  effectsOf,
  gradeOf,
  isLocalActive,
  type LocalArea,
  localOf,
  MAX_LOCAL_AREAS,
  normalizedTemp,
  skinOf,
  withEffects,
  withGrade,
  withLocal,
} from "@photo-auto/gl-pipeline";
import { deepEqual } from "@/core/lib/deep-equal";
import { type EditPart, PARTS } from "@/modules/batch-edit";
import { mired, shiftMired, temperatureOf } from "./temperature";

/** Các số của `basic` thuộc từng phần. */
const BASIC_KEYS: Partial<Record<EditPart, readonly (keyof BasicAdjust)[]>> = {
  exposure: ["exposure"],
  white_balance: ["temp_offset", "tint_offset"],
  tone: ["contrast", "highlights", "shadows", "whites", "blacks"],
  color: ["vibrance", "saturation"],
};

/**
 * Recipe với các phần `parts` y hệt của `from`, mọi thứ khác giữ nguyên. Tên preset đi cùng khi có cả tông lẫn màu.
 * @param own recipe nhận
 * @param from recipe nguồn
 * @param parts những phần cần chép
 */
export function setParts(
  own: EditRecipe,
  from: EditRecipe,
  parts: readonly EditPart[],
): EditRecipe {
  const has = (part: EditPart) => parts.includes(part);
  const basic = { ...own.basic };
  for (const key of parts.flatMap((part) => BASIC_KEYS[part] ?? [])) basic[key] = from.basic[key];
  let next: EditRecipe = { ...own, basic };
  if (has("tone")) next.tone_curve = from.tone_curve;
  if (has("color")) {
    next.hsl = from.hsl;
    next.lut_ref = from.lut_ref;
    next = withGrade(next, gradeOf(from));
  }
  if (has("effects")) next = withEffects(next, effectsOf(from));
  if (has("skin")) {
    const { smooth, even } = skinOf(from);
    next.skin = { ...skinOf(own), smooth, even };
  }
  if (has("areas")) next = withLocal(next, localOf(from));
  if (has("crop")) next.crop = from.crop;
  if (has("tone") && has("color")) {
    const { preset_ref: _, ...rest } = next;
    next = from.preset_ref ? { ...rest, preset_ref: from.preset_ref } : rest;
  }
  return next;
}

/** Hai ảnh lệch tỉ lệ khung hình tới mức này vẫn dùng chung khung cắt được; khớp `batch_edit.rs`. */
const MAX_ASPECT_DIFF = 0.01;

/**
 * Hai ảnh có dùng chung khung cắt được không: phải cùng chiều và cùng tỉ lệ.
 * @param a tỉ lệ của ảnh nguồn (`aspectOf`)
 * @param b tỉ lệ của ảnh nhận
 */
export const sharesCrop = (a: number | null, b: number | null) =>
  a !== null && b !== null && Math.abs(b / a - 1) <= MAX_ASPECT_DIFF;

/** Vùng dùng được cho ảnh khác: Người hoặc Nền chưa tô cọ, vì mỗi ảnh tự tìm người của nó. */
const isPortable = ({ shape, strokes }: LocalArea) =>
  shape.kind === "person" && strokes.length === 0;

/** Các vùng của `own` sau khi nhận những vùng Người, Nền đang chỉnh của `from` thay cho vùng cùng loại. */
function areasWithPeopleOf(own: EditRecipe, from: EditRecipe): readonly LocalArea[] {
  const carried = localOf(from).filter((a) => isPortable(a) && isLocalActive(a));
  if (carried.length === 0) return localOf(own);
  const rest = localOf(own)
    .filter((a) => !isPortable(a))
    .slice(0, MAX_LOCAL_AREAS - carried.length);
  // Chép về chính ảnh nguồn sau khi đã tô thêm vùng đó: hai vùng không được trùng định danh.
  const free = (id: string): string => (rest.some((a) => a.id === id) ? free(`${id}+`) : id);
  return [...rest, ...carried.map((a) => ({ ...a, id: free(a.id) }))];
}

/**
 * Nhiệt độ chỉnh tay (K) để `own` ấm lên bằng mức `from` đã ấm lên so với nền của nó: nền của hai ảnh có thể khác nhau
 * sau khi cân theo cảnh.
 */
function matchingTempOffset(own: EditRecipe, from: EditRecipe): number {
  const [base, fromBase] = [normalizedTemp(own), normalizedTemp(from)];
  if (base === fromBase) return from.basic.temp_offset;
  const moved = mired(temperatureOf(from)) - mired(fromBase);
  return Math.round(shiftMired(base, moved) - base);
}

/**
 * Recipe của một ảnh sau khi nhận các phần đã chọn của ảnh khác hoặc của preset, sửa lại cho hợp với ảnh đó.
 * @param own recipe của ảnh nhận
 * @param from recipe nguồn
 * @param parts những phần mang theo
 */
export function takeParts(
  own: EditRecipe,
  from: EditRecipe,
  parts: readonly EditPart[],
): EditRecipe {
  const effects = effectsOf(from);
  const fitted: EditRecipe = {
    ...from,
    basic: { ...from.basic, temp_offset: matchingTempOffset(own, from) },
    // Nhiễu nhiều hay ít là tuỳ từng ảnh: nguồn không khử nhiễu thì ảnh giữ mức của mình.
    effects: { ...effects, denoise: effects.denoise || effectsOf(own).denoise },
    local: [...areasWithPeopleOf(own, from)],
  };
  return setParts(own, fitted, parts);
}

const UNTOUCHED = defaultRecipe();

/** Những phần mà recipe này có chỉnh sửa mang sang ảnh khác được. */
export const editedParts = (recipe: EditRecipe): EditPart[] =>
  PARTS.map(({ part }) => part).filter(
    (part) => !deepEqual(takeParts(UNTOUCHED, recipe, [part]), UNTOUCHED),
  );
