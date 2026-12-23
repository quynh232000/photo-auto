/**
 * @module modules/develop/store/develop.store
 * State UI cục bộ của màn hình Develop (Zustand): recipe đang kéo trực tiếp ở 60 fps,
 * chế độ so sánh Trước/Sau, LUT 3D đang nạp trên GPU, ngăn xếp Undo/Redo cục bộ và trạng thái
 * công cụ Cắt & Xoay (đang mở, tỉ lệ khoá, lưới hướng dẫn).
 *
 * `creativeLut` đi theo `recipe.lut_ref.hash` qua hook `useCreativeLutSync`; chỉ hook đó và
 * nút chọn `.cube` được đặt giá trị này.
 */
import {
  type CropRect,
  defaultRecipe,
  type EditRecipe,
  type HistogramData,
  type Lut3DData,
} from "@photo-auto/gl-pipeline";
import { create } from "zustand";
import { deepEqual } from "@/core/lib/deep-equal";
import { type AspectId, normalizeCrop } from "../lib/crop-geometry";

/** Lưới hướng dẫn bố cục trong công cụ Cắt (phím `O` để đổi). */
export type CropGuide = "thirds" | "grid" | "golden" | "diagonal" | "none";

/** Thứ tự xoay vòng của lưới hướng dẫn. */
export const CROP_GUIDES: readonly CropGuide[] = ["thirds", "grid", "golden", "diagonal", "none"];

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
  /** Đang mở công cụ Cắt & Xoay. */
  cropMode: boolean;
  /** Vùng cắt lúc mở công cụ (để Huỷ). */
  cropStart: CropRect | null;
  /** Tỉ lệ khung cắt đang khoá. */
  cropAspect: AspectId;
  /** Lưới hướng dẫn bố cục. */
  cropGuide: CropGuide;

  /** Khởi tạo recipe khi mở ảnh mới hoặc nạp từ lịch sử. */
  hydrate: (recipe: EditRecipe) => void;
  /** Cập nhật recipe từ thanh trượt (ghi một mốc Undo nếu `commitUndo = true`). */
  updateRecipe: (
    updater: (prev: EditRecipe) => EditRecipe,
    label: string,
    commitUndo?: boolean,
  ) => void;
  /** Bỏ mọi chỉnh sửa của người dùng; kết quả cân theo cảnh (`normalize`) giữ nguyên. */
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
  /** Mở công cụ Cắt (tắt chế độ xem Trước). */
  enterCrop: () => void;
  /** Đóng công cụ Cắt, giữ vùng cắt (vùng cắt toàn ảnh không xoay lưu thành `null`). */
  finishCrop: () => void;
  /** Đóng công cụ Cắt và trả vùng cắt về như lúc mở (ghi một mốc Undo nếu có đổi). */
  cancelCrop: () => void;
  /** Đổi tỉ lệ khoá. */
  setCropAspect: (aspect: AspectId) => void;
  /** Chuyển sang lưới hướng dẫn kế tiếp. */
  cycleCropGuide: () => void;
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
  cropMode: false,
  cropStart: null,
  cropAspect: "original",
  cropGuide: "thirds",

  hydrate: (recipe) =>
    set({
      recipe,
      dirty: false,
      lastLabel: "Nạp recipe",
      beforeMode: false,
      past: [],
      future: [],
      cropMode: false,
      cropStart: null,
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
      recipe: { ...defaultRecipe(), normalize: s.recipe.normalize },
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

  enterCrop: () => set((s) => ({ cropMode: true, cropStart: s.recipe.crop, beforeMode: false })),

  finishCrop: () =>
    set((s) => {
      const crop = normalizeCrop(s.recipe.crop);
      const changed = crop !== s.recipe.crop;
      return {
        cropMode: false,
        cropStart: null,
        ...(changed ? { recipe: { ...s.recipe, crop }, dirty: true } : {}),
      };
    }),

  cancelCrop: () =>
    set((s) => {
      if (deepEqual(s.recipe.crop, s.cropStart)) return { cropMode: false, cropStart: null };
      return {
        cropMode: false,
        cropStart: null,
        recipe: { ...s.recipe, crop: s.cropStart },
        dirty: true,
        lastLabel: "Huỷ cắt",
        past: [...s.past.slice(-(MAX_UNDO - 1)), s.recipe],
        future: [],
      };
    }),

  setCropAspect: (cropAspect) => set({ cropAspect }),
  cycleCropGuide: () =>
    set((s) => ({
      cropGuide:
        CROP_GUIDES[(CROP_GUIDES.indexOf(s.cropGuide) + 1) % CROP_GUIDES.length] ?? "thirds",
    })),
  setHistogram: (histogram) => set({ histogram }),
}));
