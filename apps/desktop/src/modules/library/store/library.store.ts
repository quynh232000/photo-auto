/**
 * @module modules/library/store/library.store
 * State UI cục bộ của module Thư viện (Zustand): bộ lọc, vùng chọn ảnh, ảnh đang xem lớn, đang giữ phím xem ảnh gốc,
 * kích thước ô lưới, tiến độ nhập nền và lời nhắc khôi phục sidecar `.pa.json`.
 */
import { create } from "zustand";
import {
  NO_SELECTION,
  type Selection,
  selectOne,
  selectRange,
  toggleOne,
} from "@/core/lib/selection";
import type { ColorLabel, Flag, PhotoFilter } from "../types";

/** Trạng thái UI của màn hình Thư viện. */
export interface LibraryState extends Selection {
  /** Bộ lọc đang áp dụng cho lưới. */
  filter: PhotoFilter;
  /** Ảnh đang mở chế độ xem lớn (Loupe), `null` nếu đang ở chế độ lưới. */
  loupePhotoId: number | null;
  /** Nhóm chụp liên tiếp đang mở màn duyệt, `null` nếu không mở. */
  burstReviewId: number | null;
  /** Mọi ảnh đang hiện JPEG của máy thay vì bản đã chỉnh, để so. */
  showOriginal: boolean;
  /** Chiều rộng mong muốn của mỗi ô ảnh trên lưới (px, 140–320). */
  tileSize: number;
  /** Tiến độ job nhập gần nhất (0..1), `null` khi không có job đang chạy. */
  importProgress: number | null;
  /**
   * Số lần nhập đã xong trong phiên (tăng sau mỗi job nhập `done`). Lớn hơn 0 thì mới kiểm tra
   * sidecar, để mở dự án không hỏi lại những ảnh người dùng đã bỏ qua.
   */
  importsFinished: number;
  /** Người dùng đã bấm "Bỏ qua" lời nhắc khôi phục của lần nhập gần nhất. */
  sidecarPromptDismissed: boolean;

  /** Đặt bộ lọc cờ (`undefined` để bỏ lọc). */
  setFlagFilter: (flag: Flag | undefined) => void;
  /** Đặt số sao tối thiểu (`undefined` để bỏ lọc). */
  setMinRatingFilter: (minRating: number | undefined) => void;
  /** Đặt bộ lọc nhãn màu (`undefined` để bỏ lọc). */
  setColorLabelFilter: (colorLabel: ColorLabel | undefined) => void;
  /** Đặt bộ lọc thư mục nguồn (`undefined` để xem tất cả). */
  setSourceFilter: (sourceId: number | undefined) => void;
  /** Đặt điểm AI tối thiểu 0..1 (`undefined` để bỏ lọc). */
  setMinScoreFilter: (minScore: number | undefined) => void;
  /** Đặt bộ lọc bộ sưu tập (`undefined` để bỏ lọc). */
  setCollectionFilter: (collectionId: number | undefined) => void;
  /** Chỉ hiện ảnh đã chỉnh (`true`) hoặc chưa chỉnh (`false`); `undefined` để bỏ lọc. */
  setEditedFilter: (edited: boolean | undefined) => void;
  /** Mở một bộ sưu tập: bỏ mọi bộ lọc khác để thấy đủ ảnh trong đó. */
  openCollection: (collectionId: number) => void;
  /** Bật/tắt thu gọn nhóm chụp liên tiếp. */
  setCollapseBursts: (collapse: boolean) => void;
  /** Xoá toàn bộ bộ lọc. */
  clearFilters: () => void;

  /** Chọn một ảnh duy nhất và đặt làm ảnh đang trỏ. */
  selectSingle: (id: number) => void;
  /** Bật/tắt chọn một ảnh (Ctrl/Cmd + Click). */
  toggleSelect: (id: number) => void;
  /** Chọn dải từ ảnh đang trỏ tới `targetId` theo thứ tự hiện hành `orderedIds` (Shift + Click). */
  selectRange: (orderedIds: number[], targetId: number) => void;
  /** Xoá vùng chọn. */
  clearSelection: () => void;

