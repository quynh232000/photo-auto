/**
 * @module modules/develop/store/develop.store
 * State UI cục bộ của màn hình Develop (Zustand): recipe đang kéo trực tiếp ở 60 fps,
 * chế độ so sánh Trước/Sau, LUT 3D đang nạp trên GPU, ngăn xếp Undo/Redo cục bộ và trạng thái
 * hai công cụ vẽ thẳng lên ảnh: Cắt & Xoay (đang mở, tỉ lệ khoá, lưới hướng dẫn) và Xoá vật thể (đang mở, cỡ cọ,
 * vùng đang chọn); cùng công cụ Bóp eo, Chỉnh từng vùng và ống hút cân bằng trắng. Mỗi lúc chỉ mở một công cụ.
 *
 * `photoId` cho biết `recipe` là của ảnh nào. Lúc vừa chuyển ảnh, recipe của ảnh mới còn đang đọc thì store vẫn
 * giữ ảnh cũ: chỗ nào vẽ hoặc lưu đều theo `photoId` này, không theo đường dẫn đang mở.
 *
 * `creativeLut` đi theo `recipe.lut_ref.hash` qua hook `useCreativeLutSync`; chỉ hook đó và
 * nút chọn `.cube` được đặt giá trị này.
 */
import {
  type CropRect,
  defaultRecipe,
  type EditRecipe,
  type HistogramData,
  type LocalArea,
  type LocalStroke,
  type Lut3DData,
  localOf,
  MAX_LOCAL_AREAS,
  type RetouchOp,
  retouchOf,
  type ScenePixels,
  type WaistOp,
} from "@photo-auto/gl-pipeline";
import { create } from "zustand";
import { deepEqual } from "@/core/lib/deep-equal";
import { type AspectId, normalizeCrop, type Size } from "../lib/crop-geometry";
import { DEFAULT_LOCAL_BRUSH } from "../lib/local-geometry";
import {
  PERSON_IDLE,
  type PersonStatus,
  RETOUCH_IDLE,
  type RetouchStatus,
  SKIN_IDLE,
  type SkinStatus,
} from "../lib/photo-images";
import { clampBrush, DEFAULT_BRUSH } from "../lib/retouch-geometry";

/** Lưới hướng dẫn bố cục trong công cụ Cắt (phím `O` để đổi). */
export type CropGuide = "thirds" | "grid" | "golden" | "diagonal" | "none";

/** Thứ tự xoay vòng của lưới hướng dẫn. */
export const CROP_GUIDES: readonly CropGuide[] = ["thirds", "grid", "golden", "diagonal", "none"];

/** Cọ của công cụ Chỉnh từng vùng: tô thêm vào vùng, hoặc bớt đi. */
export type LocalBrush = "add" | "erase";

/** Dữ liệu LUT sáng tạo đang nạp trên phiên Develop hiện tại. */
export interface ActiveCreativeLut {
  /** Hash nội dung `sha256:<hex>` (khớp `recipe.lut_ref.hash` khi đã nạp xong). */
  hash: string;
  /** Tên hiển thị. */
  name: string;
  /** Dữ liệu LUT phẳng cho `GlColorPipeline`. */
  lut: Lut3DData;
}

/** Lỗi nạp một LUT sáng tạo. */
export interface CreativeLutError {
  /** Hash của LUT không nạp được. */
  hash: string;
  /** Lý do, hiện được cho người dùng. */
  message: string;
}

/** Ảnh đang hiện trên canvas. */
export interface ShownFrame {
  /** Ảnh nào. */
  photoId: number;
  /** Kích thước (px). */
  size: Size;
  /** Nền phơi sáng của ảnh (EV); `null` khi mới có JPEG của máy, file gốc chưa giải mã xong. */
  baselineEv: number | null;
}

/** Vẽ ảnh đang mở thành ảnh nhỏ theo một recipe khác; xem `GlColorPipeline.renderThumbnail`. */
export type RenderThumb = (
  recipe: EditRecipe,
  lut: Lut3DData | null,
  edge: number,
) => Promise<ImageData | null>;

