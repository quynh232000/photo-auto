/**
 * @module modules/develop/lib/skin-people
 * Mức da riêng của từng người trong recipe (thuần hàm): đọc, đặt, bỏ; và thứ tự, tên gọi, khung cắt của các khuôn mặt
 * để hiện lên giao diện. Quy tắc ghép mức với khuôn mặt nằm ở `skinPersonOf` của `@photo-auto/gl-pipeline`.
 */
import {
  type EditRecipe,
  type SkinFace,
  type SkinLevel,
  type SkinPlace,
  type SkinRetouch,
  skinOf,
  skinPersonOf,
} from "@photo-auto/gl-pipeline";

/** Khung ảnh đại diện rộng chừng này lần cỡ mặt: thấy cả tóc và cằm. */
const PORTRAIT = 1.7;

/** Năm chữ số lẻ, như các toạ độ khác trong recipe. */
const round = (v: number) => Math.round(v * 1e5) / 1e5;

/** Mức của một người, và mức đó là riêng hay theo mức chung của ảnh. */
export function levelOf(skin: SkinRetouch, face: SkinFace, place: SkinPlace) {
  const own = skin.people?.[skinPersonOf(skin.people, face, place)];
  const { smooth, even } = own ?? skin;
  return { smooth, even, own: own !== undefined };
}

/** `skin` với danh sách mức riêng mới; danh sách rỗng thì bỏ hẳn, để recipe giống lúc chưa từng đặt. */
function withPeople({ smooth, even }: SkinRetouch, people: NonNullable<SkinRetouch["people"]>) {
  return people.length > 0 ? { smooth, even, people } : { smooth, even };
}

/** Đổi mức của một người; người đang theo mức chung thì từ đây có mức riêng. */
export function setPerson(
  skin: SkinRetouch,
  face: SkinFace,
  place: SkinPlace,
  change: Partial<SkinLevel>,
): SkinRetouch {
  const people = skin.people ?? [];
  const at = skinPersonOf(people, face, place);
  if (at >= 0) {
    return withPeople(
      skin,
      people.map((p, i) => (i === at ? { ...p, ...change } : p)),
    );
  }
  const { smooth, even } = skin;
  const where: [number, number] = [round(face.at[0]), round(face.at[1])];
  return withPeople(skin, [...people, { at: where, smooth, even, ...change }]);
}

/** Đưa một người về mức chung. */
export function clearPerson(skin: SkinRetouch, face: SkinFace, place: SkinPlace): SkinRetouch {
  const at = skinPersonOf(skin.people, face, place);
  return withPeople(
    skin,
    (skin.people ?? []).filter((_, i) => i !== at),
  );
}

/** Phần chỉnh da khi dán chỉnh sửa: mức chung của ảnh nguồn, mức riêng từng người của chính ảnh nhận. */
export const pasteLevel = (
  from: Pick<EditRecipe, "skin">,
  own: Pick<EditRecipe, "skin">,
): SkinRetouch => withPeople(skinOf(from), skinOf(own).people ?? []);

/** Một khuôn mặt trên giao diện. */
export interface NamedFace {
  /** Vị trí trong `place.faces`. */
  index: number;
  /** Số thứ tự hiện cho người dùng, đếm từ trái sang, bắt đầu từ 1. */
  number: number;
  /** Khuôn mặt. */
  face: SkinFace;
}

/** Các khuôn mặt theo thứ tự từ trái sang phải trong ảnh. */
export const leftToRight = ({ faces }: SkinPlace): NamedFace[] =>
  faces
    .map((face, index) => ({ face, index }))
    .sort((a, b) => a.face.at[0] - b.face.at[0])
    .map((f, i) => ({ ...f, number: i + 1 }));

/**
 * Đặt ảnh vào một ô vuông cắt tràn sao cho ô chỉ thấy khuôn mặt (giá trị CSS, phần trăm của ô).
 * Khung cắt không ra khỏi ảnh.
 */
export function portraitStyle({ at, size }: SkinFace, { width, height }: SkinPlace) {
  const long = Math.max(width, height);
  const side = Math.min(PORTRAIT * size * long, width, height);
  const [w, h] = [side / width, side / height];
  const from = (center: number, part: number) =>
    Math.min(1 - part, Math.max(0, center - part / 2)) / part;
  return {
    width: `${100 / w}%`,
    height: `${100 / h}%`,
    left: `${-100 * from(at[0], w)}%`,
    top: `${-100 * from(at[1], h)}%`,
  };
}
