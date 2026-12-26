/**
 * @module gl-pipeline/skin
 * Mức chỉnh da của từng người: tìm mức riêng ứng với mỗi khuôn mặt và đổi thành uniform cho `SKIN_GLSL`. Cùng quy tắc
 * với `SkinTone::new` ở `crates/pa-color/src/skin.rs`; đổi một bên là phải đổi bên kia.
 */
import { MAX_SKIN_FACES } from "./shaders";
import type { SkinFace, SkinMapData, SkinRetouch } from "./types";

/** Mức riêng áp cho khuôn mặt có tâm cách vị trí đã lưu trong chừng này lần cỡ mặt. */
const MATCH_WITHIN = 0.5;

/** Kích thước và các khuôn mặt của một bản đồ da. */
export type SkinPlace = Pick<SkinMapData, "width" | "height" | "faces">;

/** Uniform của `SKIN_GLSL`. */
export interface SkinUniforms {
  /** `(mịn, đều)` 0..1 khi mọi người như nhau. */
  level: [number, number];
  /** Số khuôn mặt có mức riêng từng người; 0 = mọi người dùng `level`. */
  count: number;
  /** `(x, y, 1 / cỡ)` của từng mặt, đơn vị cạnh dài. */
  faces: Float32Array;
  /** `(mịn, đều)` của từng mặt. */
  levels: Float32Array;
  /** Đổi UV sang đơn vị cạnh dài. */
  aspect: [number, number];
}

/** Không chỉnh da. */
export const SKIN_OFF: SkinUniforms = {
  level: [0, 0],
  count: 0,
  faces: new Float32Array(),
  levels: new Float32Array(),
  aspect: [1, 1],
};

const share = (v: number) => Math.min(1, Math.max(0, v / 100));

/**
 * Mức riêng nào áp cho một khuôn mặt: mục gần tâm mặt nhất, trong nửa cỡ mặt.
 * @param people các mức riêng của recipe
 * @param face khuôn mặt trong ảnh
 * @param size kích thước ảnh, đơn vị nào cũng được
 * @returns vị trí trong `people`, `-1` = người này theo mức chung
 */
export function skinPersonOf(
  people: SkinRetouch["people"],
  face: SkinFace,
  { width, height }: { width: number; height: number },
): number {
  const long = Math.max(width, height);
  let nearest = MATCH_WITHIN * face.size;
  let found = -1;
  people?.forEach(({ at: [x, y] }, i) => {
    const distance = Math.hypot(
      ((x - face.at[0]) * width) / long,
      ((y - face.at[1]) * height) / long,
    );
    if (distance < nearest) {
      nearest = distance;
      found = i;
    }
  });
  return found;
}

/**
 * Uniform chỉnh da của một recipe trên một ảnh.
 * @param skin phần chỉnh da của recipe
 * @param place bản đồ da của ảnh
 */
export function computeSkinUniforms(skin: SkinRetouch, place: SkinPlace): SkinUniforms {
  const { width, height } = place;
  const long = Math.max(width, height);
  const aspect: [number, number] = [width / long, height / long];
  const all = place.faces.slice(0, MAX_SKIN_FACES).map((face) => {
    const { smooth, even } = skin.people?.[skinPersonOf(skin.people, face, place)] ?? skin;
    return { face, level: [share(smooth), share(even)] as [number, number] };
  });
  const level = all[0]?.level ?? [share(skin.smooth), share(skin.even)];
  if (all.every((f) => f.level[0] === level[0] && f.level[1] === level[1])) {
    return { ...SKIN_OFF, level };
  }
  return {
    level,
    count: all.length,
    faces: new Float32Array(
      all.flatMap(({ face: { at, size } }) => [
        at[0] * aspect[0],
        at[1] * aspect[1],
        1 / Math.max(size, 1e-6),
      ]),
    ),
    levels: new Float32Array(all.flatMap((f) => f.level)),
    aspect,
  };
}
