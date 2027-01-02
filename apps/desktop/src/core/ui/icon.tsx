/**
 * @module core/ui/icon
 * Bộ biểu tượng nét mảnh của app (lưới 16×16, nét 1,4). Thêm biểu tượng mới vào {@link PATHS}.
 */

const PATHS = {
  grid: "M2.5 2.5h4.5v4.5H2.5zM9 2.5h4.5v4.5H9zM2.5 9h4.5v4.5H2.5zM9 9h4.5v4.5H9z",
  sliders:
    "M2 4.5h5M10.5 4.5H14M2 11.5h2.5M8 11.5h6M8.75 2.75a1.75 1.75 0 110 3.5 1.75 1.75 0 010-3.5zM6.25 9.75a1.75 1.75 0 110 3.5 1.75 1.75 0 010-3.5z",
  export: "M8 10V2M5 5l3-3 3 3M3 10v3.5h10V10",
  import: "M8 2v8M5 7l3 3 3-3M3 10v3.5h10V10",
  keyboard:
    "M1.5 4.5a1 1 0 011-1h11a1 1 0 011 1v7a1 1 0 01-1 1h-11a1 1 0 01-1-1zM4 6.2h.01M6.7 6.2h.01M9.3 6.2h.01M12 6.2h.01M4 8.2h.01M6.7 8.2h.01M9.3 8.2h.01M12 8.2h.01M5 10.4h6",
  settings:
    "M8 5.8a2.2 2.2 0 110 4.4 2.2 2.2 0 010-4.4zM8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M12.4 3.6l-1.2 1.2M4.8 11.2l-1.2 1.2",
  check: "M3 8.5l3.2 3.2L13 4.8",
  close: "M4 4l8 8M12 4l-8 8",
  undo: "M4 6h6a3 3 0 010 6H7M6 4L4 6l2 2",
  left: "M10 3L5 8l5 5",
  right: "M6 3l5 5-5 5",
  up: "M3 10l5-5 5 5",
  down: "M3 6l5 5 5-5",
  stack: "M4.5 5.5h9v8h-9zM2.5 11V3.2h8.5",
  sparkle: "M7 2.5l1.4 3.6L12 7.5 8.4 8.9 7 12.5 5.6 8.9 2 7.5l3.6-1.4zM12.5 10.5v3M11 12h3",
  face: "M8 2a6 6 0 110 12A6 6 0 018 2zM6 6.8h.01M10 6.8h.01M5.7 9.6c1.2 1.4 3.4 1.4 4.6 0",
  folder: "M2 4.5h4l1.5 1.5H14v6.5H2z",
  folderPlus: "M2 4.5h4l1.5 1.5H14v6.5H2zM8 7.5v3.6M6.2 9.3h3.6",
  flag: "M4 14V2.5M4 3h8l-1.8 2.8L12 8.6H4",
  filter: "M2 3.5h12L9.5 8.8v4L6.5 14V8.8z",
  eject: "M8 3l4.5 5.5h-9zM3.5 12h9",
  chip: "M4.5 4.5h7v7h-7zM6.5 2v2.5M9.5 2v2.5M6.5 11.5V14M9.5 11.5V14M2 6.5h2.5M2 9.5h2.5M11.5 6.5H14M11.5 9.5H14",
  info: "M8 2a6 6 0 110 12A6 6 0 018 2zM8 7.5v3.5M8 5h.01",
  clock: "M8 2a6 6 0 110 12A6 6 0 018 2zM8 4.8V8l2.2 1.6",
  scene:
    "M1.5 10.5h13M4.5 10.5a3.5 3.5 0 017 0M8 2.5v1.8M3.2 4.7l1.2 1.2M12.8 4.7l-1.2 1.2M4 13.2h8",
  inspect: "M7 2.5a4.5 4.5 0 110 9 4.5 4.5 0 010-9zM10.3 10.3l3.2 3.2M5 7.1l1.5 1.5L9.2 5.7",
  list: "M5.5 4h8M5.5 8h8M5.5 12h8M2.5 4h.01M2.5 8h.01M2.5 12h.01",
  lock: "M4 7.5h8v6H4zM5.5 7.5V5a2.5 2.5 0 015 0v2.5",
  unlock: "M4 7.5h8v6H4zM5.5 7.5V4.6a2.5 2.5 0 014.8-.9",
  eraser: "M9.2 2.6l4.2 4.2-6.2 6.2H4.8L2.4 10.6a1 1 0 010-1.4zM5.8 6l4.2 4.2M7.2 13H14",
  crop: "M4 1.5V12h10.5M1.5 4H12v10.5",
  pipette:
    "M9.3 4.2l2.5 2.5M8 5.5L3 10.5v2.5h2.5l5-5M8.4 3.8l3.8 3.8M10.2 4.9l1.6-1.9a1.4 1.4 0 011.9 2l-1.9 1.5",
  waist: "M4 2c0 3.5 2 4 2 6s-2 2.5-2 6M12 2c0 3.5-2 4-2 6s2 2.5 2 6M1 8h2.6M15 8h-2.6",
  local: "M8 2.5a5.5 5.5 0 110 11 5.5 5.5 0 010-11zM8 2.5v11M8 5.2h4.6M8 8h5.5M8 10.8h4.6",
  gradient: "M2.5 3h11M2.5 6.3h11M4.5 9.6h7M6.5 13h3",
  circle: "M8 2.8a5.2 5.2 0 110 10.4A5.2 5.2 0 018 2.8z",
  brush:
    "M13.6 2.4L7.9 8.1M7.8 8.2a2.3 2.3 0 00-3.4.6c-.7 1.2 0 2.9-2.4 3.7 2.6 1.3 6 .8 6.6-1.6.2-1-.1-2-.8-2.7z",
  warning: "M8 2.8l6 10.4H2zM8 6.6v3.2M8 11.5h.01",
  compare: "M2.5 3.5h11v9h-11zM8 1.5v13M10 6.5h1.5M10 9.5h1.5",
  link: "M6.3 9.7l3.4-3.4M7.4 4.6l1.5-1.5a2.83 2.83 0 014 4l-1.5 1.5M8.6 11.4l-1.5 1.5a2.83 2.83 0 01-4-4l1.5-1.5",
} as const;

/** Tên biểu tượng có sẵn. */
export type IconName = keyof typeof PATHS;

/** Thuộc tính của {@link Icon}. */
export interface IconProps {
  /** Tên biểu tượng. */
  name: IconName;
  /** Lớp Tailwind, thường để đặt cỡ (mặc định 16 px). */
  className?: string;
}

/** Biểu tượng trang trí, theo màu chữ hiện tại; ẩn với trình đọc màn hình. */
export function Icon({ name, className = "h-4 w-4" }: IconProps) {
  return (
    <svg
      className={`shrink-0 ${className}`}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d={PATHS[name]} />
    </svg>
  );
}