/** Một preset đang được xem thử trên ảnh lớn, chưa áp vào recipe. */
export interface PresetPreview {
  /** Tên preset. */
  name: string;
  /** Recipe lúc bắt đầu xem thử. Recipe đổi sang bản khác thì bản xem thử này hết hiệu lực. */
  of: EditRecipe;
  /** Recipe sau khi áp thử. */
  recipe: EditRecipe;
  /** LUT sáng tạo của `recipe`, `null` khi không dùng. */
  lut: Lut3DData | null;
}

/** Trạng thái Zustand của màn hình Develop. */
export interface DevelopState {
  /** Ảnh mà `recipe` thuộc về; `null` khi chưa nạp ảnh nào. */
  photoId: number | null;
  /** Recipe đang hiển thị real-time trên WebGL2. */
  recipe: EditRecipe;
  /** Ảnh đang hiện; có thể còn là của ảnh trước trong lúc ảnh mới đang mở. */
  frame: ShownFrame | null;
  /** Đánh dấu có thay đổi chưa lưu xuống SQLite. */
  dirty: boolean;
  /** Nhãn thao tác gần nhất để ghi vào lịch sử khi lưu. */
  lastLabel: string;
  /** Chế độ xem Trước (ảnh gốc chưa chỉnh). */
  beforeMode: boolean;
  /** LUT 3D sáng tạo đang nạp trên GPU (nếu có). */
  creativeLut: ActiveCreativeLut | null;
  /** Lỗi nạp LUT mà recipe tham chiếu (LUT không có trong dự án, recipe cũ…), `null` nếu ổn. */
  creativeLutError: CreativeLutError | null;
  /** Histogram RGB + Luma mới nhất tính từ WebGL2. */
  histogram: HistogramData | null;
  /** Vùng da của ảnh đang hiện đã tìm được chưa; do vùng xem ghi vào. */
  skinStatus: SkinStatus;
  /** Số lần giao diện xin tìm vùng da của ảnh đang mở; 0 = chưa cần, trừ khi recipe đã có chỉnh da. */
  skinRequests: number;
  /** Mục Da đang chỉnh riêng từng người; tắt khi sang ảnh khác. */
  skinByPerson: boolean;
  /** Người đang chỉnh, là vị trí trong `skinStatus.place.faces`; 0 = mặt lớn nhất. */
  skinFace: number;
  /** Người mà con trỏ đang trỏ tới ở mục Da, để chỉ ra trên ảnh. */
  skinPointed: number | null;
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
  /** Đang mở công cụ Xoá vật thể; giữ nguyên khi sang ảnh khác. */
  retouchMode: boolean;
  /** Bán kính cọ xoá, theo tỉ lệ cạnh dài của ảnh. */
  brushRadius: number;
  /** Đang mở công cụ Bóp eo; giữ nguyên khi sang ảnh khác. */
  waistMode: boolean;
  /** Đang mở công cụ Chỉnh từng vùng; giữ nguyên khi sang ảnh khác. */
  localMode: boolean;
  /** Vùng đang chọn (`LocalArea.id`). */
  localSelected: string | null;
  /** Cọ đang cầm trong công cụ Chỉnh từng vùng, `null` = không cầm cọ. */
  localBrush: LocalBrush | null;
  /** Bán kính cọ của công cụ đó, theo tỉ lệ cạnh dài của ảnh. */
  localRadius: number;
  /** Tô đỏ vùng đang chọn cả khi nó đã được chỉnh. */
  localShown: boolean;
  /** Mask người của ảnh đang hiện; do vùng xem ghi vào. */
  personStatus: PersonStatus;
  /** Số lần người dùng bấm thử tìm người lại. */
  personRetries: number;
  /** Đang chờ người dùng bấm vào chỗ trắng để cân màu; tắt khi sang ảnh khác. */
  whiteMode: boolean;
  /**
   * Đọc ảnh đang hiện, tuyến tính và chưa chỉnh màu, thu về cạnh dài tối đa (px); `null` khi chưa có ảnh. Do vùng
   * xem đặt, vì chỉ nó giữ hình trên GPU.
   */
  readScene: ((maxEdge: number) => ScenePixels | null) | null;
  /** Vẽ ảnh nhỏ cho các ô preset; đổi sang hàm mới mỗi khi hình đang mở đổi, `null` khi chưa có ảnh. Do vùng xem đặt. */
  renderThumb: RenderThumb | null;
  /** Preset đang xem thử trên ảnh lớn. */
  preview: PresetPreview | null;
  /** Phép sửa đang chọn trong công cụ đang mở (`RetouchOp.id`). */
  retouchSelected: string | null;
  /** Việc dựng các vùng xoá của ảnh đang hiện; do vùng xem ghi vào. */
  retouchStatus: RetouchStatus;
  /** Số lần người dùng bấm thử lại lần xoá bị lỗi. */
  retouchRetries: number;

