/**
 * @module modules/skin-batch/lib/person
 * Lựa chọn khuôn mặt trong hộp thoại "Áp cho một người" (thuần hàm).
 */
import type { FaceAt, FoundFace, PersonFound } from "../types";

/** Khoá của một khuôn mặt; tên ảnh nhỏ là duy nhất trong dự án. */
export const faceKey = (face: FoundFace) => face.chip;

const place = ({ photoId, at }: FoundFace): FaceAt => ({ photoId, at });

/**
 * Tách kết quả tìm theo lựa chọn của người dùng.
 * @param flipped những khuôn mặt người dùng đã đổi so với gợi ý của app
 * @returns `faces` là các mặt sẽ áp (không gồm mặt đem hỏi), `not` là các mặt app đoán nhầm. Gợi ý không được chọn thì
 *   không tính là nhầm: có thể người dùng chưa xem tới.
 */
export function splitFaces({ sure, maybe }: PersonFound, flipped: ReadonlySet<string>) {
  const changed = (f: FoundFace) => flipped.has(faceKey(f));
  return {
    faces: [...sure.filter((f) => !changed(f)), ...maybe.filter(changed)].map(place),
    not: sure.filter(changed).map(place),
  };
}

/** `set` sau khi thêm hoặc bớt `key`. */
export function toggled(set: ReadonlySet<string>, key: string): ReadonlySet<string> {
  const next = new Set(set);
  if (!next.delete(key)) next.add(key);
  return next;
}
