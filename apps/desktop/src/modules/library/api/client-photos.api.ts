/**
 * @module modules/library/api/client-photos.api
 * Lệnh tìm ảnh gốc từ ảnh khách gửi.
 */
import { command } from "@/core/ipc";
import type { ClientFiles, ImageMatch } from "../types";

/** Mở hộp chọn ảnh khách gửi; trả danh sách rỗng khi người dùng huỷ. */
export const pickClientPhotos = () => command<string[]>("library_pick_client_photos");

/**
 * Tách ảnh đọc được khỏi các file khác, mở cả thư mục.
 * @param paths đường dẫn file hoặc thư mục
 */
export const clientFiles = (paths: string[]) =>
  command<ClientFiles>("library_client_files", { paths });

/**
 * Tìm ảnh gốc của một ảnh khách gửi. Dùng mọi nhân CPU nên gọi lần lượt từng ảnh.
 * @param path đường dẫn ảnh khách gửi
 * @throws {IpcError} lỗi chung khiến ảnh nào cũng không tìm được; lỗi riêng của ảnh nằm ở `ImageMatch.error`
 */
export const findByImage = (path: string) => command<ImageMatch>("library_find_by_image", { path });
