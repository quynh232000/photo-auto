/**
 * @module modules/library/hooks/use-library
 * Các hook React Query và lắng nghe sự kiện `jobs:event` của module Thư viện.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { subscribe } from "@/core/ipc";
import {
  closeProject,
  createProject,
  getCurrentProject,
  getJobCounts,
  importSource,
  listPhotos,
  listSources,
  openProject,
  setColorLabel,
  setFlag,
  setRating,
} from "../api/library.api";
import { libraryKeys } from "../api/library.keys";
import { useLibraryStore } from "../store/library.store";
import type { ColorLabel, Flag, JobEvent, PhotoFilter } from "../types";

/** Truy vấn dự án đang mở. */
export function useCurrentProject() {
  return useQuery({
    queryKey: libraryKeys.project(),
    queryFn: getCurrentProject,
  });
}

/** Truy vấn danh sách thư mục nguồn (chỉ chạy khi đã mở dự án). */
export function useSources(enabled: boolean) {
  return useQuery({
    queryKey: libraryKeys.sources(),
    queryFn: listSources,
    enabled,
  });
}

/** Truy vấn danh sách ảnh khớp bộ lọc (tối đa 5000 ảnh đầu). */
export function usePhotos(filter: PhotoFilter, enabled: boolean) {
  return useQuery({
    queryKey: libraryKeys.photos(filter),
    queryFn: () => listPhotos(filter, 0, 5000),
    enabled,
    placeholderData: (prev) => prev,
  });
}

/** Truy vấn thống kê hàng đợi job của dự án đang mở. */
export function useJobCounts(enabled: boolean) {
  return useQuery({
    queryKey: libraryKeys.jobCounts(),
    queryFn: getJobCounts,
    enabled,
  });
}

/** Tạo dự án mới và làm mới toàn bộ cache thư viện. */
export function useCreateProject() {
  const qc = useQueryClient();
  const reset = useLibraryStore((s) => s.reset);
  return useMutation({
    mutationFn: ({ root, name }: { root: string; name: string }) => createProject(root, name),
    onSuccess: () => {
      reset();
      void qc.invalidateQueries({ queryKey: libraryKeys.all });
    },
  });
}

/** Mở dự án có sẵn và làm mới cache thư viện. */
export function useOpenProject() {
  const qc = useQueryClient();
  const reset = useLibraryStore((s) => s.reset);
  return useMutation({
    mutationFn: (root: string) => openProject(root),
    onSuccess: () => {
      reset();
      void qc.invalidateQueries({ queryKey: libraryKeys.all });
    },
  });
}

/** Đóng dự án hiện tại. */
export function useCloseProject() {
  const qc = useQueryClient();
  const reset = useLibraryStore((s) => s.reset);
  return useMutation({
    mutationFn: closeProject,
    onSuccess: () => {
      reset();
      qc.removeQueries({ queryKey: libraryKeys.all });
      void qc.invalidateQueries({ queryKey: libraryKeys.project() });
    },
  });
}

/** Xếp hàng nhập một thư mục nguồn. */
export function useImportSource() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (path: string) => importSource(path),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: libraryKeys.sources() });
      void qc.invalidateQueries({ queryKey: libraryKeys.jobCounts() });
    },
  });
}

/** Đặt cờ Pick/Reject/None cho danh sách ảnh. */
export function useSetFlag() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ ids, flag }: { ids: number[]; flag: Flag }) => setFlag(ids, flag),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() });
    },
  });
}

/** Đặt số sao (0–5) cho danh sách ảnh. */
export function useSetRating() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ ids, rating }: { ids: number[]; rating: number }) => setRating(ids, rating),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() });
    },
  });
}

/** Đặt nhãn màu cho danh sách ảnh. */
export function useSetColorLabel() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ ids, label }: { ids: number[]; label: ColorLabel }) => setColorLabel(ids, label),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() });
    },
  });
}

/**
 * Lắng nghe Tauri event `"jobs:event"` để cập nhật thanh tiến độ và tự động làm mới lưới
 * ảnh trong khi job nhập đang chạy (giới hạn tần suất làm mới mỗi 600 ms).
 */
export function useJobEvents(enabled: boolean) {
  const qc = useQueryClient();
  const setImportProgress = useLibraryStore((s) => s.setImportProgress);
  const lastRefreshRef = useRef(0);

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: (() => void) | undefined;

    void subscribe<JobEvent>("jobs:event", (ev) => {
      if (!active) return;
      if (ev.type === "started") {
        setImportProgress(0);
        void qc.invalidateQueries({ queryKey: libraryKeys.jobCounts() });
      } else if (ev.type === "progress") {
        setImportProgress(ev.progress);
        const now = Date.now();
        if (now - lastRefreshRef.current >= 600) {
          lastRefreshRef.current = now;
          void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() });
        }
      } else if (ev.type === "ended") {
        setImportProgress(null);
        void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() });
        void qc.invalidateQueries({ queryKey: libraryKeys.jobCounts() });
      }
    }).then((fn) => {
      if (!active) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [enabled, qc, setImportProgress]);
}
