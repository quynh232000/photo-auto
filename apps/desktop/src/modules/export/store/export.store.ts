/**
 * @module modules/export/store/export.store
 * State UI của module Xuất (Zustand):
 * - hộp thoại Xuất đang mở hay đóng, và ngữ cảnh mở (ảnh đang chỉnh nếu mở từ Develop);
 * - cấu hình xuất đang soạn ({@link ExportSettings}), nhớ giữa các lần mở qua `localStorage`;
 * - preset xuất do người dùng lưu (cũng trong `localStorage`).
 * Preset dựng sẵn nằm ở {@link BUILTIN_EXPORT_PRESETS}.
 */
import { create } from "zustand";
import type {
  ConflictPolicy,
  ExportFormat,
  ExportProfile,
  SharpenAmount,
  SharpenMedium,
} from "../types";

/** Nhóm ảnh cần xuất. */
export type ExportScope = "current" | "pick" | "rated" | "collection" | "all";

/** Cấu hình xuất đầy đủ phía UI (dựng thành {@link ExportProfile} khi gửi xuống Rust). */
export interface ExportSettings {
  /** Thư mục gốc lưu ảnh. */
  destDir: string;
  /** Thư mục con bên trong `destDir` (rỗng = lưu thẳng vào `destDir`). */
  subfolder: string;
  /** Chia ảnh vào các thư mục con theo phần lễ. */
  byCeremony: boolean;
  /** Định dạng file; `"original"` chép nguyên file RAW nên bỏ qua kích thước, làm nét, metadata. */
  format: ExportFormat["kind"];
  /** Chất lượng JPEG (1–100). */
  quality: number;
  /** Có giới hạn cạnh dài không. */
  resize: boolean;
  /** Cạnh dài tối đa (px) khi `resize = true`. */
  longEdge: number;
  /** Làm nét đầu ra: tắt, hoặc theo nơi xem ảnh. */
  sharpen: "off" | SharpenMedium;
  /** Mức làm nét khi `sharpen` khác `"off"`. */
  sharpenAmount: SharpenAmount;
  /** Mẫu tên file (`{name}`, `{seq}`). */
  nameTemplate: string;
  /** Xử lý trùng tên. */
  conflict: ConflictPolicy;
  /** Ghi máy ảnh, ống kính, thông số và giờ chụp vào EXIF. */
  writeCameraInfo: boolean;
  /** Tác giả ghi vào file (rỗng = không ghi). */
  artist: string;
  /** Bản quyền ghi vào file (rỗng = không ghi). */
  copyright: string;
}

/**
 * Trường thiết lập chung của người dùng, không thuộc preset xuất: thư mục đích, chia
 * thư mục theo phần lễ và metadata (tác giả, bản quyền giữ nguyên khi đổi preset).
 */
const NON_PRESET_KEYS = [
  "destDir",
  "subfolder",
  "byCeremony",
  "writeCameraInfo",
  "artist",
  "copyright",
] as const satisfies readonly (keyof ExportSettings)[];

/** Phần cấu hình do preset quyết định. */
export type ExportPresetSettings = Omit<ExportSettings, (typeof NON_PRESET_KEYS)[number]>;

/** Một preset xuất (dựng sẵn hoặc của người dùng). */
export interface ExportPreset {
  /** Định danh. */
  id: string;
  /** Tên hiển thị. */
  name: string;
  /** Mô tả ngắn. */
  hint: string;
  /** Các trường cấu hình preset ghi đè (không gồm thư mục đích và metadata). */
  settings: ExportPresetSettings;
  /** `true` với preset người dùng tự lưu (xoá được). */
  custom?: boolean;
}

/** Ngữ cảnh mở hộp thoại Xuất. */
export interface ExportDialogContext {
  /** Ảnh đang chỉnh (khi mở từ Develop) để có lựa chọn "Ảnh đang chỉnh". */
  currentPhotoId?: number;
  /** Tên file ảnh đang chỉnh (để hiện tên file ví dụ). */
  currentFileName?: string;
  /** Nhóm ảnh chọn sẵn khi mở. */
  scope?: ExportScope;
  /** Bộ sưu tập chọn sẵn khi `scope` là `"collection"`. */
  collectionId?: number;
}

