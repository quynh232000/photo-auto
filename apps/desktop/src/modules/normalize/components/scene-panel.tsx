/**
 * @module modules/normalize/components/scene-panel
 * Panel phải của màn Cảnh: chỉnh cảnh đang xem (phơi sáng, ấm / lạnh, tint, khoá, gộp) và mục tiêu
 * chung của cả buổi chụp. Kéo thanh trượt thì ảnh đổi ngay; giá trị được ghi khi thả tay.
 */
import { Button, Icon, SliderRow } from "@/core/ui";
import type { SceneActions } from "../hooks/use-normalize";
import { count, ISSUE_TEXT, needsReview, signed, timeRange } from "../lib/labels";
import { useNormalizeStore } from "../store/normalize.store";
import {
  DEFAULT_SETTINGS,
  type NormalizeSettings,
  type SceneOffsets,
  type SceneView,
} from "../types";

/** Dải màu của thanh ấm / lạnh và thanh tint, cùng kiểu với màn Chỉnh màu. */
const WARMTH_TRACK = "linear-gradient(to right, #3b6fd6, #d9d9d9, #e0b331)";
const TINT_TRACK = "linear-gradient(to right, #3aa84a, #d9d9d9, #c447b8)";

/** Thuộc tính của {@link ScenePanel}. */
export interface ScenePanelProps {
  /** Cảnh đang xem. */
  scene: SceneView;
  /** Thứ tự của cảnh (từ 1) và tổng số cảnh. */
  position: { index: number; total: number };
  /** Thiết lập đang lưu của dự án. */
  settings: NormalizeSettings;
  /** Các thao tác ghi kết quả. */
  actions: SceneActions;
  /** Khoá hoặc mở khoá cảnh đang xem. */
  onToggleLock: () => void;
  /** Gộp với cảnh trước; không có khi đây là cảnh đầu. */
  onMergePrevious?: () => void;
  /** Gộp với cảnh sau; không có khi đây là cảnh cuối. */
  onMergeNext?: () => void;
}

/** Panel chỉnh cảnh và mục tiêu chung. */
export function ScenePanel(props: ScenePanelProps) {
  return (
    <aside className="bg-panel flex w-[300px] shrink-0 flex-col overflow-y-auto border-l border-black/40">
      <CurrentScene {...props} />
      <ProjectTarget settings={props.settings} actions={props.actions} />
    </aside>
  );
}

