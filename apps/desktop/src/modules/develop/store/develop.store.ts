/**
 * @module modules/develop/store/develop.store
 * State UI cục bộ của màn hình Develop (Zustand): recipe đang kéo trực tiếp ở 60 fps, recipe của các ảnh đi cùng
 * (`lib/live-edit`), chế độ so sánh Trước/Sau, LUT 3D đang nạp trên GPU, ngăn xếp Undo/Redo cục bộ và trạng thái
 * hai công cụ vẽ thẳng lên ảnh: Cắt & Xoay (đang mở, tỉ lệ khoá, lưới hướng dẫn) và Xoá vật thể (đang mở, cỡ cọ,
 * vùng đang chọn); cùng công cụ Bóp eo, Chỉnh từng vùng và ống hút cân bằng trắng. Mỗi lúc chỉ mở một công cụ.
 *
 * `photoId` cho biết `recipe` là của ảnh nào. Lúc vừa chuyển ảnh, recipe của ảnh mới còn đang đọc thì store vẫn
 * giữ ảnh cũ: chỗ nào vẽ hoặc lưu đều theo `photoId` này, không theo đường dẫn đang mở.
 *
 * Mỗi bước Hoàn tác nhớ recipe của mọi ảnh mà bước đó đổi, nên một lần `Ctrl+Z` bỏ được cả một lượt chỉnh nhiều ảnh.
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
  withLocal,
} from "@photo-auto/gl-pipeline";
import { create } from "zustand";
import { deepEqual } from "@/core/lib/deep-equal";
import { type AspectId, normalizeCrop, type Size } from "../lib/crop-geometry";
import {
  ALONE,
  type Change,
  type Companions,
  type FollowMode,
  follow,
  type Recipes,
  settle,
} from "../lib/live-edit";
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
  /** Các ảnh khác chung dòng Hoàn tác với ảnh đang mở, và những ảnh nào đang chỉnh cùng nó. */
  companions: Companions;
  /** Recipe đã lưu của ảnh đang mở và các ảnh đi cùng; bản đang gửi đi cũng tính là đã lưu. */
  saved: Recipes;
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
  /** Ngăn xếp Undo, bước gần nhất ở cuối: recipe trước bước đó của những ảnh nó đổi. */
  past: Recipes[];
  /** Ngăn xếp Redo, bước kế tiếp ở đầu: recipe sau bước đó của những ảnh nó đổi. */
  future: Recipes[];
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

  /**
   * Nạp recipe vừa đọc của một ảnh; xoá ngăn xếp Undo/Redo và đóng công cụ Cắt. Nạp ảnh khác thì các ảnh đi cùng
   * ảnh cũ bị bỏ.
   */
  hydrate: (photoId: number, recipe: EditRecipe) => void;
  /**
   * Mở một ảnh đi cùng bằng recipe đang có. Ảnh vừa rời thành ảnh đi cùng; các bước Hoàn tác gần nhất mà ảnh mới cũng
   * có phần thì giữ lại.
   * @returns `false` khi ảnh này không đi cùng, phải nạp bằng `hydrate`
   */
  openCompanion: (photoId: number) => boolean;
  /** Rời màn Develop: bỏ mọi thứ thuộc về ảnh đang mở. */
  release: () => void;
  /** Báo ảnh vừa lên canvas. */
  setFrame: (frame: ShownFrame) => void;
  /**
   * Cập nhật recipe từ thanh trượt (ghi một mốc Undo nếu `commitUndo = true`).
   * @param mode các ảnh đang chỉnh cùng đổi theo thế nào; mặc định là về cùng một số
   */
  updateRecipe: (updater: Change, label: string, commitUndo?: boolean, mode?: FollowMode) => void;
  /** Bỏ mọi chỉnh sửa của người dùng; kết quả cân theo cảnh (`normalize`) và engine màu giữ nguyên. */
  resetRecipe: () => void;
  /**
   * Hoàn tác (Undo) bước gần nhất ở mọi ảnh mà nó đã đổi.
   * @returns số ảnh vừa đổi, không kể ảnh đang mở
   */
  undo: () => number;
  /**
   * Làm lại (Redo).
   * @returns số ảnh vừa đổi, không kể ảnh đang mở
   */
  redo: () => number;
  /** Chỉnh cùng lúc những ảnh này với ảnh đang mở; rỗng là thôi. Chỉ nhận ảnh đã có trong `companions`. */
  setLive: (photoIds: Iterable<number>) => void;
  /**
   * Nhận recipe vừa đọc của các ảnh đi cùng. Ảnh mới thì thêm vào. Ảnh đã có mà khác nghĩa là nó vừa bị đổi ở nơi
   * khác: theo bản mới và bỏ phần của nó trong các bước Hoàn tác, trừ khi người dùng đã chỉnh tiếp trong lúc đọc.
   * @param seen `companions.recipes` ngay trước khi đọc
   */
  syncCompanions: (fresh: Recipes, seen: Recipes) => void;
  /** Ghi một lượt áp mà Rust vừa làm xong ở các ảnh khác thành một bước Hoàn tác. */
  recordBatch: (before: Recipes, after: Recipes) => void;
  /** Lấy các recipe chưa lưu để gửi đi; từ lúc này chúng được coi là đã lưu. */
  takeUnsaved: () => Recipes;
  /** Gửi đi không được: những ảnh còn đang giữ lại thành chưa lưu. */
  markUnsaved: (photos: Recipes) => void;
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