/** Preset xuất dựng sẵn cho các tình huống giao ảnh hay gặp. */
export const BUILTIN_EXPORT_PRESETS: readonly ExportPreset[] = [
  {
    id: "client-full",
    name: "Giao khách: full-size",
    hint: "JPEG 95%, giữ nguyên kích thước",
    settings: {
      format: "jpeg",
      quality: 95,
      resize: false,
      longEdge: 4096,
      sharpen: "off",
      sharpenAmount: "standard",
      nameTemplate: "{name}",
      conflict: "rename",
    },
  },
  {
    id: "web-3000",
    name: "Giao khách: xem online",
    hint: "JPEG 90%, cạnh dài 3000 px, làm nét màn hình",
    settings: {
      format: "jpeg",
      quality: 90,
      resize: true,
      longEdge: 3000,
      sharpen: "screen",
      sharpenAmount: "standard",
      nameTemplate: "{name}",
      conflict: "rename",
    },
  },
  {
    id: "social-2048",
    name: "Mạng xã hội",
    hint: "JPEG 85%, cạnh dài 2048 px, làm nét màn hình",
    settings: {
      format: "jpeg",
      quality: 85,
      resize: true,
      longEdge: 2048,
      sharpen: "screen",
      sharpenAmount: "standard",
      nameTemplate: "{name}",
      conflict: "rename",
    },
  },
  {
    id: "print-tiff",
    name: "In ấn / hậu kỳ",
    hint: "TIFF 16-bit, giữ nguyên kích thước",
    settings: {
      format: "tiff16",
      quality: 100,
      resize: false,
      longEdge: 4096,
      sharpen: "off",
      sharpenAmount: "standard",
      nameTemplate: "{name}",
      conflict: "rename",
    },
  },
  {
    id: "originals",
    name: "File RAW gốc",
    hint: "Chép nguyên file, không áp chỉnh sửa",
    settings: {
      format: "original",
      quality: 95,
      resize: false,
      longEdge: 4096,
      sharpen: "off",
      sharpenAmount: "standard",
      nameTemplate: "{name}",
      conflict: "rename",
    },
  },
];

/** Tên hiển thị của nơi xem ảnh khi làm nét đầu ra. */
export const SHARPEN_MEDIUM_LABELS: Readonly<Record<SharpenMedium, string>> = {
  screen: "màn hình",
  glossy: "giấy bóng",
  matte: "giấy mờ",
};

const SETTINGS_KEY = "pa.export.settings.v1";
const PRESETS_KEY = "pa.export.presets.v1";

const DEFAULT_SETTINGS: ExportSettings = {
  destDir: "",
  subfolder: "",
  byCeremony: false,
  writeCameraInfo: true,
  artist: "",
  copyright: "",
  ...(BUILTIN_EXPORT_PRESETS[0]?.settings ?? {
    format: "jpeg",
    quality: 95,
    resize: false,
    longEdge: 4096,
    sharpen: "off",
    sharpenAmount: "standard",
    nameTemplate: "{name}",
    conflict: "rename",
  }),
};

/** Đọc JSON từ `localStorage`, trả `fallback` nếu không có hoặc hỏng. */
function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? { ...fallback, ...JSON.parse(raw) } : fallback;
  } catch {
    return fallback;
  }
}

/** Đọc danh sách preset người dùng từ `localStorage`. */
function loadPresets(): ExportPreset[] {
  try {
    const raw = localStorage.getItem(PRESETS_KEY);
    const parsed = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

/** Ghi JSON vào `localStorage` (bỏ qua lỗi quota). */
function save(key: string, value: unknown): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Không lưu được thì chỉ mất phần ghi nhớ, không ảnh hưởng lượt xuất.
  }
}

/** Dựng `ExportFormat` gửi xuống Rust từ cấu hình UI. */
function toExportFormat(s: ExportPresetSettings): ExportFormat {
  return s.format === "jpeg" ? { kind: "jpeg", quality: s.quality } : { kind: s.format };
}

/** Mô tả ngắn định dạng, kích thước và làm nét, dùng cho gợi ý preset và dòng tóm tắt. */
export function describeOutput(s: ExportPresetSettings): string {
  if (s.format === "original") return "File gốc, không áp chỉnh sửa";
  const format = s.format === "jpeg" ? `JPEG ${s.quality}%` : "TIFF 16-bit";
  const size = s.resize ? `cạnh dài ${s.longEdge} px` : "giữ nguyên kích thước";
  const sharpen = s.sharpen === "off" ? "" : `, làm nét ${SHARPEN_MEDIUM_LABELS[s.sharpen]}`;
  return `${format}, ${size}${sharpen}`;
}

