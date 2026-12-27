/**
 * @module modules/delivery/api/delivery.api
 * Lệnh IPC của màn Soát lỗi trước khi giao.
 */
import { command } from "@/core/ipc";
import type {
  DeliveryCollection,
  DeliveryFlag,
  DeliveryReport,
  DeliveryTarget,
  Finding,
} from "../types";

/** Dự án đang mở (`null` nếu chưa mở). */
export const getOpenProject = () =>
  command<{ root: string; name: string } | null>("project_current");

/** Các bộ sưu tập của dự án, cũ nhất trước. */
export const listCollections = () => command<DeliveryCollection[]>("library_collections");

/** Bộ lọc ảnh ứng với bộ giao, giống màn Xuất. */
function filterOf(target: DeliveryTarget): Record<string, unknown> {
  switch (target.scope) {
    case "pick":
      return { flag: "pick" };
    case "rated":
      return { minRating: 1 };
    case "collection":
      return { collectionId: target.collectionId };
  }
}

/**
 * Soát một bộ ảnh. Chỉ tìm ảnh khách chọn bị thiếu khi giao cả job; giao riêng một bộ sưu tập thì ảnh của
 * các bộ khác vắng mặt là bình thường.
 */
export const checkDelivery = (target: DeliveryTarget) =>
  command<DeliveryReport>("delivery_check", {
    filter: filterOf(target),
    checkCollections: target.scope !== "collection",
  });

/** Đánh dấu một mục là "cố ý": các lần soát sau không báo lại. */
export function ignoreFinding(finding: Finding): Promise<void> {
  const { kind } = finding;
  const ids =
    finding.kind === "duplicate"
      ? { photoIds: finding.photos.map((p) => p.id) }
      : { photoId: finding.kind === "tone" ? finding.photo.photo.id : finding.photo.id };
  return command<void>("delivery_ignore", { finding: { kind, ...ids } });
}

/** Bỏ mọi dấu "cố ý"; trả số dấu đã bỏ. */
export const restoreIgnored = () => command<number>("delivery_restore");

/** Đặt cờ cho một ảnh. */
export const setFlag = (photoId: number, flag: DeliveryFlag) =>
  command<number>("library_set_flag", { ids: [photoId], flag });

/** Thêm một ảnh vào bộ sưu tập. */
export const addToCollection = (id: number, photoId: number) =>
  command<number>("library_add_to_collection", { id, ids: [photoId] });

/** Bỏ một ảnh khỏi bộ sưu tập (ảnh vẫn ở trong dự án). */
export const removeFromCollection = (id: number, photoId: number) =>
  command<number>("library_remove_from_collection", { id, ids: [photoId] });
