/**
 * @module modules/library/hooks/use-client-photos
 * Tìm ảnh gốc cho nhiều ảnh khách gửi, lần lượt từng ảnh, dừng và chạy tiếp được.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { clientFiles, findByImage } from "../api/client-photos.api";
import type { ImageMatch } from "../types";

/** Trạng thái và thao tác của lượt tìm theo ảnh. */
export interface ClientPhotoSearch {
  /** Kết quả các ảnh đã tìm, theo thứ tự tìm. */
  results: ImageMatch[];
  /** Số ảnh chưa tìm, tính cả ảnh đang tìm. */
  waiting: number;
  /** Đang tìm. */
  running: boolean;
  /** Tên các file bị bỏ qua vì app không đọc được loại đó. */
  skipped: string[];
  /** Lỗi chung đã làm lượt tìm dừng lại; `null` khi không có. */
  error: string | null;
  /** Thêm file hoặc thư mục rồi tìm; ảnh đã thêm trước đó không tìm lại. */
  add: (paths: string[]) => Promise<void>;
  /** Dừng sau ảnh đang tìm. */
  stop: () => void;
  /** Tìm tiếp các ảnh còn lại. */
  resume: () => void;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Lượt tìm ảnh gốc từ ảnh khách gửi. Component gỡ ra thì lượt tìm dừng.
 * @param onFound gọi với mỗi kết quả "chắc chắn", để chọn sẵn ảnh đó
 */
export function useClientPhotos(onFound: (match: ImageMatch) => void): ClientPhotoSearch {
  const [results, setResults] = useState<ImageMatch[]>([]);
  const [waiting, setWaiting] = useState(0);
  const [running, setRunning] = useState(false);
  const [skipped, setSkipped] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  /** Ảnh chưa xong; ảnh đầu là ảnh đang tìm. */
  const queue = useRef<string[]>([]);
  const known = useRef(new Set<string>());
  const active = useRef(false);
  const stopped = useRef(false);
  const found = useRef(onFound);
  found.current = onFound;

  const stop = useCallback(() => {
    stopped.current = true;
  }, []);
  useEffect(() => stop, [stop]);

  const resume = useCallback(async () => {
    stopped.current = false;
    if (active.current) return;
    active.current = true;
    setRunning(true);
    setError(null);
    for (let path = queue.current[0]; path && !stopped.current; path = queue.current[0]) {
      try {
        const match = await findByImage(path);
        queue.current.shift();
        setResults((prev) => [...prev, match]);
        setWaiting(queue.current.length);
        if (match.status === "found") found.current(match);
      } catch (e) {
        // Lỗi chung: ảnh sau cũng sẽ lỗi như vậy, nên giữ nguyên hàng chờ để tìm tiếp sau khi sửa.
        setError(message(e));
        break;
      }
    }
    active.current = false;
    setRunning(false);
  }, []);

  const add = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;
      try {
        const files = await clientFiles(paths);
        const fresh = files.photos.filter((p) => !known.current.has(p));
        for (const p of fresh) known.current.add(p);
        queue.current.push(...fresh);
        setWaiting(queue.current.length);
        setSkipped((prev) => [...new Set([...prev, ...files.skipped])]);
        if (fresh.length > 0) await resume();
      } catch (e) {
        setError(message(e));
      }
    },
    [resume],
  );

  return { results, waiting, running, skipped, error, add, stop, resume };
}