/** Dựng `ExportProfile` gửi xuống Rust từ cấu hình UI. */
export function toExportProfile(s: ExportSettings): ExportProfile {
  return {
    format: toExportFormat(s),
    maxLongEdge: s.resize ? s.longEdge : null,
    sharpenOutput: s.sharpen === "off" ? null : { medium: s.sharpen, amount: s.sharpenAmount },
    nameTemplate: s.nameTemplate.trim() || "{name}",
    conflict: s.conflict,
    metadata: {
      camera: s.writeCameraInfo,
      artist: s.artist.trim(),
      copyright: s.copyright.trim(),
      software: "",
    },
  };
}

/** Đường dẫn thư mục đích cuối cùng (ghép thư mục con nếu có). */
export function resolveDestDir(s: ExportSettings): string {
  const base = s.destDir.trim().replace(/[\\/]+$/, "");
  const sub = s.subfolder.trim().replace(/^[\\/]+|[\\/]+$/g, "");
  if (!base) return "";
  if (!sub) return base;
  const sep = base.includes("\\") ? "\\" : "/";
  return `${base}${sep}${sub}`;
}

/** Trạng thái Zustand của module Xuất. */
export interface ExportState {
  /** Hộp thoại đang mở. */
  open: boolean;
  /** Ngữ cảnh lần mở gần nhất. */
  context: ExportDialogContext;
  /** Cấu hình đang soạn. */
  settings: ExportSettings;
  /** Preset người dùng. */
  userPresets: ExportPreset[];
  /** Preset đang được chọn (nếu cấu hình chưa bị sửa sau khi chọn). */
  activePresetId: string | null;

  /** Mở hộp thoại với ngữ cảnh. */
  openDialog: (context?: ExportDialogContext) => void;
  /** Đóng hộp thoại. */
  closeDialog: () => void;
  /** Sửa một phần cấu hình (bỏ đánh dấu preset đang chọn nếu sửa trường của preset). */
  patchSettings: (patch: Partial<ExportSettings>) => void;
  /** Áp một preset. */
  applyPreset: (preset: ExportPreset) => void;
  /** Lưu cấu hình hiện tại thành preset người dùng. */
  saveUserPreset: (name: string) => void;
  /** Xoá preset người dùng. */
  deleteUserPreset: (id: string) => void;
}

/** Store Zustand của module Xuất. */
export const useExportStore = create<ExportState>((set, get) => ({
  open: false,
  context: {},
  settings: load(SETTINGS_KEY, DEFAULT_SETTINGS),
  userPresets: loadPresets(),
  activePresetId: null,

  openDialog: (context = {}) => set({ open: true, context }),
  closeDialog: () => set({ open: false }),

  patchSettings: (patch) => {
    const settings = { ...get().settings, ...patch };
    save(SETTINGS_KEY, settings);
    const touchesPreset = Object.keys(patch).some(
      (k) => !(NON_PRESET_KEYS as readonly string[]).includes(k),
    );
    set({ settings, activePresetId: touchesPreset ? null : get().activePresetId });
  },

  applyPreset: (preset) => {
    // Preset người dùng lưu trước khi có làm nét đầu ra không có trường này: coi là tắt.
    const settings = {
      ...get().settings,
      sharpen: "off" as const,
      sharpenAmount: "standard" as const,
      ...(preset.settings as Partial<ExportPresetSettings>),
    };
    save(SETTINGS_KEY, settings);
    set({ settings, activePresetId: preset.id });
  },

  saveUserPreset: (name) => {
    const {
      destDir: _d,
      subfolder: _s,
      byCeremony: _b,
      writeCameraInfo: _c,
      artist: _a,
      copyright: _r,
      ...s
    } = get().settings;
    const preset: ExportPreset = {
      id: `user-${Date.now()}`,
      name,
      hint: describeOutput(s),
      settings: s,
      custom: true,
    };
    const userPresets = [...get().userPresets, preset];
    save(PRESETS_KEY, userPresets);
    set({ userPresets, activePresetId: preset.id });
  },

  deleteUserPreset: (id) => {
    const userPresets = get().userPresets.filter((p) => p.id !== id);
    save(PRESETS_KEY, userPresets);
    set({
      userPresets,
      activePresetId: get().activePresetId === id ? null : get().activePresetId,
    });
  },
}));

/**
 * Mở hộp thoại Xuất từ bất cứ đâu (Develop, Thư viện, thanh điều hướng).
 * @param context ảnh đang chỉnh và nhóm ảnh chọn sẵn
 */
export function openExportDialog(context?: ExportDialogContext): void {
  useExportStore.getState().openDialog(context);
}
