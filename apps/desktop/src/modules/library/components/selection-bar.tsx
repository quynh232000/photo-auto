/**
 * @module modules/library/components/selection-bar
 * Thanh thao tác nổi dưới lưới, hiện khi có ảnh được chọn: gắn cờ/sao/nhãn, dán chỉnh sửa, áp
 * preset, chỉnh da, khớp giờ hai máy (khi chọn đúng hai ảnh của hai máy), thêm vào hoặc bỏ khỏi bộ sưu tập, và mở Chỉnh màu cho các ảnh đó.
 */
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router";
import { useKeyHints } from "@/core/hotkeys";
import { getCopiedRecipe, subscribeRecipeClipboard } from "@/core/lib/recipe-clipboard";
import { Button, IconButton } from "@/core/ui";
import { SkinBatchDialog } from "@/modules/skin-batch";
import { applyRecipeBatch, listLibraryPresets } from "../api/library.api";
import {
  useCollections,
  useRemoveFromCollection,
  useSaveToCollection,
} from "../hooks/use-collections";
import { photoCameraKey } from "../lib/clock";
import { LIBRARY_COMMANDS } from "../lib/shortcuts";
import { useLibraryStore } from "../store/library.store";
import type { Photo } from "../types";
import { CameraClockDialog } from "./camera-clock-dialog";
import { PhotoMarks } from "./photo-marks";

/** Thời gian hiện thông báo kết quả (ms). */
const NOTICE_MS = 2500;

/** Thuộc tính của {@link SelectionBar}. */
export interface SelectionBarProps {
  /** Ảnh đang hiển thị trên lưới (để tra ảnh được chọn). */
  photos: Photo[];
}

