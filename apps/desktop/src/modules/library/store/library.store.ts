/**
 * @module modules/library/store/library.store
 * State UI cục bộ của module Thư viện (Zustand): bộ lọc, vùng chọn ảnh, ảnh đang xem lớn,
 * kích thước ô lưới, tiến độ nhập nền và lời nhắc khôi phục sidecar `.pa.json`.
 */
import { create } from "zustand";
import type { ColorLabel, Flag, PhotoFilter } from "../types";

/** Trạng thái UI của màn hình Thư viện. */
export interface LibraryState {
  /** Bộ lọc đang áp dụng cho lưới. */
  filter: PhotoFilter;
  /** Danh sách id ảnh đang được chọn. */
  selectedIds: number[];
  /** Ảnh đang được trỏ (dùng cho điều hướng bàn phím và chọn dải Shift+Click). */
  activeId: number | null;
  /** Ảnh đang mở chế độ xem lớn (Loupe), `null` nếu đang ở chế độ lưới. */
  loupePhotoId: number | null;
  /** Nhóm chụp liên tiếp đang mở màn duyệt, `null` nếu không mở. */
  burstReviewId: number | null;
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
  filter: {} as PhotoFilter,
  selectedIds: [] as number[],
  activeId: null as number | null,
  loupePhotoId: null as number | null,
  burstReviewId: null as number | null,
  tileSize: 200,
  importProgress: null as number | null,
  importsFinished: 0,
  sidecarPromptDismissed: false,
};

/** Store Zustand cho màn hình Thư viện. */
export const useLibraryStore = create<LibraryState>((set) => ({
  ...initialState,

  setFlagFilter: (flag) =>
    set((s) => ({ filter: { ...s.filter, flag }, selectedIds: [], activeId: null })),
  setMinRatingFilter: (minRating) =>
    set((s) => ({ filter: { ...s.filter, minRating }, selectedIds: [], activeId: null })),
  setColorLabelFilter: (colorLabel) =>
    set((s) => ({ filter: { ...s.filter, colorLabel }, selectedIds: [], activeId: null })),
  setSourceFilter: (sourceId) =>
    set((s) => ({ filter: { ...s.filter, sourceId }, selectedIds: [], activeId: null })),
  setMinScoreFilter: (minScore) =>
    set((s) => ({ filter: { ...s.filter, minScore }, selectedIds: [], activeId: null })),
  setCollapseBursts: (collapse) =>
    set((s) => ({
      filter: { ...s.filter, collapseBursts: collapse || undefined },
      selectedIds: [],
      activeId: null,
    })),
  clearFilters: () => set({ filter: {}, selectedIds: [], activeId: null }),

  selectSingle: (id) => set({ selectedIds: [id], activeId: id }),
  toggleSelect: (id) =>
    set((s) => {
      const exists = s.selectedIds.includes(id);
      const next = exists ? s.selectedIds.filter((x) => x !== id) : [...s.selectedIds, id];
      return { selectedIds: next, activeId: id };
    }),
  selectRange: (orderedIds, targetId) =>
    set((s) => {
      const anchor = s.activeId ?? targetId;
      const a = orderedIds.indexOf(anchor);
      const b = orderedIds.indexOf(targetId);
      if (a === -1 || b === -1) {
        return { selectedIds: [targetId], activeId: targetId };
      }
      const [start, end] = a < b ? [a, b] : [b, a];
      return { selectedIds: orderedIds.slice(start, end + 1), activeId: targetId };
    }),
  clearSelection: () => set({ selectedIds: [], activeId: null }),

  setLoupePhotoId: (loupePhotoId) => set({ loupePhotoId }),
  setBurstReviewId: (burstReviewId) => set({ burstReviewId }),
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
