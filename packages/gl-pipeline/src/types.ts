/**
 * @module gl-pipeline/types
 * Kiểu dữ liệu `EditRecipe` và LUT 3D khớp 1-1 với schema JSON của `crates/pa-color`.
 */

/** Lớp chuẩn hoá tự động theo cụm cảnh (Phase 4). */
export interface NormalizeAdjust {
  /** Bù phơi sáng chuẩn hoá (EV). */
  ev: number;
  /** Nhiệt độ màu chuẩn hoá (Kelvin). */
  temp: number;
  /** Sắc độ chuẩn hoá (-150..150). */
  tint: number;
  /** Định danh cụm cảnh. */
  scene_cluster_id: string | null;
  /** Độ mạnh áp dụng (0..1). */
  strength: number;
  /** Định danh model/thuật toán sinh chuẩn hoá. */
  model_ref: string | null;
}

/** Nhóm thanh trượt cơ bản. */
export interface BasicAdjust {
  /** Phơi sáng tương đối (EV). */
  exposure: number;
  /** Độ lệch nhiệt độ màu (Kelvin). */
  temp_offset: number;
  /** Độ lệch sắc độ. */
  tint_offset: number;
  /** Tương phản (-100..100). */
  contrast: number;
  /** Vùng sáng (-100..100). */
  highlights: number;
  /** Vùng tối (-100..100). */
  shadows: number;
  /** Điểm trắng (-100..100). */
  whites: number;
  /** Điểm đen (-100..100). */
  blacks: number;
  /** Độ rực bảo vệ tông da (-100..100). */
  vibrance: number;
  /** Độ bão hoà toàn cục (-100..100). */
  saturation: number;
}

/** 4 vùng tham số của Tone Curve (-100..100). */
export interface ParametricCurve {
  /** Highlights. */
  h: number;
  /** Lights. */
  l: number;
  /** Darks. */
  d: number;
  /** Shadows. */
  s: number;
}

/** Đường cong tông màu (bước 7): các thanh trượt tham số, rồi đường cong chung, rồi đường cong riêng từng kênh. */
export interface ToneCurve {
  /** 4 thanh trượt tham số. */
  parametric: ParametricCurve;
  /** Đường cong chung cho cả ba kênh: các điểm `[x, y]` trong `[0, 1]`. */
  points_rgb: Array<[number, number]>;
  /** Đường cong riêng của kênh đỏ, áp sau đường cong chung; thiếu là không đổi. */
  points_red?: Array<[number, number]>;
  /** Như `points_red`, cho kênh lục. */
  points_green?: Array<[number, number]>;
  /** Như `points_red`, cho kênh lam. */
  points_blue?: Array<[number, number]>;
}

/** Chỉnh H/S/L cho một dải màu (-100..100). */
export interface HslBand {
  /** Dịch sắc độ. */
  h: number;
  /** Độ bão hoà. */
  s: number;
  /** Độ sáng. */
  l: number;
}

/** 8 dải màu HSL trong OkLCh (bước 8). */
export interface HslAdjust {
  /** Đỏ (20°). */
  red: HslBand;
  /** Cam (50°). */
  orange: HslBand;
  /** Vàng (95°). */
  yellow: HslBand;
  /** Lục (140°). */
  green: HslBand;
  /** Lam ngọc (195°). */
  aqua: HslBand;
  /** Lam (250°). */
  blue: HslBand;
  /** Tím (290°). */
  purple: HslBand;
  /** Hồng (330°). */
  magenta: HslBand;
}

/** Màu và độ sáng thêm vào một vùng sáng tối. */
export interface GradeZone {
  /** Màu trên vòng màu (độ, 0..360): 0 đỏ, 60 vàng, 120 lục, 180 lam ngọc, 240 lam, 300 hồng tím. */
  h: number;
  /** Đậm nhạt (0..100); 0 là không nhuộm màu. */
  s: number;
  /** Sáng hơn hoặc tối đi (-100..100). */
  l: number;
}