/** Thanh thao tác cho vùng chọn; ẩn khi chưa chọn ảnh nào. */
export function SelectionBar({ photos }: SelectionBarProps) {
  const { hint } = useKeyHints();
  const navigate = useNavigate();
  const selectedIds = useLibraryStore((s) => s.selectedIds);
  const activeId = useLibraryStore((s) => s.activeId);
  const clearSelection = useLibraryStore((s) => s.clearSelection);
  const [hasCopied, setHasCopied] = useState(() => getCopiedRecipe() !== null);
  const [notice, setNotice] = useState<{ text: string; ok: boolean } | null>(null);
  /** Các ảnh đang chỉnh da trong hộp thoại; `null` khi hộp thoại đóng. */
  const [skinIds, setSkinIds] = useState<number[] | null>(null);
  /** Hai ảnh đang khớp giờ trong hộp thoại; `null` khi hộp thoại đóng. */
  const [clockPair, setClockPair] = useState<readonly [Photo, Photo] | null>(null);
  const presets = useQuery({ queryKey: ["library", "presets"], queryFn: listLibraryPresets }).data;

  const collectionId = useLibraryStore((s) => s.filter.collectionId);
  const collections = useCollections().data ?? [];
  const addMut = useSaveToCollection();
  const removeMut = useRemoveFromCollection();
  /** Các bộ sưu tập có thể thêm vào: trừ bộ đang xem. */
  const others = collections.filter((c) => c.id !== collectionId);

  useEffect(() => subscribeRecipeClipboard(() => setHasCopied(getCopiedRecipe() !== null)), []);
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), NOTICE_MS);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const selected = useMemo(() => {
    const ids = new Set(selectedIds);
    return photos.filter((p) => ids.has(p.id));
  }, [photos, selectedIds]);
  /** Đúng hai ảnh có giờ chụp, của hai máy khác nhau. */
  const pair = useMemo(() => {
    const [a, b] = selected;
    if (selected.length !== 2 || !a || !b) return null;
    if (a.captureTime === null || b.captureTime === null) return null;
    return photoCameraKey(a) === photoCameraKey(b) ? null : ([a, b] as const);
  }, [selected]);
  const target = activeId ?? selectedIds[0];
  if (selected.length === 0 || target === undefined) return null;

  /** Chạy một lệnh áp hàng loạt rồi báo kết quả ngay trên thanh. */
  const report = async (run: () => Promise<string>) => {
    try {
      setNotice({ text: await run(), ok: true });
    } catch (e) {
      setNotice({ text: e instanceof Error ? e.message : String(e), ok: false });
    }
  };

  const paste = () => {
    const copied = getCopiedRecipe();
    if (!copied) return;
    void report(async () => {
      const n = await applyRecipeBatch(selectedIds, copied, false, "Dán chỉnh sửa");
      return `Đã dán lên ${n} ảnh`;
    });
  };
  const applyPreset = (id: string) => {
    const preset = presets?.find((p) => p.id === id);
    if (!preset) return;
    void report(async () => {
      const n = await applyRecipeBatch(
        selectedIds,
        // Ghi lại tên preset, để màn Chỉnh màu biết ảnh đang dùng preset nào mà giảm độ đậm.
        { ...preset.recipe, preset_ref: { id: preset.id, strength: 1 } },
        preset.includeWbExposure,
        `Áp preset ${preset.name}`,
      );
      return `Đã áp "${preset.name}" cho ${n} ảnh`;
    });
  };

  const addTo = (id: number) => {
    const name = collections.find((c) => c.id === id)?.name ?? "";
    void report(async () => {
      await addMut.mutateAsync({ target: { id }, ids: selectedIds });
      return `Đã thêm vào "${name}"`;
    });
  };
  const removeFrom = (id: number) =>
    void report(async () => {
      const n = await removeMut.mutateAsync({ id, ids: selectedIds });
      clearSelection();
      return `Đã bỏ ${n} ảnh khỏi bộ sưu tập`;
    });

  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-4 z-20 flex flex-col items-center gap-2 px-4">
      {notice ? (
        <p
          role="status"
          className={`bg-raised rounded-md px-3 py-1.5 text-[13px] shadow-lg ${notice.ok ? "text-emerald-300" : "text-red-300"}`}
        >
          {notice.text}
        </p>
      ) : null}
      <div
        role="toolbar"
        aria-label="Thao tác với ảnh đã chọn"
        className="bg-raised pointer-events-auto flex max-w-full flex-wrap items-center justify-center gap-x-4 gap-y-1 rounded-xl py-1.5 pr-1.5 pl-4 shadow-[0_12px_40px_rgba(0,0,0,0.6)] ring-1 ring-white/10"
      >
        <span className="text-[13px] font-medium whitespace-nowrap text-neutral-100 tabular-nums">
          {selected.length.toLocaleString("vi-VN")} ảnh
        </span>
        <PhotoMarks photos={selected} />
        <div className="flex items-center gap-1">
          {hasCopied ? (
            <Button variant="ghost" className="hover:bg-neutral-700" onClick={paste}>
              Dán chỉnh sửa
            </Button>
          ) : null}
          {(presets?.length ?? 0) > 0 ? (
            <select
              value=""
              aria-label="Áp preset cho ảnh đã chọn"
              onChange={(e) => {
                applyPreset(e.target.value);
                e.currentTarget.blur();
              }}
              className="bg-raised h-8 w-28 rounded-md px-2 text-[13px] text-neutral-200 outline-none hover:bg-neutral-700"
            >
              <option value="">Áp preset</option>
              {[false, true].map((builtin) => {
                const group = presets?.filter((p) => p.builtin === builtin) ?? [];
                return group.length > 0 ? (
                  <optgroup key={String(builtin)} label={builtin ? "Có sẵn" : "Của bạn"}>
                    {group.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </optgroup>
                ) : null;
              })}
            </select>
          ) : null}
          {others.length > 0 ? (
            <select
              value=""
              aria-label="Thêm ảnh đã chọn vào bộ sưu tập"
              onChange={(e) => {
                addTo(Number(e.target.value));
                e.currentTarget.blur();
              }}
              className="bg-raised h-8 w-32 rounded-md px-2 text-[13px] text-neutral-200 outline-none hover:bg-neutral-700"
            >
              <option value="">Thêm vào bộ</option>
              {others.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          ) : null}
          {collectionId !== undefined ? (
            <Button
              variant="ghost"
              title="Bỏ ảnh đã chọn khỏi bộ sưu tập đang xem, ảnh vẫn còn trong dự án"
              className="hover:bg-neutral-700"
              onClick={() => removeFrom(collectionId)}
            >
              Bỏ khỏi bộ
            </Button>
          ) : null}
          {pair ? (
            <Button
              variant="ghost"
              icon="clock"
              title="Hai ảnh này chụp cùng một lúc: dùng chúng để chỉnh đồng hồ hai máy cho khớp"
              className="hover:bg-neutral-700"
              onClick={() => setClockPair(pair)}
            >
              Khớp giờ
            </Button>
          ) : null}
          <Button
            variant="ghost"
            icon="face"
            title="Làm mịn và đều màu da cho các ảnh đã chọn"
            className="hover:bg-neutral-700"
            onClick={() => setSkinIds(selectedIds)}
          >
            Chỉnh da
          </Button>
          <Button
            icon="sliders"
            title={hint("Chỉnh màu", LIBRARY_COMMANDS.develop)}
            className="bg-neutral-700 hover:bg-neutral-600"
            onClick={() => void navigate(`/develop/${target}`)}
          >
            Chỉnh màu
          </Button>
          <IconButton
            icon="close"
            label="Bỏ chọn (Esc)"
            className="hover:bg-neutral-700"
            onClick={clearSelection}
          />
        </div>
      </div>
      {clockPair ? (
        <div className="pointer-events-auto">
          <CameraClockDialog pair={clockPair} onClose={() => setClockPair(null)} />
        </div>
      ) : null}
      {skinIds ? (
        <div className="pointer-events-auto">
          <SkinBatchDialog from={{ photoIds: skinIds }} onClose={() => setSkinIds(null)} />
        </div>
      ) : null}
    </div>
  );
}
