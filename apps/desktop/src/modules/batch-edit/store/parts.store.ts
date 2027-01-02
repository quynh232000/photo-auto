/**
 * @module modules/batch-edit/store/parts.store
 * Những phần người dùng chọn mang theo khi áp hoặc dán chỉnh sửa. Một lựa chọn chung cho mọi chỗ dán trong app, được nhớ
 * giữa các lần mở (`localStorage`, `pa.batchEdit.parts.v1`).
 */
import { create } from "zustand";
import { DEFAULT_PARTS, PARTS } from "../lib/parts";
import type { EditPart } from "../types";

const STORAGE_KEY = "pa.batchEdit.parts.v1";

/** State của lựa chọn. */
interface PartsState {
  /** Các phần đang chọn. */
  parts: readonly EditPart[];
  /** Chọn hoặc bỏ một phần. */
  toggle: (part: EditPart) => void;
}

/** Đọc lựa chọn đã lưu; chưa có hoặc hỏng thì lấy mặc định. */
function load(): readonly EditPart[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null");
    if (!Array.isArray(saved)) return DEFAULT_PARTS;
    return PARTS.map(({ part }) => part).filter((part) => saved.includes(part));
  } catch {
    return DEFAULT_PARTS;
  }
}

/** Ghi lựa chọn; không ghi được thì nó vẫn dùng được tới khi tắt app. */
function save(parts: readonly EditPart[]): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(parts));
  } catch {
    // Hết chỗ lưu.
  }
}

/** Store lựa chọn phần mang theo. */
export const usePartsStore = create<PartsState>((set, get) => ({
  parts: load(),
  toggle: (part) => {
    const { parts } = get();
    const next = parts.includes(part) ? parts.filter((p) => p !== part) : [...parts, part];
    save(next);
    set({ parts: next });
  },
}));