/**
 * Màu riêng cho vùng tối, vùng giữa, vùng sáng và cả ảnh (bước 9a, 05-pipeline-spec §2.3). Các số cùng nghĩa với Color
 * Grading của Lightroom.
 */
export interface ColorGrade {
  /** Vùng tối. */
  shadows: GradeZone;
  /** Vùng giữa. */
  midtones: GradeZone;
  /** Vùng sáng. */
  highlights: GradeZone;
  /** Cả ảnh như nhau. */
  global: GradeZone;
  /** Pha trộn (0..100, mặc định 50): các vùng lấn sang nhau nhiều hay ít. */
  blending: number;
  /** Cân bằng (-100..100): âm thì vùng tối rộng ra, dương thì vùng sáng rộng ra. */
  balance: number;
}

/** Một mức chỉnh da. */
export interface SkinLevel {
  /** Làm mịn (0..100). */
  smooth: number;
  /** Đều màu (0..100). */
  even: number;
}

/** Mức chỉnh da riêng của một người, thay cho mức chung của ảnh. */
export interface SkinPerson extends SkinLevel {
  /** Tâm khuôn mặt `[x, y]`, 0..1 theo chiều rộng và chiều cao ảnh đã xoay theo EXIF, chưa cắt. */
  at: [number, number];
}

/** Chỉnh da (05-pipeline-spec §6.1), chỉ tác động lên da của những người có khuôn mặt trong ảnh. */
export interface SkinRetouch extends SkinLevel {
  /** Những người có mức riêng; thiếu khi mọi người theo mức chung. */
  people?: SkinPerson[];
}

/** Một khuôn mặt mà bản đồ da được dựng từ đó. */
export interface SkinFace {
  /** Tâm mặt `[x, y]`, 0..1 theo chiều rộng và chiều cao ảnh. */
  at: [number, number];
  /** Cỡ mặt (căn bậc hai diện tích khung mặt), theo tỉ lệ cạnh dài của ảnh. */
  size: number;
}

/** Một nét cọ trên ảnh đã xoay theo EXIF, chưa cắt. */
export interface BrushStroke {
  /** Bán kính cọ, theo tỉ lệ cạnh dài của ảnh. */
  radius: number;
  /** Nét khoanh tròn quanh vật: phần bên trong cũng được chọn. */
  fill: boolean;
  /** Các điểm `[x, y]` nối tiếp nhau, 0..1 theo chiều rộng và chiều cao ảnh. */
  points: Array<[number, number]>;
}

/** Một lần xoá vật thể (05-pipeline-spec §6.2). */
export interface InpaintOp {
  /** Loại phép sửa. */
  kind: "inpaint";
  /** Định danh trong recipe. */
  id: string;
  /** Các nét cọ tạo thành vùng cần xoá. */
  strokes: BrushStroke[];
  /** Lần thử thứ mấy (từ 0); mỗi lần cho một kết quả khác. */
  variant: number;
}

/** Một lần bóp eo (05-pipeline-spec §7). Toạ độ 0..1 theo ảnh đã xoay theo EXIF, chưa cắt. */
export interface WaistOp {
  /** Loại phép sửa. */
  kind: "waist";
  /** Định danh trong recipe. */
  id: string;
  /** Một mép eo. */
  from: [number, number];
  /** Mép eo bên kia. */
  to: [number, number];
  /** Tầm ảnh hưởng về phía ngực và phía hông, theo tỉ lệ độ dài đường eo. */
  reach: number;
  /** Mức bóp (0..100). */
  amount: number;
}

/** Một phép sửa điểm ảnh; các phép áp lần lượt, phép sau thấy kết quả của phép trước. */
export type RetouchOp = InpaintOp | WaistOp;

