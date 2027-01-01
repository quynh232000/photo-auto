/**
 * @module gl-pipeline/auto
 * Gợi ý chỉnh sửa từ chính điểm ảnh: tự động chỉnh sáng ({@link autoTone}) và cân bằng trắng theo một điểm phải
 * trung tính ({@link averageAt} rồi `neutralOffsets` ở `math`).
 *
 * Chỉ tính ra giá trị cho các thanh trượt có sẵn, không thêm bước nào vào pipeline màu, nên ảnh xem và ảnh xuất vẫn
 * khớp nhau như khi người dùng tự kéo.
 */
import { cropUvMatrix } from "./crop";
import { computeToneUniforms, computeWbExposureMat3ColMajor, computeZoneUniforms } from "./math";
import type { BasicAdjust, CropRect, EditRecipe } from "./types";

/** Ảnh tuyến tính Rec.2020 đã thu nhỏ, trước mọi bước chỉnh màu (`GlColorPipeline.readScene`). */
export interface ScenePixels {
  /** Số cột. */
  width: number;
  /** Số hàng. */
  height: number;
  /** `width * height * 4` số float RGBA, hàng trên cùng trước; 1 = cảm biến bão hoà. */
  data: Float32Array;
  /** Nền phơi sáng của ảnh (EV). */
  baselineEv: number;
}

/** Các thanh trượt mà {@link autoTone} đặt. */
export type AutoTone = Pick<
  BasicAdjust,
  "exposure" | "highlights" | "shadows" | "whites" | "blacks"
>;

/** Số điểm lấy mẫu mỗi cạnh của vùng ảnh được giữ lại sau khi cắt. */
const SAMPLES = 96;
/** Trọng số của điểm ở góc ảnh so với giữa ảnh. */
const EDGE_WEIGHT = 0.4;
/** Số mức dùng để tính độ sáng trung bình. */
const LEVELS = 64;
/**
 * Ảnh có độ sáng trung bình (mã gamma 2,4) trong khoảng này thì phơi sáng đã ổn, không đụng tới. Đầu trên để cao:
 * ảnh cưới nền trắng, váy trắng vốn sáng, kéo về mức xám sẽ làm xỉn màu.
 */
const MEAN_RANGE = [0.47, 0.68] as const;
/** Chỉ bù chừng này phần phơi sáng còn thiếu hoặc thừa: ảnh tối thường là cố ý. */
const EXPOSURE_TRUST = 0.75;
/** Giới hạn phơi sáng (EV). Ít giảm hơn tăng: chỗ đã cháy kéo xuống chỉ thành xám, còn mặt người thì tối đi. */
const EXPOSURE_RANGE = [-0.7, 1.75] as const;
/** Độ sáng hiện ra mong muốn: vùng sáng (2% trên cùng) không quá, vùng tối (10% dưới) không dưới, điểm trắng, đen. */
const HIGHLIGHT_MAX = 0.95;
const BRIGHT_MIN = 0.8;
const SHADOW_MIN = 0.17;
const WHITE_MIN = 0.86;
const BLACK_MAX = 0.13;
const MID_GRAY = 0.18;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

function smoothstep(a: number, b: number, x: number): number {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
}

/**
 * Độ sáng hiện ra (mã gamma 2,4, 0..1) của một mức xám `y` tuyến tính: bước 3–6 của pipeline trên một kênh, coi nền
 * sáng quanh điểm đó bằng chính nó. Chỉ để ước lượng, hình thật luôn do shader vẽ.
 */
