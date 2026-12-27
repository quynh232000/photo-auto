/**
 * @module modules/delivery/api/delivery.keys
 * Khoá React Query của module Soát lỗi.
 */
import type { DeliveryTarget } from "../types";

/** Nhà máy khoá cache của module `delivery`. */
export const deliveryKeys = {
  /** Gốc chung của module. */
  all: ["delivery"] as const,
  /** Dự án đang mở. */
  project: () => [...deliveryKeys.all, "project"] as const,
  /** Các bộ sưu tập. */
  collections: () => [...deliveryKeys.all, "collections"] as const,
  /** Gốc của mọi kết quả soát. */
  reports: () => [...deliveryKeys.all, "report"] as const,
  /** Kết quả soát một bộ ảnh của dự án `root`. */
  report: (root: string, target: DeliveryTarget) =>
    [...deliveryKeys.reports(), root, target] as const,
};
