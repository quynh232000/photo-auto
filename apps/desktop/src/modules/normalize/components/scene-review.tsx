/**
 * @module modules/normalize/components/scene-review
 * Phần duyệt của màn Cảnh: danh sách cảnh, lưới ảnh của cảnh đang xem, thanh thao tác và panel chỉnh.
 * Nơi quyết định cảnh nào đang xem, ảnh nào đang chọn, và mỗi phím hay nút làm gì với chúng.
 */
import { useMemo } from "react";
import { useNavigate } from "react-router";
import type { BackState } from "@/core/lib/back-target";
import { type SceneActions, useScenePhotos } from "../hooks/use-normalize";
import { usePreview } from "../hooks/use-preview";
import { useSceneShortcuts } from "../hooks/use-scene-shortcuts";
import { needsReview } from "../lib/labels";
import { useNormalizeStore } from "../store/normalize.store";
import type { NormalizeOverview, ScenePhotoView, SceneView } from "../types";
import { SceneGrid } from "./scene-grid";
import { SceneList } from "./scene-list";
import { ScenePanel } from "./scene-panel";
import { SceneSelectionBar } from "./scene-selection-bar";

/** Thuộc tính của {@link SceneReview}. */
export interface SceneReviewProps {
  /** Kết quả cân hiện có. */
  overview: NormalizeOverview;
  /** Cảnh đang xem, một trong `overview.scenes`. */
  current: SceneView;
  /** Các thao tác trên kết quả. */
  actions: SceneActions;
}

const NO_PHOTOS: readonly ScenePhotoView[] = [];

/** Chỉnh màu mở từ đây thì `Esc` quay lại đây. */
const BACK_HERE: BackState = { from: { path: "/normalize", label: "Cảnh" } };

/** Ba cột duyệt cảnh. */
export function SceneReview({ overview, current, actions }: SceneReviewProps) {
  const navigate = useNavigate();
  const { scenes, settings, reference } = overview;
  const onlyReview = useNormalizeStore((s) => s.onlyReview);
  const selectedIds = useNormalizeStore((s) => s.selectedIds);
  const activeId = useNormalizeStore((s) => s.activeId);
  const openScene = useNormalizeStore((s) => s.openScene);
  const selectPhoto = useNormalizeStore((s) => s.selectPhoto);
  const clearSelection = useNormalizeStore((s) => s.clearSelection);
  const toggleBefore = useNormalizeStore((s) => s.toggleBefore);

  const detail = useScenePhotos(current.id);
  const photos = detail.data?.photos ?? NO_PHOTOS;
  const preview = usePreview(settings.strength);
  const recipes = useMemo(
    () => detail.data?.photos.map((v) => preview(v.recipe, current.id, detail.data)) ?? [],
    [detail.data, current.id, preview],
  );
  const covers = useMemo(
    () => new Map(scenes.map((s) => [s.id, preview(s.cover.recipe, s.id, s)])),
    [scenes, preview],
  );

  // ── Cảnh ──
  const toReview = useMemo(() => scenes.filter(needsReview), [scenes]);
  const listed = onlyReview ? toReview : scenes;
  const at = scenes.indexOf(current);
  /** Cảnh kế tiếp trong danh sách đang hiện, kể cả khi cảnh đang xem đã rời danh sách đó. */
  const neighbour = (step: -1 | 1): SceneView | undefined =>
    step > 0
      ? listed.find((s) => scenes.indexOf(s) > at)
      : listed.filter((s) => scenes.indexOf(s) < at).at(-1);
  const stepScene = (step: -1 | 1) => {
    const next = neighbour(step);
    if (next) openScene(next.id);
  };
  const toggleLock = () => {
    void actions.updateScene(current.id, { locked: !current.locked });
    // Đang duyệt danh sách "Cần duyệt": cảnh vừa khoá rời danh sách, nên sang luôn cảnh kế tiếp.
    const next = neighbour(1) ?? neighbour(-1);
    if (onlyReview && !current.locked && next) openScene(next.id);
  };

  // ── Ảnh ──
  const ids = photos.map((p) => p.photo.id);
  const selected = ids.filter((id) => selectedIds.includes(id));
  const activeIndex = activeId === null ? -1 : ids.indexOf(activeId);
  const stepPhoto = (step: -1 | 1) => {
    const next = ids[activeIndex < 0 ? 0 : activeIndex + step];
    if (next !== undefined) selectPhoto(next);
  };
  const develop = (photoId: number) => {
    selectPhoto(photoId);
    void navigate(`/develop/${photoId}`, { state: BACK_HERE });
  };

  // ── Chia lại cảnh ──
  /** Gom `photoIds` với cả cảnh `into`; `undefined` khi không có cảnh đó hoặc ảnh chưa tải xong. */
  const joinTo = (into: SceneView | undefined, photoIds: number[]) =>
    into && photoIds.length > 0 ? () => actions.regroup(photoIds, into.id) : undefined;
  const previous = scenes[at - 1];
  const next = scenes[at + 1];
  const split = activeIndex > 0 ? () => actions.regroup(ids.slice(activeIndex)) : undefined;
  const extract = selected.length < ids.length ? () => actions.regroup(selected) : undefined;

  // ── Màu da chuẩn ──
  const candidate = selected.length === 1 ? selected[0] : undefined;
  const pickReference =
    candidate !== undefined && candidate !== reference?.photo.id
      ? () => actions.setReference(candidate)
      : undefined;
  const openReference = () => {
    if (!reference || reference.sceneId === null) return;
    openScene(reference.sceneId);
    selectPhoto(reference.photo.id);
  };

  useSceneShortcuts({
    onStepScene: stepScene,
    onStepPhoto: stepPhoto,
    onToggleBefore: toggleBefore,
    onToggleLock: toggleLock,
    onSplit: actions.busy ? undefined : split,
    onReference: actions.busy ? undefined : pickReference,
    onDevelop: activeIndex >= 0 ? () => develop(ids[activeIndex] ?? 0) : undefined,
    onEscape: clearSelection,
  });

  return (
    <div className="flex min-h-0 flex-1">
      <SceneList
        scenes={listed}
        total={scenes.length}
        reviewCount={toReview.length}
        currentId={current.id}
        covers={covers}
      />
      <section aria-label="Ảnh trong cảnh" className="relative min-w-0 flex-1">
        {detail.isError && !detail.isFetching && !actions.busy ? (
          <p role="alert" className="p-6 text-red-300">
            {detail.error.message}
          </p>
        ) : null}
        <SceneGrid
          key={current.id}
          photos={photos}
          recipes={recipes}
          strength={settings.strength}
          referenceId={reference?.photo.id ?? null}
          onDevelop={develop}
        />
        {selected.length > 0 ? (
          <SceneSelectionBar
            selected={selected.length}
            busy={actions.busy}
            onSplit={split}
            onExtract={extract}
            onMovePrevious={joinTo(previous, selected)}
            onMoveNext={joinTo(next, selected)}
            onReference={pickReference}
            onDevelop={() => develop(ids[activeIndex] ?? selected[0] ?? 0)}
            onClear={clearSelection}
          />
        ) : null}
      </section>
      <ScenePanel
        scene={current}
        position={{ index: at + 1, total: scenes.length }}
        settings={settings}
        reference={reference}
        onOpenReference={openReference}
        actions={actions}
        onToggleLock={toggleLock}
        onMergePrevious={joinTo(previous, ids)}
        onMergeNext={joinTo(next, ids)}
      />
    </div>
  );
}
