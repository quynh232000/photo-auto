/**
 * @module modules/library/api/library.api
 * Lớp gọi lệnh Rust IPC cho dự án, nhập thư mục, truy vấn lưới ảnh và gắn cờ/sao/nhãn.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { command } from "@/core/ipc";
import type {
  ColorLabel,
  Flag,
  ImportQueued,
  JobCounts,
  OpenProjectInfo,
  PhotoFilter,
  PhotoPage,
  SidecarCandidate,
  SidecarRestoreReport,
  Source,
} from "../types";

/**
 * Mở hộp thoại chọn thư mục hệ điều hành.
 * @param title tiêu đề hộp thoại
 * @returns đường dẫn thư mục đã chọn, hoặc `null` nếu huỷ
 */
export const pickFolder = (title?: string) => command<string | null>("pick_folder", { title });

/** Lấy thông tin dự án đang mở (`null` nếu chưa mở). */
export const getCurrentProject = () => command<OpenProjectInfo | null>("project_current");

/**
 * Tạo dự án mới tại thư mục `root` với tên `name`.
 * @param root đường dẫn thư mục chứa dự án
 * @param name tên dự án
 */
export const createProject = (root: string, name: string) =>
  command<OpenProjectInfo>("project_create", { root, name });

/**
 * Mở dự án đã có `catalog.db` tại `root`.
 * @param root đường dẫn thư mục dự án
 */
export const openProject = (root: string) => command<OpenProjectInfo>("project_open", { root });

/** Đóng dự án hiện tại. */
export const closeProject = () => command<void>("project_close");

/** Danh sách thư mục nguồn đã nhập của dự án hiện tại. */
export const listSources = () => command<Source[]>("project_sources");

/**
 * Đăng ký thư mục nguồn và xếp job nhập ảnh nền.
 * @param path đường dẫn thư mục chứa ảnh RAW/JPEG
 */
export const importSource = (path: string) =>
  command<ImportQueued>("library_import_source", { path });

/**
 * Lấy một trang ảnh và tổng số ảnh khớp bộ lọc.
 * @param filter bộ lọc ảnh
 * @param offset vị trí bắt đầu
 * @param limit số ảnh tối đa (tối đa 5000)
 */
export const listPhotos = (filter: PhotoFilter, offset = 0, limit = 5000) =>
  command<PhotoPage>("library_list_photos", { filter, page: { offset, limit } });

/**
 * Đặt cờ Pick/Reject/None cho nhiều ảnh.
 * @param ids danh sách id ảnh
 * @param flag cờ mới
 */
export const setFlag = (ids: number[], flag: Flag) =>
  command<number>("library_set_flag", { ids, flag });

/**
 * Đặt số sao (0–5) cho nhiều ảnh.
 * @param ids danh sách id ảnh
 * @param rating số sao mới (0–5)
 */
export const setRating = (ids: number[], rating: number) =>
  command<number>("library_set_rating", { ids, rating });

/**
 * Đặt nhãn màu cho nhiều ảnh.
 * @param ids danh sách id ảnh
 * @param label nhãn màu mới
 */
export const setColorLabel = (ids: number[], label: ColorLabel) =>
  command<number>("library_set_color_label", { ids, label });

/** Ảnh chưa có recipe mà có sidecar `.pa.json` đọc được cạnh file gốc (ADR-04). */
export const getSidecarCandidates = () => command<SidecarCandidate[]>("library_sidecar_candidates");

/**
 * Khôi phục recipe từ sidecar vào catalog; ảnh đã có recipe được bỏ qua (catalog thắng).
 * @param photoIds danh sách id ảnh cần khôi phục
 */
export const restoreSidecars = (photoIds: number[]) =>
  command<SidecarRestoreReport>("library_restore_sidecars", { photoIds });

/** Thống kê số job theo trạng thái trong dự án đang mở. */
export const getJobCounts = () => command<JobCounts>("jobs_counts");

/** Thông tin preset gọn dùng cho menu áp hàng loạt ở Thư viện. */
export interface LibraryPresetSummary {
  /** Định danh preset. */
  id: string;
  /** Tên hiển thị. */
  name: string;
  /** Có ghi đè WB/Exposure hay không. */
  includeWbExposure: boolean;
  /** Nội dung công thức chỉnh màu. */
  recipe: EditRecipe;
}

/** Danh sách preset của dự án hiện tại. */
export const listLibraryPresets = () => command<LibraryPresetSummary[]>("presets_list");

/**
 * Áp một preset/recipe hàng loạt lên danh sách ảnh đã chọn (tuân theo quy tắc 05 §3).
 * @param photoIds danh sách id ảnh
 * @param recipe công thức chỉnh màu
 * @param includeWbExposure có ghi đè WB/Exposure của ảnh đích không
 * @param label nhãn lịch sử
 */
export const applyRecipeBatch = (
  photoIds: number[],
  recipe: EditRecipe,
  includeWbExposure: boolean,
  label: string,
) =>
  command<number>("presets_apply_batch", {
    photoIds,
    recipe,
    includeWbExposure,
    label,
  });
