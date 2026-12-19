/**
 * @module modules/develop/store/develop.store
 * State UI cục bộ của màn hình Develop (Zustand): recipe đang kéo trực tiếp ở 60 fps,
 * chế độ so sánh Trước/Sau, LUT 3D đang nạp trên GPU và ngăn xếp Undo/Redo cục bộ.
 *
 * `creativeLut` đi theo `recipe.lut_ref.hash` qua hook `useCreativeLutSync`; chỉ hook đó và
 * nút chọn `.cube` được đặt giá trị này.
 */
import {
  defaultRecipe,
  type EditRecipe,
  type HistogramData,
  type Lut3DData,
} from "@photo-auto/gl-pipeline";
import { create } from "zustand";

/** Dữ liệu LUT sáng tạo đang nạp trên phiên Develop hiện tại. */
export interface ActiveCreativeLut {
  /** Hash nội dung `sha256:<hex>` (khớp `recipe.lut_ref.hash` khi đã nạp xong). */
  hash: string;
  /** Tên hiển thị. */
  name: string;
  /** Dữ liệu LUT phẳng cho `GlColorPipeline`. */
  lut: Lut3DData;
}

/** Trạng thái Zustand của màn hình Develop. */
export interface DevelopState {
  /** Recipe đang hiển thị real-time trên WebGL2. */
  recipe: EditRecipe;
  /** Đánh dấu có thay đổi chưa lưu xuống SQLite. */
  dirty: boolean;
  /** Nhãn thao tác gần nhất để ghi vào lịch sử khi lưu. */
  lastLabel: string;
  /** Chế độ xem Trước (ảnh gốc chưa chỉnh). */
  beforeMode: boolean;
  /** LUT 3D sáng tạo đang nạp trên GPU (nếu có). */
  creativeLut: ActiveCreativeLut | null;
  /** Lỗi nạp LUT mà recipe tham chiếu (LUT không có trong dự án, recipe cũ…), `null` nếu ổn. */
  creativeLutError: string | null;
  /** Histogram RGB + Luma mới nhất tính từ WebGL2. */
  histogram: HistogramData | null;
  /** Ngăn xếp Undo. */
  past: EditRecipe[];
  /** Ngăn xếp Redo. */
  future: EditRecipe[];

  /** Khởi tạo recipe khi mở ảnh mới hoặc nạp từ lịch sử. */
  hydrate: (recipe: EditRecipe) => void;
  /** Cập nhật recipe từ thanh trượt (ghi một mốc Undo nếu `commitUndo = true`). */
  updateRecipe: (
    updater: (prev: EditRecipe) => EditRecipe,
    label: string,
    commitUndo?: boolean,
  ) => void;
  /** Đặt lại toàn bộ chỉnh sửa về mặc định. */
  resetRecipe: () => void;
  /** Hoàn tác (Undo). */
  undo: () => void;
  /** Làm lại (Redo). */
  redo: () => void;
  /** Đánh dấu đã lưu xuống SQLite. */
  markSaved: () => void;
  /** Bật/tắt chế độ xem Trước/Sau. */
  toggleBeforeMode: () => void;
  /** Đặt hoặc bỏ LUT sáng tạo `.cube`. */
  setCreativeLut: (lut: ActiveCreativeLut | null) => void;
  /** Ghi hoặc xoá lỗi nạp LUT. */
  setCreativeLutError: (error: string | null) => void;
  /** Cập nhật dữ liệu histogram mới nhất. */
  setHistogram: (histogram: HistogramData | null) => void;
}

const MAX_UNDO = 40;

/** Store Zustand cho màn hình Develop. */
export const useDevelopStore = create<DevelopState>((set) => ({
  recipe: defaultRecipe(),
  dirty: false,
  lastLabel: "Chỉnh màu",
  beforeMode: false,
  creativeLut: null,
  creativeLutError: null,
  histogram: null,
  past: [],
  future: [],

  hydrate: (recipe) =>
    set({
      recipe,
      dirty: false,
      lastLabel: "Nạp recipe",
      beforeMode: false,
      past: [],
      future: [],
    }),

  updateRecipe: (updater, label, commitUndo = false) =>
    set((s) => {
      const next = updater(s.recipe);
      const past = commitUndo ? [...s.past.slice(-(MAX_UNDO - 1)), s.recipe] : s.past;
      return {
        recipe: next,
        dirty: true,
        lastLabel: label,
        past,
        future: commitUndo ? [] : s.future,
      };
    }),

  resetRecipe: () =>
    set((s) => ({
      recipe: defaultRecipe(),
      dirty: true,
      lastLabel: "Đặt lại mặc định",
      creativeLut: null,
      past: [...s.past.slice(-(MAX_UNDO - 1)), s.recipe],
      future: [],
    })),

  undo: () =>
    set((s) => {
      const prev = s.past[s.past.length - 1];
      if (!prev) return s;
      return {
        recipe: prev,
        dirty: true,
        lastLabel: "Hoàn tác",
        past: s.past.slice(0, -1),
        future: [s.recipe, ...s.future],
      };
    }),

  redo: () =>
    set((s) => {
      const next = s.future[0];
      if (!next) return s;
      return {
        recipe: next,
        dirty: true,
        lastLabel: "Làm lại",
        past: [...s.past, s.recipe],
        future: s.future.slice(1),
      };
    }),

  markSaved: () => set({ dirty: false }),
  toggleBeforeMode: () => set((s) => ({ beforeMode: !s.beforeMode })),
  setCreativeLut: (creativeLut) => set({ creativeLut }),
  setCreativeLutError: (creativeLutError) => set({ creativeLutError }),
  setHistogram: (histogram) => set({ histogram }),
}));