function displayOf(recipe: EditRecipe, baselineEv: number): (y: number) => number {
  const zone = computeZoneUniforms(recipe, baselineEv);
  const { engine, params } = computeToneUniforms(recipe, baselineEv);
  const [a, gain, knee] = params;
  return (y) => {
    let v = Math.max(y, 2 ** -14) * 2 ** zone.ev;
    const x = Math.log2(v / MID_GRAY);
    v *=
      2 **
      (zone.highlights * smoothstep(-0.5, 3, x) + zone.shadows * (1 - smoothstep(-4.5, 0.5, x)));
    v *= 2 ** (zone.whites * smoothstep(0.5, 3.5, Math.log2(v / MID_GRAY)));
    v += zone.lift * (1 - smoothstep(0, 0.09, v));
    if (zone.crush > 0) {
      v -= zone.crush * (1 - Math.exp(-v / zone.crush)) * (1 - smoothstep(0, 0.09, v));
    }
    if (engine === 1) {
      const c = MID_GRAY * (v / MID_GRAY) ** a;
      v = (c * (1 + c / 256)) / (1 + c);
    } else {
      const q = v ** a;
      v = (gain * q) / (q + knee);
    }
    return clamp(v, 0, 1) ** (1 / 2.4);
  };
}

/** Các mức sáng tuyến tính (sau cân bằng trắng, trước phơi sáng) chia đều phần ảnh trong `crop`, tối trước. */
function luminanceLevels(
  scene: ScenePixels,
  recipe: EditRecipe,
  crop: CropRect | null,
): (share: number) => number {
  const { width, height, data } = scene;
  const m = computeWbExposureMat3ColMajor(
    { ...recipe, normalize: { ...recipe.normalize, ev: 0 } },
    0,
  );
  const at = (i: number) => m[i] ?? 0;
  const scale = 2 ** -recipe.basic.exposure;
  const weightOf = (c: number) =>
    (0.2627 * at(c * 3) + 0.678 * at(c * 3 + 1) + 0.0593 * at(c * 3 + 2)) * scale;
  const luma = [weightOf(0), weightOf(1), weightOf(2)] as const;
  const uv = cropUvMatrix(crop, width, height);
  const t = (i: number) => uv[i] ?? 0;

  const samples: Array<{ y: number; w: number }> = [];
  let total = 0;
  for (let j = 0; j < SAMPLES; j++) {
    for (let i = 0; i < SAMPLES; i++) {
      const u = (i + 0.5) / SAMPLES;
      const v = (j + 0.5) / SAMPLES;
      const sx = Math.floor((t(0) * u + t(3) * v + t(6)) * width);
      const sy = Math.floor((t(1) * u + t(4) * v + t(7)) * height);
      if (sx < 0 || sy < 0 || sx >= width || sy >= height) continue;
      const k = (sy * width + sx) * 4;
      const y =
        luma[0] * (data[k] ?? 0) + luma[1] * (data[k + 1] ?? 0) + luma[2] * (data[k + 2] ?? 0);
      const w = 1 - (1 - EDGE_WEIGHT) * Math.min(1, Math.hypot(u - 0.5, v - 0.5) / 0.7);
      samples.push({ y: Math.max(0, y), w });
      total += w;
    }
  }
  samples.sort((a, b) => a.y - b.y);
  const sums: number[] = [];
  let sum = 0;
  for (const s of samples) {
    sum += s.w;
    sums.push(sum);
  }
  return (share) => {
    const wanted = share * total;
    let lo = 0;
    let hi = sums.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if ((sums[mid] ?? 0) < wanted) lo = mid + 1;
      else hi = mid;
    }
    return samples[lo]?.y ?? 0;
  };
}

/** Giá trị trong `lo`..`hi` để `f` (tăng dần) đạt `target`; kẹp ở hai đầu khi không tới. */
function solve(lo: number, hi: number, target: number, f: (x: number) => number): number {
  let a = lo;
  let b = hi;
  for (let i = 0; i < 20; i++) {
    const mid = (a + b) / 2;
    if (f(mid) < target) a = mid;
    else b = mid;
  }
  return (a + b) / 2;
}

/**
 * Tự động chỉnh sáng: đưa độ sáng chung về khoảng dễ nhìn, kéo lại vùng sáng sắp cháy, mở vùng tối và lấy đủ đen
 * trắng. Ảnh đã ổn thì trả về gần như toàn số 0.
 *
 * Không đụng tới tương phản, màu hay cân bằng trắng. Kết quả tính lại từ đầu, không phụ thuộc các thanh trượt sáng
 * đang có, nên bấm nhiều lần ra như nhau.
 * @param scene ảnh tuyến tính thu nhỏ, chưa cắt
 * @param recipe công thức đang có: dùng cân bằng trắng, tương phản và kết quả cân theo cảnh của nó
 */
