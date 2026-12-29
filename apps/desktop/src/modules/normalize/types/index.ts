/**
 * @module modules/normalize/types
 * Kiểu dữ liệu của module Cân theo cảnh, khớp JSON camelCase từ `pa-desktop` (`normalize.rs`,
 * `measure.rs`) và `pa-normalize`.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";

/** Dự án đang mở. */
export interface OpenProject {
  /** Thư mục dự án. */
  root: string;
  /** Tên dự án. */
  name: string;
}

/** Mục tiêu và độ mạnh cân của cả dự án (khớp `NormalizeSettings`). */
export interface NormalizeSettings {
  /** Độ sáng da mong muốn trên ảnh xuất, theo L* (0..100). */
  skinLightness: number;
  /** Ấm hơn (dương) hoặc lạnh hơn (âm) so với trung tính, đơn vị mired. */
  warmth: number;
  /** Hồng hơn (dương) hoặc lục hơn (âm) so với trung tính. */
  tint: number;
  /** Độ mạnh 0..1: 0 = không chỉnh, 1 = theo đúng kết quả cân. */
  strength: number;
  /** Ảnh màu da chuẩn đang dùng; Rust bỏ qua trường này khi lưu thiết lập. */
  reference: SkinReference | null;
}

/** Mục tiêu màu da của cả dự án (khớp `NormalizeTarget`). */
export type SkinTarget = Pick<NormalizeSettings, "skinLightness" | "warmth" | "tint">;

/** Ảnh được chọn làm màu da chuẩn (khớp `SkinReference`). */
export interface SkinReference {
  /** Id ảnh. */
  photoId: number;
  /** Mục tiêu suy ra lúc chọn. */
  target: SkinTarget;
  /** Mục tiêu trước khi chọn, được trả lại khi bỏ ảnh chuẩn. */
  previous: SkinTarget;
  /** Da của ảnh nằm ngoài dải cho phép, các cảnh khác chỉ tới gần. */
  clamped: boolean;
}

/** Kết quả chọn ảnh màu da chuẩn (khớp `ReferenceSummary`). */
export interface ReferenceSummary {
  /** Số cảnh vừa được cân theo ảnh chuẩn. */
  scenes: number;
  /** Số cảnh đã khoá từ trước nên đứng yên. */
  locked: number;
}

/** Thiết lập mặc định (khớp `NormalizeSettings::default` ở Rust), để đặt lại từng thanh trượt. */
export const DEFAULT_SETTINGS: NormalizeSettings = {
  skinLightness: 67,
  warmth: 0,
  tint: 0,
  strength: 1,
  reference: null,
};

/** Tiến độ đo ảnh (khớp `MeasureProgress`), chỉ tính ảnh không bị loại. */
export interface MeasureProgress {
  /** Số ảnh đã đo. */
  measured: number;
  /** Số ảnh đã nhận diện khuôn mặt (bước Phân tích AI ở Thư viện). */
  faces: number;
  /** Tổng số ảnh. */
  total: number;
  /** Số ảnh đang chờ hoặc đang đo. */
  pending: number;
  /** Số ảnh đo lỗi. */
  failed: number;
  /** Một lỗi gần nhất (khi `failed > 0`). */
  error: string | null;
}

/** Kết quả một lần cân (khớp `NormalizeSummary`). */
export interface NormalizeSummary {
  /** Số cảnh vừa tính. */
  scenes: number;
  /** Số ảnh trong các cảnh đó. */
  photos: number;
  /** Số ảnh bỏ qua vì chưa đo được. */
  skipped: number;
}

/** Lý do một cảnh cần duyệt (khớp `Issue` ở `pa-normalize`). */
export type SceneIssue =
  | "no_faces"
  | "few_faces"
  | "no_neutral"
  | "light_conflict"
  | "uneven_exposure"
  | "mixed_light"
  | "out_of_range";

/** Phần người dùng chỉnh cho cả cảnh, cộng lên giá trị máy tính. */
export interface SceneOffsets {
  /** Phơi sáng thêm (EV). */
  userEv: number;
  /** Ấm thêm (dương) hoặc lạnh đi (mired). */
  userWarmth: number;
  /** Tint thêm: dương ngả hồng, âm ngả lục. */
  userTint: number;
}

/** Thay đổi gửi lên cho một cảnh; trường thiếu giữ nguyên. Chỉnh giá trị thì cảnh tự khoá. */
export interface ScenePatch extends Partial<SceneOffsets> {
  /** Khoá hoặc mở khoá. */
  locked?: boolean;
}

