/**
 * @module app/providers
 * Provider gốc của cây React: React Query (state lấy từ Rust core). State phía client nằm trong
 * store Zustand của từng module, không cần provider.
 */
import { notifyManager, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";

// Kết quả về cùng lúc thì tới React trong một lượt. Mặc định mỗi kết quả là một lượt dựng riêng: vài trăm ô ảnh cùng nhận
// recipe sẽ bị React coi là vòng lặp vô tận.
notifyManager.setScheduler(queueMicrotask);

/**
 * Bọc toàn app bằng `QueryClientProvider`.
 * Không tự thử lại khi lỗi: lỗi IPC cục bộ hiếm khi tự hết, thử lại chỉ làm chậm phản hồi.
 */
export function Providers({ children }: { children: ReactNode }) {
  const [queryClient] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>;
}