  /** Nạp recipe của một ảnh vừa mở; xoá ngăn xếp Undo/Redo và đóng công cụ Cắt. */
  hydrate: (photoId: number, recipe: EditRecipe) => void;
  /** Rời màn Develop: bỏ mọi thứ thuộc về ảnh đang mở. */
  release: () => void;
  /** Báo ảnh vừa lên canvas. */
  setFrame: (frame: ShownFrame) => void;
  /** Cập nhật recipe từ thanh trượt (ghi một mốc Undo nếu `commitUndo = true`). */
  updateRecipe: (
    updater: (prev: EditRecipe) => EditRecipe,
    label: string,
    commitUndo?: boolean,
  ) => void;
  /** Bỏ mọi chỉnh sửa của người dùng; kết quả cân theo cảnh (`normalize`) và engine màu giữ nguyên. */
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
  setCreativeLutError: (error: CreativeLutError | null) => void;
  /** Cập nhật dữ liệu histogram mới nhất. */
  setHistogram: (histogram: HistogramData | null) => void;
  /** Ghi trạng thái tìm vùng da. */
  setSkinStatus: (status: SkinStatus) => void;
  /** Xin tìm vùng da của ảnh đang mở ngay từ bây giờ; lần trước lỗi thì thử lại. */
  requestSkin: () => void;
  /** Bật hoặc tắt chỉnh da từng người; bật thì tìm khuôn mặt luôn. */
  setSkinByPerson: (on: boolean) => void;
  /** Chọn người cần chỉnh da. */
  selectSkinFace: (face: number) => void;
  /** Trỏ vào một người, `null` = thôi. */
  pointSkinFace: (face: number | null) => void;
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
  /** Mở công cụ Xoá vật thể (đóng công cụ Cắt, tắt chế độ xem Trước). */
  enterRetouch: () => void;
  /** Đóng công cụ Xoá vật thể; các vùng đã xoá giữ nguyên. */
  finishRetouch: () => void;
  /** Mở công cụ Bóp eo (đóng các công cụ khác, tắt chế độ xem Trước). */
  enterWaist: () => void;
  /** Đóng công cụ Bóp eo; các chỗ đã bóp giữ nguyên. */
  finishWaist: () => void;
  /** Mở công cụ Chỉnh từng vùng (đóng các công cụ khác, tắt chế độ xem Trước). */
  enterLocal: () => void;
  /** Đóng công cụ Chỉnh từng vùng; các vùng giữ nguyên. */
  finishLocal: () => void;
  /** Thêm một vùng và chọn nó (ghi một mốc Undo); vùng trống thì cầm cọ luôn. Đã đủ số vùng thì không làm gì. */
  addLocal: (area: LocalArea) => void;
  /** Sửa một vùng; `commitUndo` ghi một mốc Undo. */
  updateLocal: (
    id: string,
    change: Partial<Omit<LocalArea, "id">>,
    label: string,
    commitUndo?: boolean,
  ) => void;
  /** Nối một nét cọ vào một vùng (ghi một mốc Undo). */
  addLocalStroke: (id: string, stroke: LocalStroke) => void;
  /** Bỏ một vùng (ghi một mốc Undo). */
  removeLocal: (id: string) => void;
  /** Chọn một vùng và buông cọ. */
  selectLocal: (id: string | null) => void;
  /** Cầm cọ tô thêm, bớt đi, hoặc buông cọ. */
  setLocalBrush: (brush: LocalBrush | null) => void;
  /** Đổi cỡ cọ (tỉ lệ cạnh dài), tự giới hạn trong khoảng cho phép. */
  setLocalRadius: (radius: number) => void;
  /** Bật hoặc tắt tô đỏ vùng đang chọn. */
  toggleLocalShown: () => void;
  /** Ghi trạng thái tìm người. */
  setPersonStatus: (status: PersonStatus) => void;
  /** Thử tìm người lại. */
  retryPerson: () => void;
  /** Mở ống hút cân bằng trắng (đóng các công cụ khác, tắt chế độ xem Trước). */
  enterWhite: () => void;
  /** Đóng ống hút cân bằng trắng. */
  finishWhite: () => void;
  /** Vùng xem báo cách đọc ảnh đang hiện, `null` = hết đọc được. */
  setReadScene: (readScene: DevelopState["readScene"]) => void;
  /** Vùng xem báo cách vẽ ảnh nhỏ, `null` = hết vẽ được. */
  setRenderThumb: (renderThumb: RenderThumb | null) => void;
  /** Xem thử một preset trên ảnh lớn, `null` = thôi. */
  setPreview: (preview: PresetPreview | null) => void;
  /** Sửa một lần bóp eo; `commitUndo` ghi một mốc Undo. */
  updateWaist: (
    id: string,
    change: Partial<Pick<WaistOp, "from" | "to" | "reach" | "amount">>,
    label: string,
    commitUndo?: boolean,
  ) => void;
  /** Đổi cỡ cọ (tỉ lệ cạnh dài), tự giới hạn trong khoảng cho phép. */
  setBrushRadius: (radius: number) => void;
  /** Chọn một phép sửa, `null` = bỏ chọn. */
  selectRetouch: (id: string | null) => void;
  /** Thêm một phép sửa và chọn nó (ghi một mốc Undo). */
  addRetouch: (op: RetouchOp) => void;
  /** Dựng lại một vùng theo cách khác (ghi một mốc Undo). */
  varyRetouch: (id: string) => void;
  /** Bỏ một phép sửa, trả lại điểm ảnh gốc (ghi một mốc Undo). */
  removeRetouch: (id: string) => void;
  /** Ghi trạng thái dựng các vùng xoá. */
  setRetouchStatus: (status: RetouchStatus) => void;
  /** Thử lại lần xoá bị lỗi. */
  retryRetouch: () => void;
}

