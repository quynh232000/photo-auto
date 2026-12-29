/**
 * @module modules/library/api/cameras.api
 * Lệnh đọc các thân máy của dự án và chỉnh lệch giờ của chúng.
 */
import { command } from "@/core/ipc";
import type { CameraBody, CameraClock } from "../types";

/** Các thân máy có ảnh mang giờ chụp, nhiều ảnh nhất trước. */
export const listCameras = () => command<CameraBody[]>("library_cameras");

/**
 * Đặt độ lệch giờ cho các máy. File gốc không đổi.
 * @param clocks máy và số giây cộng vào giờ ghi trong file (0 = bỏ chỉnh)
 * @returns số ảnh đã đổi giờ
 */
export const setCameraClocks = (clocks: CameraClock[]) =>
  command<number>("library_set_camera_clocks", { clocks });