export function autoTone(scene: ScenePixels, recipe: EditRecipe): AutoTone {
  const level = luminanceLevels(scene, recipe, recipe.crop);
  const tone: AutoTone = { exposure: 0, highlights: 0, shadows: 0, whites: 0, blacks: 0 };
  const shown = (change: Partial<AutoTone>) =>
    displayOf({ ...recipe, basic: { ...recipe.basic, ...tone, ...change } }, scene.baselineEv);

  const spread = Array.from({ length: LEVELS }, (_, i) => level((i + 0.5) / LEVELS));
  const mean = (exposure: number) => {
    const f = shown({ exposure });
    return spread.reduce((sum, y) => sum + f(y), 0) / LEVELS;
  };
  const [black, dark, bright, white] = [level(0.01), level(0.1), level(0.98), level(0.995)];
  const now = mean(0);
  const wanted = clamp(now, ...MEAN_RANGE);
  let ev = wanted === now ? 0 : solve(-3, 3, wanted, mean) * EXPOSURE_TRUST;
  // Chỗ sáng nhất còn xám thì ảnh thiếu sáng, dù độ sáng trung bình đã vào khoảng ổn (vd. váy trắng chiếm cả khung).
  const brightAt = (exposure: number) => shown({ exposure })(bright);
  if (brightAt(0) < BRIGHT_MIN) ev = Math.max(ev, solve(0, 3, BRIGHT_MIN, brightAt));
  tone.exposure = Math.round(clamp(ev, ...EXPOSURE_RANGE) * 20) / 20;

  if (shown({})(bright) > HIGHLIGHT_MAX) {
    const f = (highlights: number) => shown({ highlights })(bright);
    tone.highlights = Math.round(solve(-45, 0, HIGHLIGHT_MAX, f));
  }
  if (shown({})(dark) < SHADOW_MIN) {
    tone.shadows = Math.round(solve(0, 40, SHADOW_MIN, (shadows) => shown({ shadows })(dark)));
  }
  if (shown({})(white) < WHITE_MIN) {
    tone.whites = Math.round(solve(0, 25, WHITE_MIN, (whites) => shown({ whites })(white)));
  }
  if (shown({})(black) > BLACK_MAX) {
    tone.blacks = Math.round(solve(-15, 0, BLACK_MAX, (blacks) => shown({ blacks })(black)));
  }
  return tone;
}

/**
 * Màu trung bình của một ô vuông nhỏ quanh một điểm.
 * @param scene ảnh tuyến tính thu nhỏ
 * @param u vị trí ngang trên ảnh chưa cắt, 0..1
 * @param v vị trí dọc trên ảnh chưa cắt, 0..1, từ trên xuống
 * @param radius nửa cạnh ô (px của `scene`)
 * @returns RGB tuyến tính Rec.2020, `null` khi điểm nằm ngoài ảnh
 */
export function averageAt(
  { width, height, data }: ScenePixels,
  u: number,
  v: number,
  radius: number,
): [number, number, number] | null {
  if (!(u >= 0 && v >= 0 && u < 1 && v < 1)) return null;
  const cx = Math.floor(u * width);
  const cy = Math.floor(v * height);
  const sum: [number, number, number] = [0, 0, 0];
  let n = 0;
  for (let y = Math.max(0, cy - radius); y <= Math.min(height - 1, cy + radius); y++) {
    for (let x = Math.max(0, cx - radius); x <= Math.min(width - 1, cx + radius); x++) {
      const k = (y * width + x) * 4;
      sum[0] += data[k] ?? 0;
      sum[1] += data[k + 1] ?? 0;
      sum[2] += data[k + 2] ?? 0;
      n++;
    }
  }
  return [sum[0] / n, sum[1] / n, sum[2] / n];
}