const MAX_UNDO = 40;

/** Phần state thuộc về ảnh đang mở, lúc chưa chỉnh gì. */
const untouched = () => ({
  dirty: false,
  lastLabel: "Chỉnh màu",
  beforeMode: false,
  past: [],
  future: [],
  cropMode: false,
  cropStart: null,
  whiteMode: false,
  skinRequests: 0,
  skinByPerson: false,
  skinFace: 0,
  skinPointed: null,
  retouchSelected: null,
  localSelected: null,
  localBrush: null,
  preview: null,
});

/** Đóng mọi công cụ trừ Cắt ({@link closeCrop}), và tắt chế độ xem Trước. */
const closeTools = {
  retouchMode: false,
  waistMode: false,
  localMode: false,
  whiteMode: false,
  retouchSelected: null,
  localSelected: null,
  localBrush: null,
  beforeMode: false,
} as const;

/** Recipe với các vùng chỉnh này. Hết vùng thì bỏ hẳn trường `local`, như Rust lưu, để bản đọc lại so ra vẫn bằng. */
export function withLocal({ local: _, ...rest }: EditRecipe, local: readonly LocalArea[]) {
  return local.length > 0 ? { ...rest, local: [...local] } : rest;
}

/** Vùng chọn sẵn khi mở công cụ Chỉnh từng vùng. */
const firstArea = (recipe: EditRecipe) => localOf(recipe)[0]?.id ?? null;

