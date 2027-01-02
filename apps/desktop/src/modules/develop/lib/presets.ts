/**
 * @module modules/develop/lib/presets
 * Áp preset lên recipe, đổi độ đậm của preset đang dùng, và nhận ra ảnh đang dùng preset nào. Preset mang theo những
 * phần nào thì giống `EditPart::of_preset` ở Rust (05-pipeline-spec §3.1).
 */
import {
  type ColorGrade,
  defaultRecipe,
  type EditRecipe,
  effectsOf,
  type GradeZone,
  gradeOf,
  NO_EFFECTS,
  NO_GRADE,
  sampleToneCurve1024,
  type ToneCurve,
  withEffects,
  withGrade,
} from "@photo-auto/gl-pipeline";
import type { EditPart } from "@/modules/batch-edit";
import type { PresetItem } from "../types";
import { takeParts } from "./parts";

/** Phần của preset quyết định màu. */
type PresetLook = Pick<PresetItem, "id" | "recipe" | "includeWbExposure">;

/** Những phần của recipe mà preset quản. */
type Look = Pick<EditRecipe, "basic" | "tone_curve" | "hsl" | "grade" | "lut_ref" | "effects">;

/** Preset mà ảnh đang dùng. */
export interface PresetInUse {
  /** Preset. */
  preset: PresetItem;
  /** Độ đậm (0..1). */
  strength: number;
}

/**
 * Nhân mọi số trong `part` với `k`, tính tới phần nghìn để recipe gọn. Số 0 không bao giờ là `-0`, vì lưu rồi đọc lại
 * nó thành `0` và recipe bị coi là đã đổi.
 */
function scaled<T>(part: T, k: number): T {
  if (typeof part === "number") return (Math.round(part * k * 1000) / 1000 || 0) as T;
  if (typeof part !== "object" || part === null) return part;
  return Object.fromEntries(Object.entries(part).map(([key, v]) => [key, scaled(v, k)])) as T;
}

/** Khoảng cách từ chỗ gãy của đường cong tới điểm ghim thêm ({@link fadedPoints}), theo trục ngang 0..1. */
const KNEE = 0.02;

/**
 * Kéo các điểm của đường cong về phía đường chéo.
 *
 * Ngoài hai điểm đầu và cuối, đường cong nằm ngang, nên ở preset cắt đen hoặc cắt trắng nó gãy góc tại đó. Chỉ kéo các
 * điểm có sẵn thì chỗ gãy bị bo tròn và cả mảng tối đổi khác ngay khi rời mức 100%. Vì vậy ghim thêm hai điểm của chính
 * đường cong: ở sát mép đồ thị, và ngay cạnh chỗ gãy.
 */
function fadedPoints(points: ToneCurve["points_rgb"], k: number): ToneCurve["points_rgb"] {
  const identity = defaultRecipe().tone_curve;
  const byX = (a: [number, number], b: [number, number]) => a[0] - b[0];
  const full = [...points].sort(byX);
  const [first, last] = [full[0], full.at(-1)];
  if (k === 0 || !first || !last) return identity.points_rgb;
  const pin = (x: number): [number, number] => {
    const samples = sampleToneCurve1024({ ...identity, points_rgb: points });
    const i = Math.round(x * (samples.length - 1));
    return [i / (samples.length - 1), samples[i] ?? x];
  };
  if (first[0] > 0) full.push([0, first[1]], pin(first[0] + KNEE));
  if (last[0] < 1) full.push([1, last[1]], pin(last[0] - KNEE));
  return full.sort(byX).map(([x, y]) => [x, scaled(x + (y - x) * k, 1)]);
}

/** Đường cong nhạt bớt. Kênh không có đường riêng thì vẫn không có; ở mức 0 thì bỏ hết đường riêng. */
function fadedCurve({ parametric, points_rgb, ...channels }: ToneCurve, k: number): ToneCurve {
  const own = k === 0 ? [] : Object.entries(channels);
  return {
    parametric: scaled(parametric, k),
    points_rgb: fadedPoints(points_rgb, k),
    ...Object.fromEntries(own.map(([key, points]) => [key, fadedPoints(points, k)])),
  };
}

