/**
 * @module modules/normalize/components/scene-selection-bar
 * Thanh thao tác nổi dưới lưới, hiện khi có ảnh được chọn: chia lại cảnh quanh các ảnh đó (tách, gom
 * riêng, chuyển sang cảnh bên cạnh) hoặc mở ảnh ở Chỉnh màu.
 */
import { Button, IconButton } from "@/core/ui";
import { count } from "../lib/labels";

/** Thuộc tính của {@link SceneSelectionBar}. */
export interface SceneSelectionBarProps {
  /** Số ảnh đang chọn. */
  selected: number;
  /** Đang có thao tác khác chạy: khoá các nút chia cảnh. */
  busy: boolean;
  /** Tách mọi ảnh từ ảnh đang trỏ trở đi; không có khi ảnh đang trỏ là ảnh đầu cảnh. */
  onSplit?: () => void;
  /** Gom ảnh đang chọn thành cảnh riêng; không có khi đã chọn cả cảnh. */
  onExtract?: () => void;
  /** Chuyển ảnh đang chọn sang cảnh trước; không có khi đây là cảnh đầu. */
  onMovePrevious?: () => void;
  /** Chuyển ảnh đang chọn sang cảnh sau; không có khi đây là cảnh cuối. */
  onMoveNext?: () => void;
  /** Mở ảnh đang trỏ ở Chỉnh màu. */
  onDevelop: () => void;
  /** Bỏ chọn. */
  onClear: () => void;
}

/** Thanh thao tác cho vùng chọn. */
export function SceneSelectionBar(props: SceneSelectionBarProps) {
  const { selected, busy, onSplit, onExtract, onMovePrevious, onMoveNext } = props;
  const regroup = [
    ["Tách từ đây", "Ảnh đang trỏ và mọi ảnh sau nó thành cảnh mới (S)", onSplit],
    ["Tách riêng", "Chỉ các ảnh đang chọn thành một cảnh mới", onExtract],
    ["Sang cảnh trước", "Chuyển các ảnh đang chọn sang cảnh đứng trước", onMovePrevious],
    ["Sang cảnh sau", "Chuyển các ảnh đang chọn sang cảnh đứng sau", onMoveNext],
  ] as const;

  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-4 z-20 flex justify-center px-4">
      <div
        role="toolbar"
        aria-label="Thao tác với ảnh đã chọn"
        className="bg-raised pointer-events-auto flex max-w-full flex-wrap items-center justify-center gap-1 rounded-xl py-1.5 pr-1.5 pl-4 shadow-[0_12px_40px_rgba(0,0,0,0.6)] ring-1 ring-white/10"
      >
        <span className="mr-2 text-[13px] font-medium whitespace-nowrap text-neutral-100 tabular-nums">
          {count(selected)} ảnh
        </span>
        {regroup.map(([label, title, action]) => (
          <Button
            key={label}
            variant="ghost"
            className="hover:bg-neutral-700"
            title={title}
            disabled={busy || !action}
            onClick={action}
          >
            {label}
          </Button>
        ))}
        <Button
          icon="sliders"
          title="Mở ảnh đang trỏ ở Chỉnh màu (D)"
          className="ml-1 bg-neutral-700 hover:bg-neutral-600"
          onClick={props.onDevelop}
        >
          Chỉnh màu
        </Button>
        <IconButton
          icon="close"
          label="Bỏ chọn (Esc)"
          className="hover:bg-neutral-700"
          onClick={props.onClear}
        />
      </div>
    </div>
  );
}
