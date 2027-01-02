/**
 * @module modules/develop/lib/temperature
 * Thang của thanh trượt nhiệt độ màu, và phép làm nhiều ảnh ấm lên như nhau. Mắt cảm nhận tỉ lệ giữa hai nhiệt độ chứ
 * không phải hiệu của chúng (2500 → 3000 K đổi màu rõ, 9000 → 9500 K gần như không), nên thanh chạy theo log₂ của
 * Kelvin; 6500 K nằm gần giữa.
 */
import { type EditRecipe, normalizedTemp } from "@photo-auto/gl-pipeline";
import type { SliderUnit } from "@/core/ui";

/** Khoảng mà pipeline nhận (Kelvin), khớp `EditRecipe::effective_temp` ở `pa-color`. */
const MIN = 2000;
const MAX = 25_000;
/** Số gõ vào nhỏ hơn mức này là nghìn Kelvin: người chụp quen viết "5.6" hay "5,6K" cho 5600 K. */
const KILO_BELOW = 100;

/** Gõ thẳng số Kelvin vào ô giá trị. */
const unit: SliderUnit = {
  show: (position) => TEMPERATURE_SCALE.fromPosition(position),
  read: (typed) => Math.log2(Math.max(1, typed < KILO_BELOW ? typed * 1000 : typed)),
  step: 50,
};

/** Đổi giữa Kelvin và vị trí trên thanh trượt. */
export const TEMPERATURE_SCALE = {
  /** `min`, `max`, `step`, `unit` cho `SliderRow`; một bước ≈ 0,7 % (~45 K ở 6500 K). */
  slider: { min: Math.log2(MIN), max: Math.log2(MAX), step: 0.01, unit },
  /** Kẹp vào khoảng pipeline nhận. */
  clamp: (kelvin: number) => Math.min(MAX, Math.max(MIN, kelvin)),
  /** Vị trí của một nhiệt độ màu. */
  toPosition: (kelvin: number) => Math.log2(kelvin),
  /** Nhiệt độ màu tại một vị trí, làm tròn 10 K. */
  fromPosition: (position: number) => Math.round(2 ** position / 10) * 10,
} as const;

/** Nhiệt độ màu đang dùng của một ảnh (K), gồm cả phần chỉnh tay. */
export const temperatureOf = (recipe: EditRecipe) =>
  TEMPERATURE_SCALE.clamp(normalizedTemp(recipe) + recipe.basic.temp_offset);

/** Kelvin đổi sang mired: đổi cùng số mired thì ảnh nào cũng ấm lên hoặc lạnh đi như nhau. */
export const mired = (kelvin: number) => 1e6 / kelvin;

/**
 * Nhiệt độ màu sau khi đổi thêm một số mired, trong khoảng pipeline nhận (K).
 * @param kelvin nhiệt độ màu lúc này
 * @param shift số mired cộng thêm
 */
export const shiftMired = (kelvin: number, shift: number) =>
  // Kẹp trước khi chia, để không bao giờ chia cho số ≤ 0.
  1e6 / Math.min(mired(MIN), Math.max(mired(MAX), mired(kelvin) + shift));
