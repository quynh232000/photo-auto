/**
 * @module modules/normalize/api/normalize.api
 * Lệnh Rust cho cân theo cảnh: đo ảnh, cân, đọc kết quả, chỉnh / chia lại / khoá cảnh.
 */
import type { Lut3DData, LutRef } from "@photo-auto/gl-pipeline";
import { command } from "@/core/ipc";
import type {
  Ceremony,
  CeremonyOverview,
  MeasureProgress,
  NormalizeOverview,
  NormalizeSettings,
  NormalizeSummary,
  OpenProject,
  ReferenceSummary,
  ScenePatch,
  ScenePhotos,
} from "../types";

/** Dự án đang mở (`null` nếu chưa mở). */
export const getOpenProject = () => command<OpenProject | null>("project_current");

/**
 * Xếp hàng đo mọi ảnh chưa đo (gọi lại an toàn, không chạy trùng).
 * @returns `queued` = số ảnh còn phải đo; 0 thì cân được ngay
 */
export const startMeasure = () => command<{ queued: number }>("normalize_measure_start");

/** Dừng đo: huỷ ảnh đang chờ, giữ số đo đã có. */
export const cancelMeasure = () => command<void>("normalize_measure_cancel");

/** Tiến độ đo ảnh của dự án. */
export const getMeasureProgress = () => command<MeasureProgress>("normalize_measure_progress");

/** Danh sách cảnh, thiết lập và số ảnh chưa vào cảnh nào. */
export const getOverview = () => command<NormalizeOverview>("normalize_overview");

/**
 * Ảnh của một cảnh.
 * @param sceneId id cảnh
 * @throws khi cảnh không còn (vừa cân lại hoặc vừa chia lại)
 */
export const getScenePhotos = (sceneId: number) =>
  command<ScenePhotos>("normalize_scene", { sceneId });

/** Cân cả dự án từ số đo đã có; cảnh đã khoá giữ nguyên. */
export const runNormalize = () => command<NormalizeSummary>("normalize_run");

/** Đổi mục tiêu và độ mạnh của dự án, áp ngay lên các cảnh chưa khoá. */
export const setSettings = (settings: NormalizeSettings) =>
  command<void>("normalize_settings_set", { settings });

/**
 * Lấy da của một ảnh, đúng như đang hiện ra, làm màu da chuẩn và cân mọi cảnh chưa khoá theo.
 * @throws khi ảnh không có khuôn mặt đủ rõ, hoặc không còn cảnh nào khác để cân
 */
export const setReference = (photoId: number) =>
  command<ReferenceSummary>("normalize_reference_set", { photoId });

/** Bỏ ảnh màu da chuẩn, trả mục tiêu về như trước khi chọn. */
export const clearReference = () => command<void>("normalize_reference_clear");

/** Chỉnh, khoá hoặc mở khoá một cảnh. */
export const updateScene = (sceneId: number, patch: ScenePatch) =>
  command<void>("normalize_scene_update", { sceneId, patch });

/**
 * Gom các ảnh thành một cảnh riêng đã khoá; các cảnh mà chúng rời đi được tính lại.
 * @returns id cảnh mới
 */
export const regroupPhotos = (photoIds: number[]) =>
  command<number>("normalize_regroup", { photoIds });

/** Bỏ mọi cảnh, đưa mọi ảnh về chưa cân. Chỉnh tay của từng ảnh giữ nguyên. */
export const clearNormalize = () => command<void>("normalize_clear");

/** LUT sáng tạo trong kho của dự án mà recipe tham chiếu, để vẽ ảnh đúng màu. */
export async function loadCreativeLut({ hash, name }: LutRef): Promise<Lut3DData> {
  const lut = await command<{ size: number; data: number[] }>("develop_load_lut", { hash, name });
  return { size: lut.size, data: new Float32Array(lut.data) };
}

/** Các phần lễ, số ảnh từng phần, và phần của từng cảnh. */
export const getCeremonies = () => command<CeremonyOverview>("ceremony_overview");

/**
 * Đặt phần lễ cho mọi ảnh của một cảnh.
 * @param ceremonyId id phần; `null` là bỏ
 * @throws khi cảnh hoặc phần không còn
 */
export const assignCeremony = (sceneId: number, ceremonyId: string | null) =>
  command<void>("ceremony_assign", { sceneId, ceremonyId });

/** Thay danh sách phần lễ của dự án; phần có `id` rỗng là phần mới. */
export const saveCeremonies = (items: Ceremony[]) => command<void>("ceremony_save_list", { items });