/** Một nét cọ thêm vào hoặc bớt khỏi vùng chỉnh, trên ảnh đã xoay theo EXIF, chưa cắt. */
export interface LocalStroke {
  /** `true` = bớt khỏi vùng, `false` = thêm vào. */
  erase: boolean;
  /** Bán kính cọ, theo tỉ lệ cạnh dài của ảnh; nửa ngoài tan dần. */
  radius: number;
  /** Các điểm `[x, y]` nối tiếp nhau, 0..1 theo chiều rộng và chiều cao ảnh. */
  points: Array<[number, number]>;
}

/** Hình của một vùng chỉnh, trước khi đảo và tô thêm. Toạ độ 0..1 theo ảnh đã xoay theo EXIF, chưa cắt. */
export type LocalShape =
  /** Trống: vùng chỉ gồm những chỗ được tô cọ. */
  | { kind: "brush" }
  /** Mọi người trong ảnh, do AI tìm. Đảo lại thành nền. */
  | { kind: "person" }
  /** Dải chuyển: đậm hoàn toàn từ `from` trở ra sau, tắt hẳn từ `to` trở đi. */
  | { kind: "linear"; from: [number, number]; to: [number, number] }
  /** Hình tròn hoặc bầu dục: hai bán kính (ngang, dọc) theo tỉ lệ **cạnh dài**, `feather` 0..1 là phần tan dần. */
  | { kind: "radial"; center: [number, number]; radius: [number, number]; feather: number };

/** Các thanh trượt của một vùng. */
export interface LocalValues {
  /** Sáng hơn hoặc tối đi (EV). */
  exposure: number;
  /** Tương phản (-100..100). */
  contrast: number;
  /** Ấm (dương) hoặc lạnh (âm), -100..100. */
  warmth: number;
  /** Độ màu (-100..100); -100 là đen trắng. */
  saturation: number;
}

/** Một vùng chỉnh riêng (05-pipeline-spec §2.1). */
export interface LocalArea extends LocalValues {
  /** Định danh trong recipe. */
  id: string;
  /** Hình của vùng. */
  shape: LocalShape;
  /** Chỉnh phần nằm **ngoài** hình. */
  invert: boolean;
  /** Các nét cọ thêm bớt, áp sau khi đảo, nét sau đè nét trước. */
  strokes: LocalStroke[];
}

/** Mask người của một ảnh, do AI tìm (`pa_color::PersonMask`). Bản xuất dùng đúng mask này. */
export interface PersonMaskData {
  /** Số cột. */
  width: number;
  /** Số hàng. */
  height: number;
  /** Một byte mỗi điểm, 255 = người. Hàng trên cùng trước. */
  data: Uint8Array;
}

/** Hiệu ứng cả ảnh (05-pipeline-spec §2.2); mọi số bằng 0 là tắt. */
export interface Effects {
  /** Độ trong (-100..100): làm rõ hoặc làm mềm chi tiết nhỏ. */
  clarity: number;
  /** Viền ảnh (-100..100): âm là tối dần ra bốn góc, dương là sáng dần. Theo khung đã cắt. */
  vignette: number;
  /** Hạt phim (0..100). */
  grain: number;
  /** Khử nhiễu (0..100); không nằm trong preset. */
  denoise: number;
}

/** Tham chiếu LUT sáng tạo (`.cube`, bước 10). */
export interface LutRef {
  /** Băm hoặc định danh LUT. */
  hash: string;
  /** Tên hiển thị. */
  name: string;
  /** Độ mạnh pha trộn (0..1). */
  strength: number;
  /** Không gian đầu vào (mặc định `rec709_g24`). */
  input_space: string;
}

/**
 * Preset mà ảnh đang dùng. Chỉ để giao diện nhớ: các số của preset đã nằm sẵn trong recipe, pipeline không đọc phần
 * này.
 */
export interface PresetRef {
  /** Định danh preset. */
  id: string;
  /** Độ đậm (0..1): các số của preset trong recipe đã nhân với mức này. */
  strength: number;
}

/** Vùng cắt và góc xoay chuẩn hoá (0..1). */
export interface CropRect {
  /** Góc trái. */
  x: number;
  /** Góc trên. */
  y: number;
  /** Chiều rộng. */
  w: number;
  /** Chiều cao. */
  h: number;
  /** Góc xoay (độ). */
  angle: number;
}