/** Phần thông tin ảnh mà màn này cần (tập con của `Photo`). */
export interface ScenePhoto {
  /** Id ảnh. */
  id: number;
  /** Đường dẫn file gốc. */
  sourcePath: string;
  /** Cờ giữ/loại. */
  flag: "none" | "pick" | "reject";
}

/** Một ảnh để vẽ trong lưới (khớp `ScenePhotoView`). */
export interface ScenePhotoView {
  /** Thông tin ảnh. */
  photo: ScenePhoto;
  /** Recipe hiện tại, đã gồm kết quả cân và phần chỉnh của cảnh. */
  recipe: EditRecipe;
  /** Nền phơi sáng của ảnh (EV). */
  baselineEv: number;
  /** URL ảnh đo 512 px (RGB9E5). */
  proxyUrl: string;
  /** URL mask Highlights / Shadows của ảnh đo (RG32F). */
  proxyMaskUrl: string;
}

/** Ảnh của một cảnh theo thứ tự chụp, và phần chỉnh **đã nằm trong** recipe của chúng. */
export interface ScenePhotos extends SceneOffsets {
  /** Các ảnh. */
  photos: ScenePhotoView[];
}

/** Một cảnh trong danh sách (khớp `SceneView`). */
export interface SceneView extends SceneOffsets {
  /** Định danh. */
  id: number;
  /** Nhiệt độ màu của ánh sáng (Kelvin). */
  kelvin: number;
  /** Tint của ánh sáng: dương ngả lục, âm ngả hồng. */
  lightTint: number;
  /** Bù sáng trung vị (EV), chưa cộng `userEv`. */
  ev: number;
  /** Độ tin 0..1. */
  confidence: number;
  /** Lý do độ tin bị hạ. */
  issues: SceneIssue[];
  /** Đã khoá: cân lại và đổi mục tiêu không đụng tới. */
  locked: boolean;
  /** Số ảnh. */
  count: number;
  /** Dòng máy ảnh. */
  camera: string;
  /** Giờ chụp ảnh đầu (Unix giây). */
  start: number | null;
  /** Giờ chụp ảnh cuối (Unix giây). */
  end: number | null;
  /** Ảnh đại diện. */
  cover: ScenePhotoView;
}

/** Kết quả cân hiện có (khớp `NormalizeOverview`). */
export interface NormalizeOverview {
  /** Mục tiêu và độ mạnh đang dùng. */
  settings: NormalizeSettings;
  /** Các cảnh theo thứ tự chụp; rỗng khi chưa cân. */
  scenes: SceneView[];
  /** Số ảnh không bị loại mà chưa thuộc cảnh nào. */
  unassigned: number;
  /** Ảnh màu da chuẩn để vẽ; `null` khi chưa chọn hoặc ảnh không còn trong dự án. */
  reference: ReferenceView | null;
}

/** Ảnh màu da chuẩn (khớp `ReferenceView`). */
export interface ReferenceView extends ScenePhotoView {
  /** Cảnh đang chứa ảnh. */
  sceneId: number | null;
}

/** Một phần của đám cưới, vd. Vu quy (khớp `Ceremony` ở `ceremony.rs`). */
export interface Ceremony {
  /** Định danh ổn định; rỗng với phần mới, Rust tự đặt. */
  id: string;
  /** Nhóm, vd. "Nhà gái"; có thể rỗng. */
  group: string;
  /** Tên phần. */
  name: string;
  /** Ít hơn chừng này ảnh thì báo; 0 = không báo. */
  min: number;
}

/** Phần lễ kèm số ảnh (khớp `CeremonyCount`). */
export interface CeremonyCount extends Ceremony {
  /** Số ảnh không bị loại. */
  photos: number;
  /** Số ảnh Giữ trong đó. */
  picks: number;
  /** Có ảnh nhưng ít hơn mức tối thiểu. */
  low: boolean;
}

/** Phần lễ của các cảnh và số ảnh từng phần (khớp `CeremonyOverview`). */
export interface CeremonyOverview {
  /** Các phần theo thứ tự hiển thị. */
  items: CeremonyCount[];
  /** Phần của từng cảnh; `others` là số ảnh trong cảnh không mang nhãn đó. */
  scenes: { sceneId: number; ceremonyId: string | null; others: number }[];
  /** `true` khi "còn ít" tính trên ảnh Giữ. */
  byPicks: boolean;
}
