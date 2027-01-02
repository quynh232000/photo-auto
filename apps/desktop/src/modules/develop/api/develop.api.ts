/**
 * @module modules/develop/api/develop.api
 * Lệnh IPC cho màn hình Develop: chuẩn bị khung ảnh `RGBA16F`, đọc/lưu recipe, lịch sử và `.cube` LUT.
 */
import type { EditRecipe, RetouchOp } from "@photo-auto/gl-pipeline";
import { command, subscribe } from "@/core/ipc";
import type {
  DevelopPhoto,
  FrameDescriptor,
  HistoryEntry,
  LoadedCubeLut,
  PersonMaskReply,
  PresetItem,
  PresetUploadReport,
  RetouchReply,
  SkinMapReply,
  StoredRecipe,
  XmpImport,
} from "../types";

/**
 * Chuẩn bị ảnh làm việc `RGBA16F` (giải mã RAW nếu chưa có trong cache) và trả URL tải từ `FrameServer`, kèm
 * nền phơi sáng của ảnh.
 * @param photoId định danh ảnh trong catalog
 * @param engineVersion `engine_version` của recipe sắp vẽ: ảnh nguồn JPEG được đọc khác nhau theo engine
 */
export const prepareFrame = (photoId: number, engineVersion: string) =>
  command<FrameDescriptor>("develop_prepare_frame", { photoId, engineVersion });

/**
 * Chuẩn bị bản đồ làm mịn da của ảnh (AI tìm vùng da nếu chưa có trong cache) và trả nơi tải, dạng `RGBA8`.
 * @param photoId định danh ảnh trong catalog
 * @param engineVersion `engine_version` của recipe sắp vẽ
 * @param ops các vật đã xoá khỏi ảnh: da được làm mịn trên ảnh đã xoá. Phải dựng xong bằng `retouch` trước
 * @returns `null` khi ảnh không có khuôn mặt nào
 * @throws khi thiếu model hoặc AI không chạy được; thông điệp hiện được cho người dùng
 */
export const prepareSkinMap = (photoId: number, engineVersion: string, ops: readonly RetouchOp[]) =>
  command<SkinMapReply | null>("develop_skin_map", { photoId, engineVersion, ops });

/**
 * Chuẩn bị mask người của ảnh (AI tìm người nếu chưa có trong cache) và trả nơi tải, dạng `R8`.
 * @param photoId định danh ảnh trong catalog
 * @param engineVersion `engine_version` của recipe sắp vẽ
 * @param ops các phép sửa điểm ảnh đang có trên ảnh. Phải dựng xong bằng `retouch` trước
 * @throws khi thiếu model hoặc AI không chạy được; thông điệp hiện được cho người dùng
 */
export const preparePersonMask = (
  photoId: number,
  engineVersion: string,
  ops: readonly RetouchOp[],
) => command<PersonMaskReply>("develop_person_mask", { photoId, engineVersion, ops });

/**
 * Xoá các vật thể khỏi ảnh và trả những vùng phải vẽ lại. Mỗi vùng mới mất khoảng một tới vài giây; vùng đã xoá
 * trước đó đọc từ cache.
 * @param photoId định danh ảnh trong catalog
 * @param engineVersion `engine_version` của recipe sắp vẽ
 * @param ops các lần xoá, theo thứ tự trong recipe
 * @param cachedOnly chỉ lấy những gì có sẵn, không chờ AI
 * @throws khi không đọc được file gốc; lỗi của AI nằm ở `failed`
 */
export const retouch = (
  photoId: number,
  engineVersion: string,
  ops: readonly RetouchOp[],
  cachedOnly: boolean,
) => command<RetouchReply>("develop_retouch", { photoId, engineVersion, ops, cachedOnly });

/**
 * Nạp sẵn ảnh cỡ gốc và model, để lần xoá vật thể đầu tiên không phải chờ.
 * @param photoId định danh ảnh trong catalog
 * @param engineVersion `engine_version` của recipe sắp vẽ
 */
export const prepareRetouch = (photoId: number, engineVersion: string) =>
  command<null>("develop_retouch_prepare", { photoId, engineVersion });

/**
 * Lấy recipe hiện tại của nhiều ảnh, cùng thứ tự với `photoIds` (`null` nếu ảnh chưa chỉnh).
 * @param photoIds định danh các ảnh
 */
export const getRecipes = (photoIds: readonly number[]) =>
  command<Array<StoredRecipe | null>>("develop_get_recipes", { photoIds });

/** Lượt đọc sắp gửi; `null` khi chưa ai hỏi. */
let nextRead: { ids: number[]; reply: Promise<Array<StoredRecipe | null>> } | null = null;

/** Mở một lượt đọc mới, gửi đi ngay khi mọi chỗ hỏi trong cùng nhịp đã ghi tên. */
function openRead() {
  const ids: number[] = [];
  const send = () => {
    nextRead = null;
    return getRecipes(ids);
  };
  return { ids, reply: Promise.resolve().then(send) };
}

/**
 * Lấy recipe hiện tại của ảnh (`null` nếu chưa chỉnh). Nhiều chỗ hỏi cùng lúc, như các ô của dải ảnh, thì gộp thành một
 * lệnh.
 * @param photoId định danh ảnh
 */
export async function getRecipe(photoId: number): Promise<StoredRecipe | null> {
  nextRead ??= openRead();
  const { ids, reply } = nextRead;
  const index = ids.push(photoId) - 1;
  return (await reply)[index] ?? null;
}