/** Toàn bộ công thức chỉnh sửa không phá huỷ (05-pipeline-spec §3). */
export interface EditRecipe {
  /** Phiên bản schema (hiện tại = 1). */
  schema_version: number;
  /** Phiên bản engine màu mà recipe được chỉnh trên đó (xem `engineOf`). */
  engine_version: string;
  /** Profile máy ảnh (`"auto"` hoặc định danh riêng). */
  camera_profile: string;
  /** Lớp chuẩn hoá cảnh. */
  normalize: NormalizeAdjust;
  /** Thanh trượt cơ bản. */
  basic: BasicAdjust;
  /** Đường cong tông màu. */
  tone_curve: ToneCurve;
  /** Chỉnh HSL 8 dải. */
  hsl: HslAdjust;
  /** Màu riêng cho vùng tối, vùng giữa, vùng sáng; thiếu khi mọi số ở mặc định (xem `gradeOf`). */
  grade?: ColorGrade;
  /** LUT sáng tạo nếu có. */
  lut_ref: LutRef | null;
  /** Preset đang dùng; thiếu khi ảnh chưa áp preset nào. */
  preset_ref?: PresetRef;
  /** Hiệu ứng cả ảnh; thiếu khi không có hiệu ứng nào (xem `effectsOf`). */
  effects?: Effects;
  /** Làm mịn da và đều màu da; recipe lưu trước khi có công cụ này thì thiếu (xem `skinOf`). */
  skin?: SkinRetouch;
  /** Các lần xoá vật thể và bóp eo của riêng ảnh này; recipe lưu trước khi có công cụ này thì thiếu (xem `retouchOf`). */
  retouch_ops?: RetouchOp[];
  /** Các vùng chỉnh riêng của ảnh này; thiếu khi không có vùng nào (xem `localOf`). */
  local?: LocalArea[];
  /** Vùng cắt/xoay nếu có. */
  crop: CropRect | null;
}

/** Dữ liệu LUT 3D phẳng sẵn sàng nạp lên GPU (`size³ * 3` số float RGB, R nhanh nhất). */
export interface Lut3DData {
  /** Kích thước mỗi cạnh (2..65). */
  size: number;
  /** Mảng float dài `size * size * size * 3`. */
  data: Float32Array;
}

/**
 * Mask luminance của Highlights / Shadows (bước 4) do `pa_color::ToneMask` tính sẵn một lần mỗi ảnh:
 * hệ số guided filter `a, b` trên lưới thấp, nền sáng `= a · log2(Y) + b`.
 */
export interface ToneMaskData {
  /** Số cột của lưới. */
  width: number;
  /** Số hàng của lưới. */
  height: number;
  /** `width * height * 2` số float xen kẽ `a, b`, hàng trên cùng trước. */
  data: Float32Array;
}

/**
 * Bản đồ làm mịn da của một ảnh, do Rust tính sẵn (`pa_color::SkinMap`): lượng đổi sáng và đổi màu của từng điểm ở
 * độ mạnh tối đa. Bản xuất dùng đúng bản đồ này.
 */
export interface SkinMapData {
  /** Số cột. */
  width: number;
  /** Số hàng. */
  height: number;
  /** `width * height * 4` byte: `ΔY, Δ(R/G), Δ(B/G)`, alpha 255; 128 là không đổi. Hàng trên cùng trước. */
  data: Uint8Array;
  /** Các khuôn mặt, mặt lớn trước. */
  faces: readonly SkinFace[];
}

/** Một vùng chữ nhật của ảnh (px). */
export interface TileRegion {
  /** Cột đầu. */
  x: number;
  /** Hàng đầu. */
  y: number;
  /** Rộng. */
  width: number;
  /** Cao. */
  height: number;
}