/** Màu theo vùng nhạt bớt: chỉ giảm Đậm nhạt và Độ sáng, màu nào vẫn là màu đó. */
function fadedGrade(grade: Readonly<ColorGrade>, k: number): Readonly<ColorGrade> {
  if (k === 0) return NO_GRADE;
  const zone = ({ h, s, l }: GradeZone) => ({ h, ...scaled({ s, l }, k) });
  return {
    ...grade,
    shadows: zone(grade.shadows),
    midtones: zone(grade.midtones),
    highlights: zone(grade.highlights),
    global: zone(grade.global),
  };
}

/** Phần màu của preset ở một độ đậm: 1 là nguyên vẹn, 0 là như ô Gốc. */
function faded(look: Look, strength: number): Look {
  if (strength === 1) return look;
  const { basic, tone_curve, hsl, lut_ref } = look;
  return {
    basic: scaled(basic, strength),
    tone_curve: fadedCurve(tone_curve, strength),
    hsl: scaled(hsl, strength),
    grade: fadedGrade(gradeOf(look), strength),
    // Ở mức 0 vẫn giữ LUT, để kéo lên lại không phải chờ đọc file.
    lut_ref: lut_ref && { ...lut_ref, strength: scaled(lut_ref.strength, strength) },
    effects: scaled(effectsOf(look), strength),
  };
}

/** Những phần mà preset nào cũng mang, và khi preset gồm cả phơi sáng, cân bằng trắng. */
const LOOK_PARTS: readonly EditPart[] = ["tone", "color", "effects"];
const LOOK_AND_LIGHT_PARTS: readonly EditPart[] = [...LOOK_PARTS, "exposure", "white_balance"];

/**
 * Recipe sau khi áp preset. Phơi sáng, cân bằng trắng và khử nhiễu là của từng ảnh nên giữ nguyên, trừ khi preset có
 * mang theo; vùng cắt, da, vật đã xoá và vùng chỉnh riêng không đổi.
 * @param recipe recipe của ảnh
 * @param preset preset cần áp
 * @param strength độ đậm (0..1)
 */
export function applyPreset(recipe: EditRecipe, preset: PresetLook, strength = 1): EditRecipe {
  const look = { ...preset.recipe, ...faded(preset.recipe, strength) };
  const parts = preset.includeWbExposure ? LOOK_AND_LIGHT_PARTS : LOOK_PARTS;
  return { ...takeParts(recipe, look, parts), preset_ref: { id: preset.id, strength } };
}

/**
 * So hai phần của recipe theo giá trị `f32`: recipe do Rust ghi (áp hàng loạt ở Thư viện) lưu 0,03 thành
 * 0,0299999993…, vẫn phải coi là bằng 0,03 của preset.
 */
function sameValues(a: unknown, b: unknown): boolean {
  if (typeof a === "number" && typeof b === "number") return Math.fround(a) === Math.fround(b);
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return a === b;
  const right = b as Record<string, unknown>;
  const entries = Object.entries(a);
  return (
    entries.length === Object.keys(right).length &&
    entries.every(([key, value]) => sameValues(value, right[key]))
  );
}

/** Hai recipe giống nhau ở mọi phần mà preset quản. */
const sameLook = (a: EditRecipe, b: EditRecipe) =>
  sameValues(a.basic, b.basic) &&
  sameValues(a.hsl, b.hsl) &&
  sameValues(a.tone_curve, b.tone_curve) &&
  sameValues(gradeOf(a), gradeOf(b)) &&
  sameValues(a.lut_ref, b.lut_ref) &&
  sameValues(effectsOf(a), effectsOf(b));

/** `true` khi áp preset ở độ đậm này không làm ảnh đổi gì: nó đang được áp, và chưa chỉnh thêm gì mà preset quản. */
export const isPresetApplied = (recipe: EditRecipe, preset: PresetLook, strength = 1) =>
  sameLook(applyPreset(recipe, preset, strength), recipe);

/** `false` với preset không có màu gì, như ô Gốc: giảm độ đậm của nó không làm gì. */
export const canFade = (preset: PresetLook) =>
  !isPresetApplied(applyPreset(preset.recipe, preset), preset, 0);

