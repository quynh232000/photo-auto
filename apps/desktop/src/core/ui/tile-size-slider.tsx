/**
 * @module core/ui/tile-size-slider
 * Thanh chỉnh cỡ ô của một lưới ảnh.
 */
import { Icon } from "./icon";

/** Thuộc tính của {@link TileSizeSlider}. */
export interface TileSizeSliderProps {
  /** Bề rộng mong muốn của ô (px). */
  value: number;
  /** Bề rộng nhỏ nhất (px). */
  min: number;
  /** Bề rộng lớn nhất (px). */
  max: number;
  /** Gọi liên tục khi kéo. */
  onChange: (value: number) => void;
  /** Lớp Tailwind thêm. */
  className?: string;
}

/** Thanh cỡ ô, bước 10 px. Thả chuột thì bỏ focus để phím mũi tên quay về lưới. */
export function TileSizeSlider({ value, min, max, onChange, className = "" }: TileSizeSliderProps) {
  return (
    <label
      className={`flex items-center gap-2 text-neutral-500 ${className}`}
      title="Cỡ ảnh trên lưới"
    >
      <Icon name="grid" className="h-3.5 w-3.5" />
      <input
        type="range"
        aria-label="Cỡ ảnh trên lưới"
        min={min}
        max={max}
        step={10}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerUp={(e) => e.currentTarget.blur()}
        className="w-28"
      />
    </label>
  );
}
