/**
 * @module modules/normalize/store/normalize.store
 * State UI của màn Cảnh (Zustand): cảnh và ảnh đang chọn, chế độ xem, phần chỉnh đang kéo, và việc
 * sẽ làm khi đo xong. Giữ nguyên khi rời màn (vd. mở một ảnh ở Chỉnh màu rồi quay lại).
 */
import { create } from "zustand";
import { NO_SELECTION, type Selection, selectOne } from "@/core/lib/selection";
import type { NormalizeSettings, SceneOffsets } from "../types";

/** Phần chỉnh đang kéo của một cảnh, chưa ghi xong. Trường thiếu = chưa đụng tới. */
export interface SceneDraft {
  /** Cảnh đang chỉnh. */
  sceneId: number;
  /** Giá trị mới (tuyệt đối, không phải phần chênh). */
  offsets: Partial<SceneOffsets>;
}

/** Việc sẽ làm khi đo xong một dự án. */
export interface MeasurePlan {
  /** Thư mục dự án. */
  root: string;
  /** Đo xong thì cân luôn. */
  thenBalance: boolean;
}

/** Cỡ ô nhỏ nhất và lớn nhất (px). */
export const TILE_SIZE = { min: 160, max: 420 } as const;

/** Trạng thái màn Cảnh. */
export interface NormalizeState extends Selection {
  /** Dự án mà cảnh và vùng chọn bên dưới thuộc về. */
  projectRoot: string | null;
  /** Cảnh đang xem; `null` hoặc không còn tồn tại = cảnh đầu tiên. */
  sceneId: number | null;
  /** Đang xem ảnh trước khi cân. */
  before: boolean;
  /** Danh sách chỉ hiện cảnh cần duyệt. */
  onlyReview: boolean;
  /** Bề rộng mong muốn của ô ảnh (px). */
  tileSize: number;
  /** Phần chỉnh đang kéo của một cảnh. */
  draft: SceneDraft | null;
  /** Thiết lập chung đang kéo, chưa ghi xong. */
  settingsDraft: Partial<NormalizeSettings> | null;
  /** Việc sẽ làm khi đo xong; `null` = từ lúc mở app chưa ai bấm Cân hay Dừng. */
  measurePlan: MeasurePlan | null;

  /** Vào màn với một dự án; đổi sang dự án khác thì bỏ mọi thứ đang chọn. */
  enterProject: (root: string) => void;
  /** Mở một cảnh; bỏ vùng chọn của cảnh trước. */
  openScene: (sceneId: number) => void;
  /** Đặt vùng chọn. */
  setSelection: (selection: Selection) => void;
  /** Chọn một ảnh. */
  selectPhoto: (photoId: number) => void;
  /** Bỏ chọn. */
  clearSelection: () => void;
  /** Đổi giữa trước và sau khi cân. */
  toggleBefore: () => void;
  /** Lọc cảnh cần duyệt. */
  setOnlyReview: (onlyReview: boolean) => void;
  /** Đặt cỡ ô (px). */
  setTileSize: (tileSize: number) => void;
  /** Cập nhật phần chỉnh đang kéo của một cảnh, giữ các trường đã đụng tới. Chuyển về xem "sau". */
  dragScene: (sceneId: number, offsets: Partial<SceneOffsets>) => void;
  /** Bỏ phần chỉnh đang kéo nếu nó vẫn là `draft` (người dùng chưa kéo tiếp). */
  settleDraft: (draft: SceneDraft) => void;
  /** Cập nhật thiết lập chung đang kéo. Chuyển về xem "sau". */
  dragSettings: (settings: Partial<NormalizeSettings>) => void;
  /** Bỏ thiết lập đang kéo nếu nó vẫn là `draft`. */
  settleSettings: (draft: Partial<NormalizeSettings>) => void;
  /** Đặt việc sẽ làm khi đo xong. */
  setMeasurePlan: (measurePlan: MeasurePlan) => void;
}

/** Store Zustand của màn Cảnh. */
export const useNormalizeStore = create<NormalizeState>((set) => ({
  ...NO_SELECTION,
  projectRoot: null,
  sceneId: null,
  before: false,
  onlyReview: false,
  tileSize: 240,
  draft: null,
  settingsDraft: null,
  measurePlan: null,

  enterProject: (projectRoot) =>
    set((s) =>
      s.projectRoot === projectRoot
        ? s
        : { ...NO_SELECTION, projectRoot, sceneId: null, draft: null, settingsDraft: null },
    ),
  openScene: (sceneId) =>
    set((s) => (s.sceneId === sceneId ? s : { sceneId, ...NO_SELECTION, draft: null })),
  setSelection: (selection) => set(selection),
  selectPhoto: (photoId) => set(selectOne(photoId)),
  clearSelection: () => set(NO_SELECTION),
  toggleBefore: () => set((s) => ({ before: !s.before })),
  setOnlyReview: (onlyReview) => set({ onlyReview }),
  setTileSize: (tileSize) =>
    set({ tileSize: Math.min(TILE_SIZE.max, Math.max(TILE_SIZE.min, Math.round(tileSize))) }),
  dragScene: (sceneId, offsets) =>
    set((s) => ({
      before: false,
      draft: {
        sceneId,
        offsets: s.draft?.sceneId === sceneId ? { ...s.draft.offsets, ...offsets } : offsets,
      },
    })),
  settleDraft: (draft) => set((s) => (s.draft === draft ? { draft: null } : s)),
  dragSettings: (settings) =>
    set((s) => ({ before: false, settingsDraft: { ...s.settingsDraft, ...settings } })),
  settleSettings: (draft) => set((s) => (s.settingsDraft === draft ? { settingsDraft: null } : s)),
  setMeasurePlan: (measurePlan) => set({ measurePlan }),
}));
