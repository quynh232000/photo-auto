/**
 * @module modules/delivery/store/delivery.store
 * Bộ ảnh đang soát, giữ lại khi người dùng qua Chỉnh màu sửa một ảnh rồi quay về.
 */
import { create } from "zustand";
import type { DeliveryTarget } from "../types";

/** Trạng thái của màn Soát lỗi. */
export interface DeliveryState {
  /** Bộ ảnh đang chọn. */
  target: DeliveryTarget;
  /** Chọn bộ ảnh khác. */
  setTarget: (target: DeliveryTarget) => void;
}

/** Store Zustand của module Soát lỗi. */
export const useDeliveryStore = create<DeliveryState>((set) => ({
  target: { scope: "pick" },
  setTarget: (target) => set({ target }),
}));