/** Phần chỉnh của cảnh đang xem. */
function CurrentScene({
  scene,
  position,
  actions,
  onToggleLock,
  onMergePrevious,
  onMergeNext,
}: ScenePanelProps) {
  const draft = useNormalizeStore((s) => s.draft);
  const dragScene = useNormalizeStore((s) => s.dragScene);
  const settleDraft = useNormalizeStore((s) => s.settleDraft);
  const shown = draft?.sceneId === scene.id ? { ...scene, ...draft.offsets } : scene;
  const edited = shown.userEv !== 0 || shown.userWarmth !== 0 || shown.userTint !== 0;
  const review = needsReview(scene);

  /** Ghi phần đang kéo, rồi bỏ nó khi kết quả thật đã về tới giao diện. */
  const commit = async () => {
    const pending = useNormalizeStore.getState().draft;
    if (!pending) return;
    await actions.updateScene(pending.sceneId, pending.offsets);
    settleDraft(pending);
  };
  const set = (offsets: Partial<SceneOffsets>) => {
    dragScene(scene.id, offsets);
    void commit();
  };
  const slider = (key: keyof SceneOffsets) => ({
    value: shown[key],
    blurOnRelease: true,
    onChange: (v: number) => dragScene(scene.id, { [key]: v }),
    onCommitEnd: () => void commit(),
    onReset: () => set({ [key]: 0 }),
  });

  return (
    <section className="flex flex-col gap-4 border-b border-neutral-800 px-4 py-4">
      <div>
        <h2 className="flex items-baseline justify-between gap-2 text-[15px] font-semibold text-neutral-50 tabular-nums">
          Cảnh {position.index}/{position.total}
          <span className="text-[13px] font-normal text-neutral-400">{timeRange(scene)}</span>
        </h2>
        <p
          title="Số ảnh, màu ánh sáng đo được và mức bù sáng chung của cảnh"
          className="mt-1 text-[13px] leading-5 text-neutral-400 tabular-nums"
        >
          {count(scene.count)} ảnh, {Math.round(scene.kelvin / 50) * 50} K, bù {signed(scene.ev, 2)}{" "}
          EV
          {scene.camera ? <span className="block truncate">{scene.camera}</span> : null}
        </p>
      </div>

      {/* Khoá hay chưa thì khối này vẫn cao như nhau: thả thanh trượt làm cảnh tự khoá, và thanh
          trượt không được chạy khỏi con trỏ. */}
      <div className="flex flex-col gap-2">
        {scene.issues.length > 0 ? (
          <ul
            className={`flex flex-col gap-1.5 text-[13px] leading-5 ${review ? "text-amber-200" : "text-neutral-400"}`}
          >
            {scene.issues.map((issue) => (
              <li key={issue} className="flex gap-2">
                <Icon name={review ? "warning" : "info"} className="mt-0.5 h-4 w-4" />
                {ISSUE_TEXT[issue]}
              </li>
            ))}
          </ul>
        ) : null}
        <Button
          icon={review ? "check" : "lock"}
          title={
            scene.locked
              ? "Lần Cân lại sau sẽ tính lại cảnh này từ đầu (L)"
              : "Giữ nguyên cảnh này trong những lần Cân lại sau (L)"
          }
          onClick={onToggleLock}
        >
          {scene.locked ? "Mở khoá" : review ? "Ổn, khoá cảnh này" : "Khoá cảnh này"}
        </Button>
      </div>

      <div className="flex flex-col gap-1.5">
        <SliderRow
          {...slider("userEv")}
          label="Phơi sáng"
          hint="Sáng hơn hoặc tối hơn cho mọi ảnh trong cảnh"
          min={-3}
          max={3}
          step={0.05}
          display={signed(shown.userEv, 2)}
        />
        <SliderRow
          {...slider("userWarmth")}
          label="Lạnh / Ấm"
          min={-100}
          max={100}
          track={WARMTH_TRACK}
        />
        <SliderRow
          {...slider("userTint")}
          label="Lục / Hồng"
          min={-50}
          max={50}
          track={TINT_TRACK}
        />
        <div className="mt-1 flex items-center justify-between gap-2">
          <span className="text-[12px] leading-4 text-neutral-500">
            {scene.locked
              ? "Đã khoá: Cân lại và mục tiêu chung không đụng tới."
              : "Áp cho cả cảnh, chỉnh xong thì cảnh tự khoá."}
          </span>
          <Button
            variant="ghost"
            disabled={!edited}
            onClick={() => set({ userEv: 0, userWarmth: 0, userTint: 0 })}
          >
            Đặt lại
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-2 gap-2">
        <Button disabled={actions.busy || !onMergePrevious} onClick={onMergePrevious}>
          Gộp cảnh trước
        </Button>
        <Button disabled={actions.busy || !onMergeNext} onClick={onMergeNext}>
          Gộp cảnh sau
        </Button>
      </div>
    </section>
  );
}

/** Mục tiêu chung của cả buổi chụp. */
function ProjectTarget({ settings, actions }: Pick<ScenePanelProps, "settings" | "actions">) {
  const draft = useNormalizeStore((s) => s.settingsDraft);
  const dragSettings = useNormalizeStore((s) => s.dragSettings);
  const settleSettings = useNormalizeStore((s) => s.settleSettings);
  const shown = { ...settings, ...draft };

  const commit = async () => {
    const pending = useNormalizeStore.getState().settingsDraft;
    if (!pending) return;
    await actions.saveSettings({ ...settings, ...pending });
    settleSettings(pending);
  };
  const slider = (key: keyof NormalizeSettings) => ({
    value: shown[key],
    origin: DEFAULT_SETTINGS[key],
    blurOnRelease: true,
    onChange: (v: number) => dragSettings({ [key]: v }),
    onCommitEnd: () => void commit(),
    onReset: () => {
      dragSettings({ [key]: DEFAULT_SETTINGS[key] });
      void commit();
    },
  });

  return (
    <section className="flex flex-col gap-3 px-4 py-4">
      <div>
        <h2 className="text-[15px] font-semibold text-neutral-50">Cả buổi chụp</h2>
        <p className="mt-1 text-[13px] leading-5 text-neutral-400">
          Mục tiêu chung cho mọi cảnh chưa khoá.
        </p>
      </div>
      <div className="flex flex-col gap-1.5">
        <SliderRow
          {...slider("skinLightness")}
          label="Độ sáng da"
          hint="Da người trên ảnh xuất sáng tới mức này, thang 0 tới 100"
          min={55}
          max={78}
          display={`${Math.round(shown.skinLightness)}`}
        />
        <SliderRow
          {...slider("warmth")}
          label="Tông lạnh / ấm"
          hint="0 là màu trắng trung tính"
          min={-30}
          max={30}
          track={WARMTH_TRACK}
        />
        <SliderRow
          {...slider("strength")}
          label="Độ mạnh"
          hint="0% là ảnh như chưa cân, 100% là theo đúng kết quả cân"
          min={0}
          max={1}
          step={0.01}
          display={`${Math.round(shown.strength * 100)}%`}
        />
      </div>
    </section>
  );
}
