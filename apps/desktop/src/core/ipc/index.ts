/**
 * @module core/ipc
 * Cửa duy nhất để UI nói chuyện với Rust core (thay cho `http` của web app thường).
 *
 * - `command(name, args)`: gọi `#[tauri::command]` có kiểu, lỗi luôn là `IpcError`.
 * - `subscribe(event, handler)`: đăng ký nhận Tauri event từ Rust.
 * - `onFileDrop(handler)`: nhận file người dùng kéo từ ngoài vào cửa sổ.
 * - `paAssetUrl(bucket, fileHash)`: dựng URL `pa://` cho ảnh nhỏ (thumbnail/preview).
 * - `setWindowTitle(title)`: đặt tiêu đề cửa sổ chính.
 *
 * Chỉ dành cho JSON nhỏ và ảnh cache nhỏ. Ảnh lớn (khung f16, tile, mask) **không** đi
 * qua đây mà qua kênh khung ảnh `loadFrame(key)` (ADR-09, sẽ thêm khi làm Develop).
 * Thuộc `core/`: không được import từ `modules/`.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";

/**
 * Lỗi khi gọi lệnh Rust. `message` là câu gốc từ Rust (hoặc lỗi của webview), hiện thẳng cho người dùng
 * được; tên lệnh nằm riêng ở `command` để tra lỗi.
 */
export class IpcError extends Error {
  /** Tên lệnh Tauri đã gọi. */
  readonly command: string;

  /**
   * @param command tên lệnh Tauri
   * @param cause lỗi gốc (Rust trả về chuỗi; webview có thể ném `Error`)
   */
  constructor(command: string, cause: unknown) {
    super(cause instanceof Error ? cause.message : String(cause));
    this.name = "IpcError";
    this.command = command;
  }
}

/**
 * Gọi một lệnh Rust và trả kết quả đã giải mã JSON.
 * @param name tên lệnh (trùng tên hàm `#[tauri::command]`)
 * @param args tham số, khoá viết camelCase (Tauri tự đổi sang snake_case phía Rust)
 * @returns kết quả kiểu `T` (không kiểm tra lúc chạy; kiểu sẽ sinh từ Rust qua shared-types)
 * @throws {IpcError} khi lệnh không tồn tại, bị chặn bởi capability, hoặc Rust trả `Err`
 */
export async function command<T>(name: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(name, args);
  } catch (e) {
    throw new IpcError(name, e);
  }
}

/**
 * Đăng ký nhận một Tauri event từ Rust core.
 * @param event tên event (vd. `"jobs:event"`)
 * @param handler hàm xử lý payload
 * @returns hàm huỷ đăng ký (no-op nếu đang chạy ngoài Tauri)
 */
export async function subscribe<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<() => void> {
  try {
    return await listen<T>(event, (ev) => handler(ev.payload));
  } catch {
    // Chạy trong trình duyệt thường (không có Tauri runtime) thì bỏ qua.
    return () => {};
  }
}

/** Việc kéo file vào cửa sổ: đang ở trên cửa sổ, đã rời đi, hoặc đã thả kèm đường dẫn tuyệt đối. */
export type FileDropEvent =
  | { type: "over" }
  | { type: "leave" }
  | { type: "drop"; paths: string[] };

/**
 * Nhận file, thư mục người dùng kéo từ ngoài vào cửa sổ. Webview không cho JS biết đường dẫn thật, nên phải qua
 * Tauri. Áp cho cả cửa sổ, không theo từng phần tử.
 * @param handler hàm xử lý
 * @returns hàm huỷ đăng ký (no-op nếu đang chạy ngoài Tauri)
 */
export async function onFileDrop(handler: (event: FileDropEvent) => void): Promise<() => void> {
  try {
    return await getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "drop") handler({ type: "drop", paths: payload.paths });
      else handler({ type: payload.type === "leave" ? "leave" : "over" });
    });
  } catch {
    return () => {};
  }
}

/** Nhóm ảnh cache nhỏ phục vụ qua giao thức `pa://`. */
export type PaAssetBucket = "thumbs" | "previews" | "faces";

/**
 * Dựng URL tải ảnh cache nhỏ qua giao thức `pa://` (ADR-09).
 * WebView2 trên Windows ánh xạ custom scheme `pa://` thành `http://pa.localhost/…`;
 * macOS/Linux dùng `pa://localhost/…`.
 * @param bucket nhóm cache (`thumbs` 320 px, `previews` 2048 px, `faces` ảnh nhỏ một khuôn mặt)
 * @param fileHash mã băm hex của ảnh (từ `Photo.fileHash`); với `faces` là tên ảnh nhỏ do Rust trả về
 * @returns URL dùng trực tiếp cho `<img src>`
 */
export function paAssetUrl(bucket: PaAssetBucket, fileHash: string): string {
  const isWindows = typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);
  const origin = isWindows ? "http://pa.localhost" : "pa://localhost";
  return `${origin}/${bucket}/${encodeURIComponent(fileHash)}.jpg`;
}

/**
 * Đặt tiêu đề cửa sổ chính (và `document.title`).
 * @param title chuỗi tiêu đề
 */
export async function setWindowTitle(title: string): Promise<void> {
  document.title = title;
  await getCurrentWindow().setTitle(title);
}
