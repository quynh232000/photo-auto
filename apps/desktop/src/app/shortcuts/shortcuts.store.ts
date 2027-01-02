/**
 * @module app/shortcuts/shortcuts.store
 * Trạng thái mở/đóng bảng phím tắt, dùng chung giữa thanh điều hướng, phím `?` và trang Cài đặt.
 */
import { create } from "zustand";

/** State của bảng phím tắt. */
interface ShortcutsState {
  /** Đang mở. */
  open: boolean;
  /** Đang ở chế độ đổi phím. */
  editing: boolean;
  /** Mở hoặc đóng; `editing`: vào thẳng chế độ đổi phím (mặc định chỉ xem). */
  setOpen: (open: boolean, editing?: boolean) => void;
  /** Bật hoặc tắt chế độ đổi phím. */
  setEditing: (editing: boolean) => void;
}

/** Store bảng phím tắt. */
export const useShortcutsStore = create<ShortcutsState>((set) => ({
  open: false,
  editing: false,
  setOpen: (open, editing = false) => set({ open, editing }),
  setEditing: (editing) => set({ editing }),
}));
