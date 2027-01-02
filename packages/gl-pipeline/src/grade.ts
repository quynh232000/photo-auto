/**
 * @module gl-pipeline/grade
 * Màu riêng cho vùng tối, vùng giữa, vùng sáng (bước 9a, 05-pipeline-spec §2.3): đọc và ghi phần `grade` của recipe,
 * đổi các thanh trượt thành uniform cho `BAKE_LUT_FRAG`. Cùng công thức với `crates/pa-color/src/grade.rs`; đổi một bên
 * là phải đổi bên kia.
 */
import type { ColorGrade, EditRecipe, GradeZone } from "./types";

const NO_ZONE: Readonly<GradeZone> = Object.freeze({ h: 0, s: 0, l: 0 });

/** Không nhuộm gì, các thanh ở mặc định. */
export const NO_GRADE: Readonly<ColorGrade> = Object.freeze({
  shadows: NO_ZONE,
  midtones: NO_ZONE,
  highlights: NO_ZONE,
  global: NO_ZONE,
  blending: 50,
  balance: 0,
});

const ZONES = ["shadows", "midtones", "highlights", "global"] as const;

/** Một trong bốn vùng của {@link ColorGrade}. */
export type GradeZoneKey = (typeof ZONES)[number];

/** Màu theo vùng của một recipe; mặc định khi recipe không có. */
export function gradeOf(recipe: Pick<EditRecipe, "grade">): Readonly<ColorGrade> {
  return recipe.grade ?? NO_GRADE;
}

/**
 * Recipe với màu theo vùng này. Mọi số ở mặc định thì bỏ hẳn trường `grade`, như Rust lưu, để bản đọc lại so ra vẫn
 * bằng.
 */
export function withGrade(
  { grade: _, ...rest }: EditRecipe,
  grade: Readonly<ColorGrade>,
): EditRecipe {
  const used =
    grade.blending !== NO_GRADE.blending ||
    grade.balance !== NO_GRADE.balance ||
    ZONES.some((zone) => Object.values(grade[zone]).some((v) => v !== 0));
  return used ? { ...rest, grade: structuredClone(grade) } : rest;
}

/** Độ mạnh của màu ở vùng tối, giữa, sáng khi Đậm nhạt = 100. */
const TINT = [2.5, 1.95, 2.5] as const;
/** Tâm khoảng chuyển từ tối sang giữa, theo mức xám. Khoảng chuyển từ giữa sang sáng là ảnh gương qua 0.5. */
const ZONE_CENTER = 0.29;
/** Nửa bề rộng khoảng chuyển khi Pha trộn = 0, và phần rộng thêm khi Pha trộn = 100. */
const ZONE_HALF_WIDTH = [0.19, 0.1] as const;
/** Cân bằng = 100 thì mức xám lấy số mũ `2^-1.2`: nhiều chỗ được coi là vùng sáng hơn. */
const BALANCE_POWER = 1.2;

/** Uniform của bước 9a. */
export interface GradeUniforms {
  /** Màu kéo về của vùng tối, giữa, sáng, đã nhân độ mạnh và gồm cả màu của cả ảnh: `(r, g, b, độ mạnh)`. */
  tints: Float32Array;
  /** Độ sáng -1..=1 của vùng tối, giữa, sáng: của từng vùng, rồi của cả ảnh. */
  light: Float32Array;
  /** Khoảng mức xám mà vùng tối tắt dần, rồi khoảng mà vùng sáng hiện dần. */
  edges: [number, number, number, number];
  /** Số mũ của mức xám trước khi chia vùng, theo Cân bằng; 0 là tắt cả bước. */
  exponent: number;
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Màu thuần ở góc `hue` (độ) của vòng màu: từng kênh 0..=1, đỏ ở 0, lục ở 120, lam ở 240. */
function pureHue(hue: number): number[] {
  return [5, 3, 1].map((offset) => {
    const k = (((offset + hue / 60) % 6) + 6) % 6;
    return 1 - clamp(Math.min(k, 4 - k), 0, 1);
  });
}

/** Đổi màu theo vùng của một recipe thành uniform. */
export function computeGrade(recipe: Pick<EditRecipe, "grade">): GradeUniforms {
  const grade = gradeOf(recipe);
  const tints = new Float32Array(12);
  const light = new Float32Array(6);
  if (ZONES.every((zone) => !(grade[zone].s > 0) && grade[zone].l === 0)) {
    return { tints, light, edges: [0, 1, 0, 1], exponent: 0 };
  }
  for (const [i, strength] of TINT.entries()) {
    const zone = grade[ZONES[i] as GradeZoneKey];
    const tint = [0, 0, 0, 0];
    for (const { h, s } of [zone, grade.global]) {
      const amount = strength * clamp(s / 100, 0, 1);
      for (const [c, v] of [...pureHue(h), 1].entries()) tint[c] = (tint[c] as number) + amount * v;
    }
    tints.set(tint, i * 4);
    light[i] = clamp(zone.l / 100, -1, 1);
    light[i + 3] = clamp(grade.global.l / 100, -1, 1);
  }
  const half = ZONE_HALF_WIDTH[0] + ZONE_HALF_WIDTH[1] * clamp(grade.blending / 100, 0, 1);
  return {
    tints,
    light,
    edges: [ZONE_CENTER - half, ZONE_CENTER + half, 1 - ZONE_CENTER - half, 1 - ZONE_CENTER + half],
    exponent: 2 ** (-BALANCE_POWER * clamp(grade.balance / 100, -1, 1)),
  };
}
