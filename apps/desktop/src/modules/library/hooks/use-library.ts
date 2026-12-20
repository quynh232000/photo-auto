/**
 * @module modules/library/hooks/use-library
 * Các hook React Query và lắng nghe sự kiện `jobs:event` của module Thư viện.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { subscribe } from "@/core/ipc";
import { cullingKeys } from "@/modules/culling";
import {
  closeProject,
  createProject,
  getCurrentProject,
  getSidecarCandidates,
  importSource,
  listPhotos,
  listSources,
  openProject,
  restoreSidecars,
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

/**
 * Số ảnh của từng cờ khi các điều kiện lọc khác giữ nguyên (hiện trên nút lọc cờ).
 * @param filter bộ lọc hiện tại; phần `flag` bị bỏ qua
 */
export function useFlagCounts(filter: PhotoFilter) {
  const rest: PhotoFilter = { ...filter, flag: undefined };
  return useQuery({
    queryKey: libraryKeys.flagCounts(rest),
    queryFn: async () => {
      const total = async (flag?: Flag) => (await listPhotos({ ...rest, flag }, 0, 1)).total;
      const [all, pick, reject, none] = await Promise.all([
        total(),
        total("pick"),
        total("reject"),
        total("none"),
      ]);
      return { all, pick, reject, none };
    },
    placeholderData: (prev) => prev,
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
      void qc.resetQueries({ queryKey: cullingKeys.all });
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
      void qc.resetQueries({ queryKey: cullingKeys.all });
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
      qc.removeQueries({ queryKey: cullingKeys.all });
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
    },
  });
}

/** Đặt cờ Pick/Reject/None cho danh sách ảnh. */
export function useSetFlag() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ ids, flag }: { ids: number[]; flag: Flag }) => setFlag(ids, flag),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: cullingKeys.burstsRoot() });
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
 * Ảnh có thể khôi phục recipe từ sidecar `.pa.json`. Chỉ truy vấn sau khi có lần nhập xong
 * trong phiên (`importsFinished > 0`); mỗi lần nhập xong thì truy vấn lại.
 */
export function useSidecarCandidates(enabled: boolean) {
  const importsFinished = useLibraryStore((s) => s.importsFinished);
  return useQuery({
    queryKey: [...libraryKeys.sidecarCandidates(), importsFinished],
    queryFn: getSidecarCandidates,
    enabled: enabled && importsFinished > 0,
  });
}

/** Khôi phục recipe từ sidecar cho các ảnh; xong thì làm mới danh sách ứng viên. */
export function useRestoreSidecars() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (photoIds: number[]) => restoreSidecars(photoIds),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: libraryKeys.sidecarCandidates() });
    },
  });
}

/** Loại job nhập thư mục nguồn (khớp `JOB_IMPORT_SOURCE` ở Rust). */
const JOB_IMPORT_SOURCE = "import_source";
/** Loại job phân tích AI một ảnh (khớp `JOB_ANALYZE_PHOTO` ở Rust). */
const JOB_ANALYZE_PHOTO = "analyze_photo";

/**
 * Lắng nghe Tauri event `"jobs:event"` để cập nhật thanh tiến độ và tự động làm mới lưới
 * ảnh trong khi job nhập đang chạy (giới hạn tần suất làm mới mỗi 600 ms). Job nhập kết thúc
 * `done` thì báo store để kiểm tra sidecar (`ended` không mang `kind`, nên nhớ id từ `started`).
 *
 * Job phân tích AI (mỗi ảnh một job, hàng chục job mỗi giây) bị bỏ qua: không đổi lưới ảnh, và
 * tiến độ của nó do `useAnalysisProgress` đọc riêng.
 */
export function useJobEvents(enabled: boolean) {
  const qc = useQueryClient();
  const setImportProgress = useLibraryStore((s) => s.setImportProgress);
  const markImportFinished = useLibraryStore((s) => s.markImportFinished);
  const lastRefreshRef = useRef(0);
  const importJobsRef = useRef(new Set<number>());
  const analyzeJobsRef = useRef(new Set<number>());

  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let unlisten: (() => void) | undefined;

    void subscribe<JobEvent>("jobs:event", (ev) => {
      if (!active) return;
      if (ev.type === "started" && ev.kind === JOB_ANALYZE_PHOTO) {
        analyzeJobsRef.current.add(ev.id);
        return;
      }
      if (ev.type === "progress" && analyzeJobsRef.current.has(ev.id)) return;
      if (ev.type === "ended" && analyzeJobsRef.current.delete(ev.id)) return;
      if (ev.type === "started") {
        if (ev.kind === JOB_IMPORT_SOURCE) importJobsRef.current.add(ev.id);
        setImportProgress(0);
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
        if (importJobsRef.current.delete(ev.id)) {
          void qc.invalidateQueries({ queryKey: libraryKeys.analysisProgress() });
          if (ev.status === "done") markImportFinished();
        }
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
  }, [enabled, qc, setImportProgress, markImportFinished]);
}
