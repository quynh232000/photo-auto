/**
 * @module modules/skin-batch/api/people.api
 * Lệnh Rust để tìm một người ở mọi ảnh và áp mức da cho riêng người đó.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";
import { command } from "@/core/ipc";
import type { FaceAt, PeopleStatus, PersonFound, SkinBatchReport } from "../types";

/**
 * Tiến độ nhận diện khuôn mặt của dự án.
 * @param photoId ảnh đang mở, được tính cả khi đã loại
 */
export const getPeopleStatus = (photoId: number) =>
  command<PeopleStatus>("people_status", { photoId });

/**
 * Nhận diện khuôn mặt các ảnh chưa làm.
 * @param photoId ảnh đang mở, để nó cũng được nhận diện kể cả khi đã loại
 * @returns số ảnh đã xếp hàng
 */
export const identifyPeople = (photoId: number) => command<number>("people_identify", { photoId });

/** Dừng nhận diện; phần đã xong được giữ. */
export const stopIdentifying = () => command<void>("people_stop");

/** Tìm mọi khuôn mặt của người ở `of`. */
export const findPerson = (of: FaceAt) => command<PersonFound>("people_find", { of });

/**
 * Đặt mức riêng cho một người ở nhiều ảnh, và nhớ lựa chọn cho lần tìm sau.
 * @param of khuôn mặt đem hỏi, luôn được áp
 * @param faces các khuôn mặt khác đúng là người đó
 * @param not các khuôn mặt app đoán nhầm
 * @param skin mức làm mịn và đều màu (0–100)
 * @returns `null` khi mọi khuôn mặt đã đúng mức đó
 */
export const applyToPerson = (of: FaceAt, faces: FaceAt[], not: FaceAt[], skin: SkinLevel) =>
  command<SkinBatchReport | null>("people_apply", { of, faces, not, skin });

/** Xoá mọi dữ liệu nhận diện khuôn mặt của dự án; mức da đã áp giữ nguyên. */
export const forgetPeople = () => command<void>("people_forget");