/** Phần state về cách xem và chỉnh ảnh đang mở, lúc vừa sang ảnh. */
const freshView = () => ({
  lastLabel: "Chỉnh màu",
  beforeMode: false,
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

/** Chưa chỉnh gì. */
const untouched = () => ({ ...freshView(), dirty: false, past: [], future: [] });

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

/** Thêm một bước vào ngăn xếp Undo. */
const pushed = (s: DevelopState, step: Recipes) => ({
  past: [...s.past.slice(-(MAX_UNDO - 1)), step],
  future: [],
});

/**
 * Mở một bước Hoàn tác: chốt thao tác trước của các ảnh đi cùng, rồi nhớ recipe lúc này của những ảnh sắp đổi.
 * @param group các ảnh đang chỉnh cùng cũng sắp đổi
 */
function newStep(s: DevelopState, group: boolean) {
  const companions = settle(s.companions);
  const step = new Map<number, EditRecipe>();
  if (s.photoId !== null) step.set(s.photoId, s.recipe);
  for (const id of group ? companions.live : []) {
    const recipe = companions.recipes.get(id);
    if (recipe) step.set(id, recipe);
  }
  return { companions, ...pushed(s, step) };
}

/** Mốc Undo mới cộng thay đổi chỉ của ảnh đang mở. */
const edited = (s: DevelopState, recipe: EditRecipe, lastLabel: string) => ({
  recipe,
  dirty: true,
  lastLabel,
  ...newStep(s, false),
});

/** Đưa các ảnh của một bước về recipe ghi trong bước đó; `back` là bước đi ngược lại. */
function visit(s: DevelopState, step: Recipes) {
  const companions = settle(s.companions);
  const recipes = new Map(companions.recipes);
  const back = new Map<number, EditRecipe>();
  let recipe = s.recipe;
  let others = 0;
  for (const [id, wanted] of step) {
    if (id === s.photoId) {
      back.set(id, recipe);
      recipe = wanted;
      continue;
    }
    const now = recipes.get(id);
    if (!now) continue;
    back.set(id, now);
    recipes.set(id, wanted);
    if (!deepEqual(now, wanted)) others += 1;
  }
  return { back, others, state: { recipe, companions: { ...companions, recipes }, dirty: true } };
}

/** Những bước liền nhau ở đầu danh sách mà ảnh này có phần. */
function leading(steps: Recipes[], photoId: number): Recipes[] {
  const end = steps.findIndex((step) => !step.has(photoId));
  return end < 0 ? steps : steps.slice(0, end);
}

/** Bỏ vài ảnh khỏi các bước Hoàn tác; bước nào không còn ảnh thì bỏ hẳn. */
const forget = (steps: readonly Recipes[], ids: ReadonlySet<number>): Recipes[] =>
  steps
    .map((step) => new Map([...step].filter(([id]) => !ids.has(id))))
    .filter((step) => step.size > 0);

/** Recipe lúc này của ảnh đang mở và mọi ảnh đi cùng; `companions` phải đã được chốt. */
const everyone = ({ photoId, recipe }: DevelopState, { recipes }: Companions): Recipes =>
  new Map(photoId === null ? recipes : [[photoId, recipe], ...recipes]);

/** Bỏ mọi chỉnh sửa của một ảnh, trừ những gì không phải do người dùng chỉnh. */
const resetAll: Change = ({ engine_version, normalize }) => ({
  ...defaultRecipe(),
  engine_version,
  normalize,
});

/** Store Zustand cho màn hình Develop. */
export const useDevelopStore = create<DevelopState>((set, get) => ({
  photoId: null,
  recipe: defaultRecipe(),
  companions: ALONE,
  saved: new Map(),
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
    set((s) => {
      const same = s.photoId === photoId;
      return {
        photoId,
        recipe,
        companions: same ? settle(s.companions) : ALONE,
        saved: new Map(same ? s.saved : []).set(photoId, recipe),
        ...untouched(),
        localSelected: firstArea(recipe),
      };
    }),
  openCompanion: (photoId) => {
    const s = get();
    const { recipes, live, ...settled } = settle(s.companions);
    const recipe = recipes.get(photoId);
    if (!recipe || s.photoId === null) return false;
    const others = new Map(recipes).set(s.photoId, s.recipe);
    others.delete(photoId);
    const group = new Set(live.has(photoId) ? live : []).add(s.photoId);
    set({
      photoId,
      recipe,
      companions: {
        ...settled,
        recipes: others,
        live: group.delete(photoId) ? group : new Set(),
      },
      ...freshView(),
      // Hoàn tác mà ảnh đang xem không đổi gì thì khó hiểu: chỉ giữ các bước gần nhất mà ảnh này cũng có phần.
      past: leading([...s.past].reverse(), photoId).reverse(),
      future: leading(s.future, photoId),
      localSelected: firstArea(recipe),
    });
    return true;
  },
  release: () =>
    set({
      photoId: null,
      recipe: defaultRecipe(),
      companions: ALONE,
      saved: new Map(),
      frame: null,
      histogram: null,
      retouchMode: false,
      waistMode: false,
      localMode: false,
      ...untouched(),
    }),
  setFrame: (frame) => set({ frame }),

  updateRecipe: (updater, label, commitUndo = false, mode = "same") =>
    set((s) => {
      const before = s.recipe;
      const after = updater(before);
      const step = commitUndo ? newStep(s, mode !== "none") : { companions: s.companions };
      return {
        recipe: after,
        dirty: true,
        lastLabel: label,
        ...step,
        companions: follow(step.companions, { before, after, updater, mode }),
      };
    }),

  resetRecipe: () => {
    get().updateRecipe(resetAll, "Đặt lại mặc định", true);
    set({ creativeLut: null });
  },

  undo: () => {
    const s = get();
    const step = s.past.at(-1);
    if (!step) return 0;
    const { back, others, state } = visit(s, step);
    set({
      ...state,
      lastLabel: "Hoàn tác",
      past: s.past.slice(0, -1),
      future: [back, ...s.future],
    });
    return others;
  },

  redo: () => {
    const s = get();
    const step = s.future[0];
    if (!step) return 0;
    const { back, others, state } = visit(s, step);
    set({
      ...state,
      lastLabel: "Làm lại",
      past: [...s.past, back],
      future: s.future.slice(1),
    });
    return others;
  },

  setLive: (photoIds) =>
    set((s) => {
      const settled = settle(s.companions);
      const live = new Set([...photoIds].filter((id) => settled.recipes.has(id)));
      const same = live.size === settled.live.size && [...live].every((id) => settled.live.has(id));
      return same ? s : { companions: { ...settled, live } };
    }),
  syncCompanions: (fresh, seen) =>
    set((s) => {
      const { companions } = s;
      const editedSince = companions.recipes !== seen || companions.pending !== null;
      const recipes = new Map(companions.recipes);
      const saved = new Map(s.saved);
      const replaced = new Set<number>();
      for (const [id, recipe] of fresh) {
        const own = recipes.get(id);
        if (id === s.photoId || (own && (editedSince || deepEqual(own, recipe)))) continue;
        recipes.set(id, recipe);
        saved.set(id, recipe);
        if (own) replaced.add(id);
      }
      return {
        companions: { ...companions, recipes },
        saved,
        ...(replaced.size > 0
          ? { past: forget(s.past, replaced), future: forget(s.future, replaced) }
          : {}),
      };
    }),
  recordBatch: (before, after) =>
    set((s) => {
      const companions = settle(s.companions);
      const recipes = new Map(companions.recipes);
      const saved = new Map(s.saved);
      const step = new Map<number, EditRecipe>();
      for (const [id, recipe] of after) {
        const own = before.get(id);
        if (id === s.photoId || !own || deepEqual(own, recipe)) continue;
        step.set(id, own);
        recipes.set(id, recipe);
        saved.set(id, recipe);
      }
      if (step.size === 0) return s;
      return { companions: { ...companions, recipes }, saved, ...pushed(s, step) };
    }),

  takeUnsaved: () => {
    const s = get();
    const companions = settle(s.companions);
    const unsaved = [...everyone(s, companions)].filter(
      ([id, recipe]) => !deepEqual(s.saved.get(id), recipe),
    );
    set({ companions, dirty: false, saved: new Map([...s.saved, ...unsaved]) });
    return new Map(unsaved);
  },
  markUnsaved: (photos) =>
    set((s) => {
      const saved = new Map(s.saved);
      for (const id of photos.keys()) saved.delete(id);
      return saved.size < s.saved.size ? { saved, dirty: true } : s;
    }),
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
        ...edited(s, { ...s.recipe, crop: s.cropStart }, "Huỷ cắt"),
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