/** Độ đậm ghi trong recipe, tròn phần trăm; recipe không ghi preset này thì nó đang ở mức đủ. */
const strengthOf = ({ preset_ref: ref }: EditRecipe, { id }: PresetLook) =>
  ref?.id === id ? Math.round(ref.strength * 100) / 100 : 1;

/**
 * Số nào đang đúng bằng `from` thì chuyển sang `to`; số khác `from` là người dùng đã tự chỉnh nên giữ nguyên. Phần có
 * thể thiếu, như đường cong của một kênh, thì thiếu cũng tính là một giá trị.
 */
function follow<T>(now: T, from: T, to: T): T {
  if (sameValues(now, from)) return to;
  if (typeof now !== "object" || now === null || Array.isArray(now)) return now;
  const keys = Object.keys({ ...now, ...to }) as Array<keyof T>;
  const entries = keys.map((key) => [key, follow(now[key], from[key], to[key])]);
  return Object.fromEntries(entries.filter(([, value]) => value !== undefined)) as T;
}

/**
 * Đổi độ đậm của preset đang dùng. Chỉ những số còn đi theo preset là đổi; thanh nào người dùng đã tự chỉnh sau khi áp
 * thì giữ nguyên.
 * @param recipe recipe của ảnh
 * @param preset preset đang dùng ({@link presetInUse})
 * @param strength độ đậm mới (0..1)
 */
export function setPresetStrength(
  recipe: EditRecipe,
  preset: PresetLook,
  strength: number,
): EditRecipe {
  const from = applyPreset(recipe, preset, strengthOf(recipe, preset));
  const to = applyPreset(recipe, preset, strength);
  const effects = follow(effectsOf(recipe), effectsOf(from), effectsOf(to));
  const grade = follow(gradeOf(recipe), gradeOf(from), gradeOf(to));
  return {
    ...withGrade(withEffects(to, effects), grade),
    basic: follow(recipe.basic, from.basic, to.basic),
    tone_curve: follow(recipe.tone_curve, from.tone_curve, to.tone_curve),
    hsl: follow(recipe.hsl, from.hsl, to.hsl),
    // LUT là một khối: chọn LUT khác hay tự chỉnh độ mạnh thì nó không còn theo preset.
    lut_ref: sameValues(recipe.lut_ref, from.lut_ref) ? to.lut_ref : recipe.lut_ref,
  };
}

/**
 * Preset mà ảnh đang dùng, kể cả khi đã giảm độ đậm hay chỉnh thêm vài thanh.
 * @param recipe recipe của ảnh
 * @param presets các preset hiện có
 * @returns `null` khi ảnh không dùng preset nào trong số đó
 */
export function presetInUse(
  recipe: EditRecipe,
  presets: readonly PresetItem[],
): PresetInUse | null {
  const preset = presets.find((p) => p.id === recipe.preset_ref?.id);
  const noted = preset && { preset, strength: strengthOf(recipe, preset) };
  if (noted && isPresetApplied(recipe, noted.preset, noted.strength)) return noted;
  // Giống hệt một preset khác: vừa tạo preset đó từ ảnh này, hoặc đã tự đưa mọi thanh về gốc.
  const same = presets.find((p) => isPresetApplied(recipe, p));
  if (same) return { preset: same, strength: 1 };
  // Đã chỉnh thêm: vẫn là preset cũ, chừng nào còn số đi theo nó.
  if (!noted) return null;
  const moved = setPresetStrength(recipe, noted.preset, noted.strength > 0 ? 0 : 1);
  return sameLook(moved, recipe) ? null : noted;
}

/**
 * Phần của recipe còn lại sau khi áp một preset bất kỳ, để biết lúc nào các ô xem trước phải vẽ lại: kéo Tương phản hay
 * Độ đậm thì không, đổi Phơi sáng hay vùng cắt thì có. Bỏ khử nhiễu, vì ở cỡ ô không thấy được mà GPU phải làm thêm
 * nhiều.
 */
export function thumbBase(recipe: EditRecipe): EditRecipe {
  const blank = { id: "", recipe: defaultRecipe(), includeWbExposure: false };
  const { preset_ref: _, ...base } = applyPreset(recipe, blank);
  return withEffects(base, NO_EFFECTS);
}