/** Đóng công cụ Cắt nếu đang mở, giữ vùng cắt. */
const closeCrop = (s: DevelopState) =>
  s.cropMode
    ? {
        cropMode: false,
        cropStart: null,
        recipe: { ...s.recipe, crop: normalizeCrop(s.recipe.crop) },
      }
    : {};

/** Mốc Undo mới cộng thay đổi của recipe. */
const edited = (s: DevelopState, recipe: EditRecipe, lastLabel: string) => ({
  recipe,
  dirty: true,
  lastLabel,
  past: [...s.past.slice(-(MAX_UNDO - 1)), s.recipe],
  future: [],
});

/** Store Zustand cho màn hình Develop. */
export const useDevelopStore = create<DevelopState>((set) => ({
  photoId: null,
  recipe: defaultRecipe(),
  frame: null,
  creativeLut: null,
  creativeLutError: null,
  histogram: null,
  skinStatus: SKIN_IDLE,
  cropAspect: "original",
  cropGuide: "thirds",
  retouchMode: false,
  waistMode: false,
  localMode: false,
  localRadius: DEFAULT_LOCAL_BRUSH,
  localShown: false,
  personStatus: PERSON_IDLE,
  personRetries: 0,
  brushRadius: DEFAULT_BRUSH,
  retouchStatus: RETOUCH_IDLE,
  retouchRetries: 0,
  readScene: null,
  renderThumb: null,
  ...untouched(),

  hydrate: (photoId, recipe) =>
    set({ photoId, recipe, ...untouched(), localSelected: firstArea(recipe) }),
  release: () =>
    set({
      photoId: null,
      recipe: defaultRecipe(),
      frame: null,
      histogram: null,
      retouchMode: false,
      waistMode: false,
      localMode: false,
      ...untouched(),
    }),
  setFrame: (frame) => set({ frame }),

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
      recipe: {
        ...defaultRecipe(),
        engine_version: s.recipe.engine_version,
        normalize: s.recipe.normalize,
      },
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

  enterCrop: () =>
    set((s) => ({
      ...closeTools,
      cropMode: true,
      cropStart: s.recipe.crop,
    })),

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

  enterRetouch: () =>
    set((s) => ({
      ...closeCrop(s),
      ...closeTools,
      retouchMode: true,
    })),
  finishRetouch: () => set({ retouchMode: false, retouchSelected: null }),
  enterWaist: () =>
    set((s) => ({
      ...closeCrop(s),
      ...closeTools,
      waistMode: true,
      // Đã có chỗ bóp thì chọn sẵn, để thanh trượt dùng được ngay.
      retouchSelected: retouchOf(s.recipe).find((op) => op.kind === "waist")?.id ?? null,
    })),
  finishWaist: () => set({ waistMode: false, retouchSelected: null }),
  enterLocal: () =>
    set((s) => ({
      ...closeCrop(s),
      ...closeTools,
      localMode: true,
      localSelected: firstArea(s.recipe),
    })),
  finishLocal: () => set({ localMode: false, localBrush: null }),
  addLocal: (area) =>
    set((s) => {
      const areas = localOf(s.recipe);
      if (areas.length >= MAX_LOCAL_AREAS) return s;
      return {
        ...edited(s, { ...s.recipe, local: [...areas, area] }, "Thêm vùng chỉnh"),
        localSelected: area.id,
        localBrush: area.shape.kind === "brush" ? "add" : null,
      };
    }),
  updateLocal: (id, change, label, commitUndo = false) =>
    set((s) => {
      const local = localOf(s.recipe).map((a) => (a.id === id ? { ...a, ...change } : a));
      const recipe = { ...s.recipe, local };
      return commitUndo ? edited(s, recipe, label) : { recipe, dirty: true, lastLabel: label };
    }),
  addLocalStroke: (id, stroke) =>
    set((s) => {
      const local = localOf(s.recipe).map((a) =>
        a.id === id ? { ...a, strokes: [...a.strokes, stroke] } : a,
      );
      return edited(
        s,
        { ...s.recipe, local },
        stroke.erase ? "Bớt khỏi vùng chỉnh" : "Tô vùng chỉnh",
      );
    }),
  removeLocal: (id) =>
    set((s) => {
      const recipe = withLocal(
        s.recipe,
        localOf(s.recipe).filter((a) => a.id !== id),
      );
      return {
        ...edited(s, recipe, "Bỏ vùng chỉnh"),
        // Bỏ vùng khác với vùng đang chọn thì vẫn chỉnh tiếp vùng đó.
        ...(s.localSelected === id ? { localSelected: firstArea(recipe), localBrush: null } : {}),
      };
    }),
  selectLocal: (localSelected) => set({ localSelected, localBrush: null }),
  setLocalBrush: (localBrush) => set({ localBrush }),
  setLocalRadius: (radius) => set({ localRadius: clampBrush(radius) }),
  toggleLocalShown: () => set((s) => ({ localShown: !s.localShown })),
  setPersonStatus: (personStatus) => set({ personStatus }),
  retryPerson: () => set((s) => ({ personRetries: s.personRetries + 1 })),
  enterWhite: () =>
    set((s) => ({
      ...closeCrop(s),
      ...closeTools,
      whiteMode: true,
    })),
  finishWhite: () => set({ whiteMode: false }),
  setReadScene: (readScene) => set({ readScene }),
  setRenderThumb: (renderThumb) => set({ renderThumb }),
  setPreview: (preview) => set({ preview }),
  updateWaist: (id, change, label, commitUndo = false) =>
    set((s) => {
      const ops = retouchOf(s.recipe).map((op) =>
        op.id === id && op.kind === "waist" ? { ...op, ...change } : op,
      );
      const recipe = { ...s.recipe, retouch_ops: ops };
      return commitUndo ? edited(s, recipe, label) : { recipe, dirty: true, lastLabel: label };
    }),
  setBrushRadius: (radius) => set({ brushRadius: clampBrush(radius) }),
  selectRetouch: (retouchSelected) => set({ retouchSelected }),
  addRetouch: (op) =>
    set((s) => ({
      ...edited(
        s,
        { ...s.recipe, retouch_ops: [...retouchOf(s.recipe), op] },
        op.kind === "waist" ? "Bóp eo" : "Xoá vật thể",
      ),
      retouchSelected: op.id,
    })),
  varyRetouch: (id) =>
    set((s) => {
      const ops = retouchOf(s.recipe).map((op) =>
        op.id === id && op.kind === "inpaint" ? { ...op, variant: op.variant + 1 } : op,
      );
      return edited(s, { ...s.recipe, retouch_ops: ops }, "Xoá vật thể theo cách khác");
    }),
  removeRetouch: (id) =>
    set((s) => {
      const all = retouchOf(s.recipe);
      const waist = all.find((op) => op.id === id)?.kind === "waist";
      const ops = all.filter((op) => op.id !== id);
      return {
        ...edited(
          s,
          { ...s.recipe, retouch_ops: ops },
          waist ? "Bỏ bóp eo" : "Khôi phục vật đã xoá",
        ),
        retouchSelected: null,
      };
    }),
  setRetouchStatus: (retouchStatus) => set({ retouchStatus }),
  retryRetouch: () => set((s) => ({ retouchRetries: s.retouchRetries + 1 })),

  setHistogram: (histogram) => set({ histogram }),
  setSkinStatus: (skinStatus) => set({ skinStatus }),
  requestSkin: () => set((s) => ({ skinRequests: s.skinRequests + 1 })),
  setSkinByPerson: (skinByPerson) =>
    set((s) => ({
      skinByPerson,
      skinPointed: null,
      skinRequests: s.skinRequests + (skinByPerson ? 1 : 0),
    })),
  selectSkinFace: (skinFace) => set({ skinFace }),
  pointSkinFace: (skinPointed) => set({ skinPointed }),
}));