/**
 * Lưu recipe và ghi một mục lịch sử mới vào `pa-catalog`.
 * @param photoId định danh ảnh
 * @param recipe nội dung `EditRecipe`
 * @param label nhãn thao tác hiển thị trong lịch sử
 */
export const saveRecipe = (photoId: number, recipe: EditRecipe, label: string) =>
  command<number>("develop_save_recipe", { photoId, recipe, label });

/**
 * Lưu recipe của các ảnh vừa đổi theo ảnh đang mở, trong một giao dịch. Các lần lưu gần nhau gộp thành một mục lịch sử.
 * @param recipes recipe mới của từng ảnh
 */
export const saveFollowers = (recipes: ReadonlyMap<number, EditRecipe>) =>
  command<null>("develop_save_followers", {
    photos: [...recipes].map(([photoId, recipe]) => ({ photoId, recipe })),
  });

/**
 * Các ảnh cùng cảnh với một ảnh, trừ ảnh đã loại, không theo thứ tự nào; rỗng khi ảnh chưa thuộc cảnh nào.
 * @param photoId định danh ảnh
 */
export const listScenePhotos = (photoId: number) =>
  command<number[]>("develop_scene_photos", { photoId });

/**
 * Lấy danh sách lịch sử chỉnh của ảnh.
 * @param photoId định danh ảnh
 */
export const listHistory = (photoId: number) =>
  command<HistoryEntry[]>("develop_history", { photoId });

/**
 * Lấy nội dung recipe tại một mốc lịch sử `seq`.
 * @param photoId định danh ảnh
 * @param seq số thứ tự lịch sử
 */
export const loadHistoryRecipe = (photoId: number, seq: number) =>
  command<EditRecipe>("develop_load_history", { photoId, seq });

/**
 * Mở hộp thoại chọn file `.cube`, nhập vào kho LUT của dự án và trả dữ liệu LUT 3D kèm hash.
 * @returns `null` khi người dùng huỷ hộp thoại
 */
export const pickCubeLut = () => command<LoadedCubeLut | null>("develop_pick_cube_lut");

/**
 * Đọc LUT trong kho của dự án theo `lut_ref.hash` (mở ảnh, áp preset, hoàn tác…).
 * @param hash hash nội dung dạng `sha256:<hex>`
 * @param name tên hiển thị (`lut_ref.name`), trả lại nguyên vẹn
 * @throws khi hash sai định dạng (recipe cũ `local:<tên>`) hoặc LUT không có trong dự án
 */
export const loadLut = (hash: string, name: string) =>
  command<LoadedCubeLut>("develop_load_lut", { hash, name });

/** Xuất file sidecar `<ảnh>.pa.json` bên cạnh ảnh gốc; trả đường dẫn file đã ghi. */
export const writeSidecar = (photoId: number) =>
  command<string>("develop_write_sidecar", { photoId });

/**
 * Chuyển phơi sáng, nhiệt độ màu và tint chỉnh tay của ảnh thành phần chỉnh chung cho cả cảnh của
 * nó (Smart Normalize). Đọc recipe **đã lưu**, nên phải lưu chỉnh sửa đang chờ trước khi gọi.
 * @param photoId định danh ảnh
 * @returns recipe mới của ảnh: trông như cũ, nhưng ba thanh trượt trên về 0
 * @throws khi ảnh chưa thuộc cảnh nào hoặc đang tắt cân
 */
export const applyToScene = (photoId: number) =>
  command<EditRecipe>("normalize_apply_from_photo", { photoId });

/** Preset đã lưu của dự án (mới nhất trước), rồi preset có sẵn trong app. */
export const listPresets = () => command<PresetItem[]>("presets_list");

/** Lưu một preset mới vào dự án. */
export const savePreset = (name: string, includeWbExposure: boolean, recipe: EditRecipe) =>
  command<PresetItem>("presets_save", { name, includeWbExposure, recipe });

/** Xoá một preset theo `id`. */
export const deletePreset = (id: string) => command<void>("presets_delete", { id });

/**
 * Mở hộp thoại nhập file hoặc cả thư mục preset Lightroom (`.xmp`) vào dự án hiện tại.
 * @param folderMode `true` để chọn cả thư mục `.xmp`, `false` để chọn từng file `.xmp`
 * @returns kết quả nhập; `null` khi đóng hộp thoại mà không chọn gì
 */
export const importXmpPresets = (folderMode: boolean) =>
  command<XmpImport | null>("presets_import_xmp", { folderMode });

/**
 * Nhận kết quả gửi file preset lên server (không có khi tắt bằng `PA_PRESET_UPLOAD=0`).
 * @param handler gọi một lần cho mỗi lượt nhập preset, sau khi gửi xong hoặc lỗi
 * @returns hàm huỷ đăng ký
 */
export const onPresetUploaded = (handler: (report: PresetUploadReport) => void) =>
  subscribe<PresetUploadReport>("preset-upload:done", handler);

/** Số ảnh tối đa mỗi trang mà catalog trả về. */
const PAGE_LIMIT = 5000;

/** Mọi ảnh của dự án theo thứ tự chụp. */
export async function listProjectPhotos(): Promise<DevelopPhoto[]> {
  const photos: DevelopPhoto[] = [];
  for (;;) {
    const { items, total } = await command<{ items: DevelopPhoto[]; total: number }>(
      "library_list_photos",
      { filter: {}, page: { offset: photos.length, limit: PAGE_LIMIT } },
    );
    photos.push(...items);
    if (items.length === 0 || photos.length >= total) return photos;
  }
}
