/**
 * @module modules/library/api/collections.api
 * Lệnh cho bộ sưu tập ảnh và tìm ảnh theo danh sách mã khách gửi.
 */
import { command } from "@/core/ipc";
import type { CodeReport, Collection } from "../types";

/**
 * Tìm ảnh theo danh sách mã, so theo tên file của mọi ảnh trong dự án.
 * @param text nội dung khách gửi, vd. `0123, 456, DSC_0789, 120-125`
 */
export const matchCodes = (text: string) => command<CodeReport>("library_match_codes", { text });

/** Các bộ sưu tập của dự án, cũ nhất trước. */
export const listCollections = () => command<Collection[]>("library_collections");

/**
 * Tạo bộ sưu tập; lỗi khi tên rỗng hoặc đã dùng.
 * @param name tên bộ sưu tập
 * @param ids ảnh trong bộ sưu tập
 * @returns id bộ sưu tập
 */
export const createCollection = (name: string, ids: number[]) =>
  command<number>("library_create_collection", { name, ids });

/**
 * Thêm ảnh vào bộ sưu tập.
 * @param id bộ sưu tập
 * @param ids ảnh cần thêm
 * @returns số ảnh mới thêm (ảnh đã có sẵn không tính)
 */
export const addToCollection = (id: number, ids: number[]) =>
  command<number>("library_add_to_collection", { id, ids });

/**
 * Bỏ ảnh khỏi bộ sưu tập, ảnh vẫn ở trong dự án.
 * @param id bộ sưu tập
 * @param ids ảnh cần bỏ
 * @returns số ảnh đã bỏ
 */
export const removeFromCollection = (id: number, ids: number[]) =>
  command<number>("library_remove_from_collection", { id, ids });

/**
 * Xoá bộ sưu tập, ảnh giữ nguyên.
 * @param id bộ sưu tập
 */
export const deleteCollection = (id: number) =>
  command<boolean>("library_delete_collection", { id });
