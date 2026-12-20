/**
 * @module core/ui/kbd
 * Phím vẽ dạng mũ phím, dùng trong gợi ý và bảng phím tắt.
 */

/** Một mũ phím nhỏ ghi `children`. */
export function Kbd({ children }: { children: string }) {
  return (
    <kbd className="bg-raised inline-flex h-5 min-w-5 items-center justify-center rounded border border-neutral-600/70 border-b-neutral-500 px-1.5 font-sans text-[11px] leading-none font-medium text-neutral-200">
      {children}
    </kbd>
  );
}
