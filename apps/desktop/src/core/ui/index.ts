/**
 * @module core/ui
 * Design system tối thiểu, trung lập domain. Thêm component vào đây khi từ hai module trở lên
 * cần dùng (Rule of Two). Token màu nằm ở `src/styles.css`.
 */
export { Button, type ButtonProps, IconButton, type IconButtonProps } from "./button";
export { EmptyState, type EmptyStateProps } from "./empty-state";
export { Icon, type IconName, type IconProps } from "./icon";
export { Kbd } from "./kbd";
export { Page, type PageProps } from "./page";
export { PanelCard, type PanelCardProps } from "./panel-card";
export { Segmented, type SegmentedProps } from "./segmented";