  /** Mở/đóng chế độ xem lớn cho một ảnh. */
  setLoupePhotoId: (id: number | null) => void;
  /** Mở/đóng màn duyệt một nhóm. */
  setBurstReviewId: (id: number | null) => void;
  /** Xem ảnh gốc, hoặc về lại bản đã chỉnh. */
  setShowOriginal: (on: boolean) => void;
  /** Đặt kích thước ô lưới (kẹp trong 140–320 px). */
  setTileSize: (size: number) => void;
  /** Cập nhật tiến độ nhập nền. */
  setImportProgress: (progress: number | null) => void;
  /** Ghi nhận một job nhập vừa xong: bật lại lời nhắc khôi phục sidecar. */
  markImportFinished: () => void;
  /** Ẩn lời nhắc khôi phục sidecar tới lần nhập sau. */
  dismissSidecarPrompt: () => void;
  /** Đặt lại toàn bộ state (khi đóng hoặc đổi dự án). */
  reset: () => void;
}

const initialState = {
  ...NO_SELECTION,
  filter: {} as PhotoFilter,
  loupePhotoId: null as number | null,
  burstReviewId: null as number | null,
  showOriginal: false,
  tileSize: 200,
  importProgress: null as number | null,
  importsFinished: 0,
  sidecarPromptDismissed: false,
};

/** Store Zustand cho màn hình Thư viện. */
export const useLibraryStore = create<LibraryState>((set) => ({
  ...initialState,

  setFlagFilter: (flag) => set((s) => ({ filter: { ...s.filter, flag }, ...NO_SELECTION })),
  setMinRatingFilter: (minRating) =>
    set((s) => ({ filter: { ...s.filter, minRating }, ...NO_SELECTION })),
  setColorLabelFilter: (colorLabel) =>
    set((s) => ({ filter: { ...s.filter, colorLabel }, ...NO_SELECTION })),
  setSourceFilter: (sourceId) =>
    set((s) => ({ filter: { ...s.filter, sourceId }, ...NO_SELECTION })),
  setMinScoreFilter: (minScore) =>
    set((s) => ({ filter: { ...s.filter, minScore }, ...NO_SELECTION })),
  setCollectionFilter: (collectionId) =>
    set((s) => ({ filter: { ...s.filter, collectionId }, ...NO_SELECTION })),
  setEditedFilter: (edited) => set((s) => ({ filter: { ...s.filter, edited }, ...NO_SELECTION })),
  openCollection: (collectionId) => set({ filter: { collectionId }, ...NO_SELECTION }),
  setCollapseBursts: (collapse) =>
    set((s) => ({
      filter: { ...s.filter, collapseBursts: collapse || undefined },
      ...NO_SELECTION,
    })),
  clearFilters: () => set({ filter: {}, ...NO_SELECTION }),

  selectSingle: (id) => set(selectOne(id)),
  toggleSelect: (id) => set((s) => toggleOne(s, id)),
  selectRange: (orderedIds, targetId) => set((s) => selectRange(s, orderedIds, targetId)),
  clearSelection: () => set(NO_SELECTION),

  setLoupePhotoId: (loupePhotoId) => set({ loupePhotoId }),
  setBurstReviewId: (burstReviewId) => set({ burstReviewId }),
  setShowOriginal: (showOriginal) => set({ showOriginal }),
  setTileSize: (size) => set({ tileSize: Math.max(140, Math.min(320, Math.round(size))) }),
  setImportProgress: (importProgress) => set({ importProgress }),
  markImportFinished: () =>
    set((s) => ({ importsFinished: s.importsFinished + 1, sidecarPromptDismissed: false })),
  dismissSidecarPrompt: () => set({ sidecarPromptDismissed: true }),
  reset: () => set(initialState),
}));

/**
 * Có bộ lọc nào đang bật.
 * @param filter bộ lọc hiện tại
 */
export function hasActiveFilter(filter: PhotoFilter): boolean {
  return Object.values(filter).some((v) => v !== undefined);
}