/** Các vùng của ảnh làm việc bị phép xoá vật thể thay đổi, do Rust dựng sẵn. */
export interface RetouchTiles {
  /** Các vùng; có thể chồng nhau. */
  regions: readonly TileRegion[];
  /** `RGBA16F` của mọi vùng theo thứ tự `regions`, khi chưa xoá gì. */
  original: Uint16Array;
  /** Như `original`, sau khi áp **mọi** phép xoá: chỗ hai vùng chồng nhau thì hai bên giống nhau. */
  patched: Uint16Array;
  /** Mask Highlights / Shadows của ảnh đã xoá. */
  mask: ToneMaskData;
}

/** Ảnh nguồn Rec.2020 tuyến tính để nạp lên GPU, hàng trên cùng trước. */
export interface SourceImage {
  /** Số cột (px). */
  width: number;
  /** Số hàng (px). */
  height: number;
  /**
   * Điểm ảnh; định dạng suy từ kiểu mảng:
   * - `Uint16Array`: RGBA16F, 4 số float16 mỗi điểm (ảnh làm việc của Develop);
   * - `Uint32Array`: RGB9E5, 1 số mỗi điểm (ảnh đo 512 px của Smart Normalize).
   */
  data: Uint16Array | Uint32Array;
  /**
   * Nền phơi sáng của ảnh (EV): lượng để ảnh chưa chỉnh gì sáng bằng JPEG của máy, do Rust đo.
   * Recipe engine 1 bỏ qua.
   */
  baselineEv: number;
}

/** Phiên bản engine màu hiện tại, ghi vào recipe mới (khớp `pa_color::ENGINE_VERSION`). */
export const ENGINE_VERSION = "2.0.0";

/** Phần chỉnh da của một recipe; mọi thanh bằng 0 khi recipe lưu trước khi có công cụ này. */
export function skinOf(recipe: Pick<EditRecipe, "skin">): SkinRetouch {
  return recipe.skin ?? { smooth: 0, even: 0 };
}

/** Recipe có chỉnh da hay không, tức có cần bản đồ da của ảnh. */
export function hasSkinRetouch(recipe: Pick<EditRecipe, "skin">): boolean {
  const skin = skinOf(recipe);
  return [skin, ...(skin.people ?? [])].some(({ smooth, even }) => smooth > 0 || even > 0);
}

const NO_RETOUCH: readonly RetouchOp[] = [];

/** Các lần xoá vật thể của một recipe. Trả cùng một mảng rỗng khi không có, nên so được bằng tham chiếu. */
export function retouchOf(recipe: Pick<EditRecipe, "retouch_ops">): readonly RetouchOp[] {
  return recipe.retouch_ops ?? NO_RETOUCH;
}

/** Tạo một `EditRecipe` mặc định (không chỉnh gì) ở engine hiện tại. */
export function defaultRecipe(): EditRecipe {
  const zeroBand = (): HslBand => ({ h: 0, s: 0, l: 0 });
  return {
    schema_version: 1,
    engine_version: ENGINE_VERSION,
    camera_profile: "auto",
    normalize: {
      ev: 0,
      temp: 6500,
      tint: 0,
      scene_cluster_id: null,
      strength: 1,
      model_ref: null,
    },
    basic: {
      exposure: 0,
      temp_offset: 0,
      tint_offset: 0,
      contrast: 0,
      highlights: 0,
      shadows: 0,
      whites: 0,
      blacks: 0,
      vibrance: 0,
      saturation: 0,
    },
    tone_curve: {
      parametric: { h: 0, l: 0, d: 0, s: 0 },
      points_rgb: [
        [0, 0],
        [1, 1],
      ],
    },
    hsl: {
      red: zeroBand(),
      orange: zeroBand(),
      yellow: zeroBand(),
      green: zeroBand(),
      aqua: zeroBand(),
      blue: zeroBand(),
      purple: zeroBand(),
      magenta: zeroBand(),
    },
    lut_ref: null,
    skin: { smooth: 0, even: 0 },
    retouch_ops: [],
    crop: null,
  };
}
