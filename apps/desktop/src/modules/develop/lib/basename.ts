/**
 * @module modules/develop/lib/basename
 * Tên file trong một đường dẫn.
 */

/** Trích tên file từ đường dẫn Windows hoặc macOS. */
export function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}
