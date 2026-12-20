/**
 * @module app/shortcuts/shortcuts.store
 * Trạng thái mở/đóng bảng phím tắt, dùng chung giữa thanh điều hướng, phím `?` và trang Cài đặt.
 */
import { create } from "zustand";

/** State của bảng phím tắt. */
interface ShortcutsState {
  /** Đang mở. */
  open: boolean;
  /** Mở hoặc đóng. */
  setOpen: (open: boolean) => void;
}

/** Store bảng phím tắt. */
export const useShortcutsStore = create<ShortcutsState>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));
