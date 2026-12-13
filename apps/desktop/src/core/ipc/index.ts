/**
 * @module core/ipc
 * Cửa duy nhất để UI nói chuyện với Rust core (thay cho `http` của web app thường).
 *
 * - `command(name, args)`: gọi `#[tauri::command]` có kiểu, lỗi luôn là `IpcError`.
 * - `setWindowTitle(title)`: đặt tiêu đề cửa sổ chính.
 *
 * Chỉ dành cho JSON nhỏ. Ảnh lớn (khung f16, tile, mask) **không** đi qua đây mà qua kênh
 * khung ảnh `loadFrame(key)` (ADR-09, sẽ thêm khi làm Develop). Thuộc `core/`: không được
 * import từ `modules/`.
 */
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Lỗi khi gọi lệnh Rust: tên lệnh + thông điệp gốc từ Rust (hoặc lỗi của webview). */
export class IpcError extends Error {
  /** Tên lệnh Tauri đã gọi. */
  readonly command: string;

  /**
   * @param command tên lệnh Tauri
   * @param cause lỗi gốc (Rust trả về chuỗi; webview có thể ném `Error`)
   */
  constructor(command: string, cause: unknown) {
    super(`${command}: ${cause instanceof Error ? cause.message : String(cause)}`);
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
 * Đặt tiêu đề cửa sổ chính (và `document.title`).
 * @param title chuỗi tiêu đề
 */
export async function setWindowTitle(title: string): Promise<void> {
  document.title = title;
  await getCurrentWindow().setTitle(title);
}
