/**
 * @module modules/export/components/export-form
 * Nội dung chính của màn Xuất, bố cục kiểu hộp thoại Export của các app chỉnh ảnh:
 * cột trái là preset xuất (dựng sẵn + của người dùng), cột phải là các mục cấu hình
 * (Ảnh xuất · Vị trí · Đặt tên · Định dạng · Kích thước · Làm nét · Thông tin ảnh), chân có tóm
 * tắt và
 * nút Xuất.
 * Dùng chung cho hộp thoại ({@link ExportDialog}) và trang `/export`.
 */

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { Segmented } from "@/core/ui";
import {
  fetchCollectionPhotoIds,
  fetchPhotoIds,
  getOpenProject,
  listExportCollections,
  pickExportFolder,
  previewCeremonyFolders,
  startExportBatch,
} from "../api/export.api";
import { exportKeys } from "../api/export.keys";
import {
  BUILTIN_EXPORT_PRESETS,
  describeOutput,
  type ExportDialogContext,
  type ExportPreset,
  type ExportScope,
  resolveDestDir,
  toExportProfile,
  useExportStore,
} from "../store/export.store";
import type { ConflictPolicy, ExportFormat, SharpenAmount, SharpenMedium } from "../types";
import { CeremonyFolders } from "./ceremony-folders";

/** Thuộc tính của {@link ExportForm}. */
export interface ExportFormProps {
  /** Ngữ cảnh mở (ảnh đang chỉnh, nhóm chọn sẵn). */
  context: ExportDialogContext;
  /** Gọi sau khi lượt xuất đã được xếp hàng thành công. */
  onStarted?: () => void;
  /** Khi có: hiện nút "Huỷ" ở chân (dùng trong hộp thoại). */
  onCancel?: () => void;
}

/** Mẫu tên nhanh. */
const NAME_TEMPLATES: ReadonlyArray<{ value: string; label: string }> = [
  { value: "{name}", label: "Tên gốc" },
  { value: "{name}_{seq}", label: "Tên gốc + số thứ tự" },
  { value: "{seq}", label: "Chỉ số thứ tự" },
];

/** Cạnh dài gợi ý (px). */
const LONG_EDGE_CHIPS = [2048, 3000, 4096, 6000] as const;

/** Ký tự không hợp lệ trong tên file Windows. */
const INVALID_NAME_CHARS = /[<>:"/\\|?*]/;

/** Bỏ phần mở rộng khỏi tên file. */
function stem(fileName: string): string {
  const dot = fileName.lastIndexOf(".");
  return dot > 0 ? fileName.slice(0, dot) : fileName;
}

/** Phần mở rộng của `fileName` (rỗng nếu không có). */
function extension(fileName: string): string {
  return fileName.slice(stem(fileName).length + 1);
}

/** Form cấu hình và khởi chạy một lượt xuất. */
export function ExportForm({ context, onStarted, onCancel }: ExportFormProps) {
  const qc = useQueryClient();
  const settings = useExportStore((s) => s.settings);
  const patch = useExportStore((s) => s.patchSettings);
  const userPresets = useExportStore((s) => s.userPresets);
  const activePresetId = useExportStore((s) => s.activePresetId);
  const applyPreset = useExportStore((s) => s.applyPreset);
  const saveUserPreset = useExportStore((s) => s.saveUserPreset);
  const deleteUserPreset = useExportStore((s) => s.deleteUserPreset);

  const [scope, setScope] = useState<ExportScope>(
    context.scope ?? (context.currentPhotoId ? "current" : "pick"),
  );
  const [useSubfolder, setUseSubfolder] = useState(settings.subfolder.trim() !== "");
  const [savingPreset, setSavingPreset] = useState(false);
  const [presetName, setPresetName] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const projectQuery = useQuery({ queryKey: exportKeys.project(), queryFn: getOpenProject });
  const hasProject = Boolean(projectQuery.data);
  const pickQuery = useQuery({
    queryKey: exportKeys.ids("pick"),
    queryFn: () => fetchPhotoIds("pick"),
    enabled: hasProject,
  });
  const ratedQuery = useQuery({
    queryKey: exportKeys.ids("rated"),
    queryFn: () => fetchPhotoIds("rated"),
    enabled: hasProject,
  });
  const allQuery = useQuery({
    queryKey: exportKeys.ids("all"),
    queryFn: () => fetchPhotoIds("all"),
    enabled: hasProject,
  });

  const collections =
    useQuery({
      queryKey: exportKeys.collections(),
      queryFn: listExportCollections,
      enabled: hasProject,
    }).data ?? [];
  const [chosenCollection, setChosenCollection] = useState(context.collectionId);
  // Bộ đã chọn có thể vừa bị xoá ở Thư viện: quay về bộ mới nhất.
  const collectionId =
    (collections.find((c) => c.id === chosenCollection) ?? collections.at(-1))?.id ?? null;
  const collectionQuery = useQuery({
    queryKey: exportKeys.collectionIds(collectionId),
    queryFn: () => (collectionId === null ? [] : fetchCollectionPhotoIds(collectionId)),
    enabled: collectionId !== null,
  });

  const scopeIds: Record<ExportScope, number[]> = {
    current: context.currentPhotoId ? [context.currentPhotoId] : [],
    pick: pickQuery.data ?? [],
    rated: ratedQuery.data ?? [],
    collection: collectionQuery.data ?? [],
    all: allQuery.data ?? [],
  };
  const targetIds = scopeIds[scope];
  const foldersQuery = useQuery({
    queryKey: exportKeys.ceremonyFolders(targetIds),
    queryFn: () => previewCeremonyFolders(targetIds),
    enabled: hasProject && settings.byCeremony && targetIds.length > 0,
  });

  if (projectQuery.isPending) {
    return <div className="p-8 text-center text-[13px] text-neutral-500">Đang kiểm tra dự án…</div>;
  }
  if (!projectQuery.data) {
    return (
      <div className="p-8 text-center text-[13px] text-neutral-400">
        Chưa mở dự án nào. Hãy mở hoặc tạo dự án ở <strong>Thư viện</strong> trước khi xuất ảnh.
      </div>
    );
  }

  const destDir = resolveDestDir({
    ...settings,
    subfolder: useSubfolder ? settings.subfolder : "",
  });

  const sampleFile = context.currentFileName ?? "IMG_0001.ARW";
  const sampleStem = stem(sampleFile);
  const isOriginal = settings.format === "original";
  const ext = isOriginal ? extension(sampleFile) : settings.format === "jpeg" ? "jpg" : "tif";
  const template = settings.nameTemplate.trim() || "{name}";
  const sampleName = `${template.replaceAll("{name}", sampleStem).replaceAll("{seq}", "0001")}.${ext}`;
  const nameInvalid = INVALID_NAME_CHARS.test(
    template.replaceAll("{name}", "").replaceAll("{seq}", ""),
  );

  const blocker =
    targetIds.length === 0
      ? scope === "pick"
        ? "Chưa có ảnh nào được chọn giữ."
        : scope === "rated"
          ? "Chưa có ảnh nào được gắn sao."
          : scope === "collection"
            ? "Bộ sưu tập này chưa có ảnh."
            : "Không có ảnh nào để xuất."
      : !destDir
        ? "Chưa chọn thư mục lưu ảnh."
        : nameInvalid
          ? 'Mẫu tên chứa ký tự không hợp lệ (< > : " / \\ | ? *).'
          : null;

  const handleStart = async () => {
    if (blocker) return;
    setError(null);
    setSubmitting(true);
    try {
      await startExportBatch(targetIds, destDir, toExportProfile(settings), settings.byCeremony);
      await qc.invalidateQueries({ queryKey: exportKeys.batches() });
      onStarted?.();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1">
        {/* ── Cột preset ── */}
        <aside className="bg-well flex w-[220px] shrink-0 flex-col border-r border-black/40">
          <div className="px-3 pt-3 pb-1.5 text-[11px] font-semibold text-neutral-500">
            Preset xuất
          </div>
          <div className="flex-1 overflow-y-auto px-1.5 pb-2">
            {BUILTIN_EXPORT_PRESETS.map((p) => (
              <PresetItem
                key={p.id}
                preset={p}
                active={activePresetId === p.id}
                onApply={() => applyPreset(p)}
              />
            ))}
            {userPresets.length > 0 && (
              <div className="mt-2 px-1.5 pb-1 text-[11px] font-semibold text-neutral-500">
                Của tôi
              </div>
            )}
            {userPresets.map((p) => (
              <PresetItem
                key={p.id}
                preset={p}
                active={activePresetId === p.id}
                onApply={() => applyPreset(p)}
                onDelete={() => deleteUserPreset(p.id)}
              />
            ))}
          </div>
          <div className="border-t border-neutral-800/70 p-2">
            {savingPreset ? (
              <form
                className="flex flex-col gap-1.5"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!presetName.trim()) return;
                  saveUserPreset(presetName.trim());
                  setPresetName("");
                  setSavingPreset(false);
                }}
              >
                <input
                  // biome-ignore lint/a11y/noAutofocus: người dùng vừa bấm "Lưu cấu hình" để gõ tên
                  autoFocus
                  value={presetName}
                  onChange={(e) => setPresetName(e.target.value)}
                  placeholder="Tên preset"
                  className="bg-well focus:border-lamp-600 rounded border border-neutral-700 px-2 py-1 text-[12.5px] text-neutral-200 outline-none"
                />
                <div className="flex justify-end gap-1.5">
                  <button
                    type="button"
                    onClick={() => setSavingPreset(false)}
                    className="px-2 py-0.5 text-[12px] text-neutral-400 hover:text-neutral-200"
                  >
                    Huỷ
                  </button>
                  <button
                    type="submit"
                    disabled={!presetName.trim()}
                    className="bg-lamp-400 hover:bg-lamp-300 rounded px-2.5 py-0.5 text-[12px] font-medium text-neutral-950 disabled:opacity-35"
                  >
                    Lưu
                  </button>
                </div>
              </form>
            ) : (
              <button
                type="button"
                onClick={() => setSavingPreset(true)}
                className="w-full rounded-md border border-dashed border-neutral-700 py-1.5 text-[12.5px] text-neutral-400 transition-colors hover:border-neutral-500 hover:text-neutral-200"
              >
                + Lưu cấu hình thành preset
              </button>
            )}
          </div>
        </aside>

        {/* ── Cột cấu hình ── */}
        <div className="flex min-w-0 flex-1 flex-col gap-0 overflow-y-auto">
          <Section title="Ảnh xuất">
            <Segmented<ExportScope>
              value={scope}
              onChange={setScope}
              options={[
                ...(context.currentPhotoId
                  ? [{ value: "current" as const, label: "Ảnh đang chỉnh", count: 1 }]
                  : []),
                { value: "pick", label: "Ảnh giữ", count: scopeIds.pick.length },
                { value: "rated", label: "Có sao", count: scopeIds.rated.length },
                ...(collections.length > 0
                  ? [
                      {
                        value: "collection" as const,
                        label: "Bộ sưu tập",
                        count: scopeIds.collection.length,
                      },
                    ]
                  : []),
                { value: "all", label: "Tất cả", count: scopeIds.all.length },
              ]}
            />
            {scope === "collection" && collectionId !== null ? (
              <select
                aria-label="Bộ sưu tập cần xuất"
                value={collectionId}
                onChange={(e) => setChosenCollection(Number(e.target.value))}
                className="bg-well mt-2 block w-60 rounded-md border border-neutral-700/70 px-2 py-1.5 text-[13px] text-neutral-200 outline-none"
              >
                {collections.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            ) : null}
          </Section>

          <Section title="Vị trí lưu">
            <div className="flex gap-2">
              <div
                className={`bg-well flex min-w-0 flex-1 items-center rounded-md border border-neutral-700/70 px-2.5 py-1.5 text-[13px] ${
                  settings.destDir ? "text-neutral-200" : "text-neutral-600"
                }`}
                title={settings.destDir}
              >
                <FolderIcon />
                <span className="ml-2 truncate">{settings.destDir || "Chưa chọn thư mục"}</span>
              </div>
              <button
                type="button"
                onClick={async () => {
                  const picked = await pickExportFolder();
                  if (picked) patch({ destDir: picked });
                }}
                className="shrink-0 rounded-md border border-neutral-700/70 bg-neutral-800 px-3 text-[13px] text-neutral-200 transition-colors hover:bg-neutral-700"
              >
                Chọn…
              </button>
            </div>
            <label className="mt-2 flex items-center gap-2 text-[13px] text-neutral-300">
              <input
                type="checkbox"
                checked={useSubfolder}
                onChange={(e) => setUseSubfolder(e.target.checked)}
              />
              Đặt vào thư mục con
              <input
                type="text"
                disabled={!useSubfolder}
                value={settings.subfolder}
                onChange={(e) => patch({ subfolder: e.target.value })}
                placeholder="vd: JPG-giao-khach"
                className="bg-well ml-1 min-w-0 flex-1 rounded border border-neutral-700/70 px-2 py-1 text-[13px] text-neutral-200 outline-none focus:border-neutral-500 disabled:opacity-40"
              />
            </label>
            <label className="mt-2 flex items-center gap-2 text-[13px] text-neutral-300">
              <input
                type="checkbox"
                checked={settings.byCeremony}
                onChange={(e) => patch({ byCeremony: e.target.checked })}
              />
              Chia thư mục theo phần lễ
            </label>
            {settings.byCeremony && targetIds.length > 0 ? (
              <CeremonyFolders folders={foldersQuery.data} error={foldersQuery.error} />
            ) : null}
          </Section>

          <Section title="Đặt tên file">
            <div className="flex gap-2">
              <select
                value={NAME_TEMPLATES.some((t) => t.value === template) ? template : "custom"}
                onChange={(e) => {
                  if (e.target.value !== "custom") patch({ nameTemplate: e.target.value });
                  else patch({ nameTemplate: "Album_{seq}" });
                }}
                className="bg-well w-[190px] shrink-0 rounded-md border border-neutral-700/70 px-2 py-1.5 text-[13px] text-neutral-200 outline-none"
              >
                {NAME_TEMPLATES.map((t) => (
                  <option key={t.value} value={t.value}>
                    {t.label}
                  </option>
                ))}
                <option value="custom">Tuỳ chỉnh…</option>
              </select>
              <input
                type="text"
                value={settings.nameTemplate}
                onChange={(e) => patch({ nameTemplate: e.target.value })}
                spellCheck={false}
                className={`bg-well min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-[13px] text-neutral-200 outline-none ${
                  nameInvalid ? "border-red-700" : "border-neutral-700/70 focus:border-neutral-500"
                }`}
              />
            </div>
            <div className="mt-1.5 flex items-center gap-1.5 text-[12px] text-neutral-500">
              Chèn:
              {(["{name}", "{seq}"] as const).map((tok) => (
                <button
                  key={tok}
                  type="button"
                  onClick={() => patch({ nameTemplate: `${settings.nameTemplate}${tok}` })}
                  className="rounded bg-neutral-800 px-1.5 py-px font-mono text-neutral-300 hover:bg-neutral-700"
                >
                  {tok}
                </button>
              ))}
              <span className="ml-auto truncate">
                Ví dụ: <span className="font-mono text-neutral-200">{sampleName}</span>
              </span>
            </div>
            <div className="mt-2.5 flex items-center gap-3">
              <span className="text-[13px] text-neutral-400">Khi trùng tên</span>
              <Segmented<ConflictPolicy>
                value={settings.conflict}
                onChange={(conflict) => patch({ conflict })}
                options={[
                  { value: "rename", label: "Tự đổi tên" },
                  { value: "skip", label: "Bỏ qua" },
                  { value: "overwrite", label: "Ghi đè" },
                ]}
              />
            </div>
          </Section>

          <Section title="Định dạng">
            <Segmented<ExportFormat["kind"]>
              value={settings.format}
              onChange={(format) => patch({ format })}
              options={[
                { value: "jpeg", label: "JPEG" },
                { value: "tiff16", label: "TIFF 16-bit" },
                { value: "original", label: "File gốc (RAW)" },
              ]}
            />
            {isOriginal && (
              <p className="mt-2 text-[12px] text-neutral-500">
                Chép nguyên file RAW của các ảnh trên, không áp màu, cắt hay làm mịn da. JPEG máy
                chụp kèm RAW không được chép theo.
              </p>
            )}
            {settings.format === "jpeg" ? (
              <div className="mt-3 flex items-center gap-3">
                <span className="w-[72px] text-[13px] text-neutral-400">Chất lượng</span>
                <input
                  type="range"
                  min={50}
                  max={100}
                  value={settings.quality}
                  onChange={(e) => patch({ quality: Number(e.target.value) })}
                  className="flex-1"
                />
                <span className="w-9 text-right text-[13px] text-neutral-200 tabular-nums">
                  {settings.quality}
                </span>
                <span className="w-24 text-[12px] text-neutral-500">
                  {settings.quality >= 95
                    ? "Tối đa"
                    : settings.quality >= 88
                      ? "Cao"
                      : settings.quality >= 75
                        ? "Vừa, file nhẹ"
                        : "Thấp"}
                </span>
              </div>
            ) : settings.format === "tiff16" ? (
              <p className="mt-2 text-[12px] text-neutral-500">
                Giữ trọn độ sâu màu cho in ấn hoặc chỉnh tiếp ở phần mềm khác. File lớn (~6 byte mỗi
                điểm ảnh).
              </p>
            ) : null}
            {!isOriginal && (
              <p className="mt-2 text-[12px] text-neutral-500">
                Không gian màu: sRGB (nhúng profile ICC)
              </p>
            )}
          </Section>

          {!isOriginal && (
            <>
              <Section title="Kích thước">
                <label className="flex items-center gap-2 text-[13px] text-neutral-300">
                  <input
                    type="checkbox"
                    checked={settings.resize}
                    onChange={(e) => patch({ resize: e.target.checked })}
                  />
                  Giới hạn cạnh dài
                  <input
                    type="number"
                    min={256}
                    max={20000}
                    step={1}
                    disabled={!settings.resize}
                    value={settings.longEdge}
                    onChange={(e) => {
                      const v = Math.round(Number(e.target.value));
                      if (Number.isFinite(v) && v > 0) patch({ longEdge: v });
                    }}
                    className="bg-well w-20 rounded border border-neutral-700/70 px-2 py-1 text-right text-[13px] text-neutral-200 tabular-nums outline-none focus:border-neutral-500 disabled:opacity-40"
                  />
                  <span className="text-neutral-500">px</span>
                </label>
                <div className="mt-2 flex gap-1.5 pl-6">
                  {LONG_EDGE_CHIPS.map((px) => (
                    <button
                      key={px}
                      type="button"
                      onClick={() => patch({ resize: true, longEdge: px })}
                      className={`rounded px-2 py-0.5 text-[12px] tabular-nums transition-colors ${
                        settings.resize && settings.longEdge === px
                          ? "bg-lamp-600/25 text-lamp-300"
                          : "bg-neutral-800 text-neutral-400 hover:bg-neutral-700 hover:text-neutral-200"
                      }`}
                    >
                      {px}
                    </button>
                  ))}
                </div>
                <p className="mt-2 text-[12px] text-neutral-500">
                  Không bao giờ phóng to: ảnh nhỏ hơn giới hạn giữ nguyên kích thước.
                </p>
              </Section>

              <Section title="Làm nét đầu ra">
                <Segmented<"off" | SharpenMedium>
                  value={settings.sharpen}
                  onChange={(sharpen) => patch({ sharpen })}
                  options={[
                    { value: "off", label: "Tắt" },
                    { value: "screen", label: "Màn hình" },
                    { value: "glossy", label: "Giấy bóng" },
                    { value: "matte", label: "Giấy mờ" },
                  ]}
                />
                {settings.sharpen !== "off" && (
                  <div className="mt-2.5 flex items-center gap-3">
                    <span className="w-[72px] text-[13px] text-neutral-400">Mức</span>
                    <Segmented<SharpenAmount>
                      value={settings.sharpenAmount}
                      onChange={(sharpenAmount) => patch({ sharpenAmount })}
                      options={[
                        { value: "low", label: "Nhẹ" },
                        { value: "standard", label: "Chuẩn" },
                        { value: "high", label: "Mạnh" },
                      ]}
                    />
                  </div>
                )}
                <p className="mt-2 text-[12px] text-neutral-500">
                  Bù độ mềm sau khi thu nhỏ và khi in. Áp lúc xuất theo kích thước file đích, không
                  hiện trong khung xem ở Develop.
                </p>
              </Section>

              <Section title="Thông tin ảnh">
                <label className="flex items-center gap-2 text-[13px] text-neutral-300">
                  <input
                    type="checkbox"
                    checked={settings.writeCameraInfo}
                    onChange={(e) => patch({ writeCameraInfo: e.target.checked })}
                  />
                  Ghi máy ảnh, ống kính, thông số và giờ chụp
                </label>
                <div className="mt-2.5 grid grid-cols-[72px_1fr] items-center gap-x-3 gap-y-2">
                  <span className="text-[13px] text-neutral-400">Tác giả</span>
                  <input
                    type="text"
                    value={settings.artist}
                    onChange={(e) => patch({ artist: e.target.value })}
                    placeholder="vd: Nguyễn Văn A"
                    className="bg-well min-w-0 rounded border border-neutral-700/70 px-2 py-1 text-[13px] text-neutral-200 outline-none focus:border-neutral-500"
                  />
                  <span className="text-[13px] text-neutral-400">Bản quyền</span>
                  <input
                    type="text"
                    value={settings.copyright}
                    onChange={(e) => patch({ copyright: e.target.value })}
                    placeholder="vd: © 2026 Tên studio"
                    className="bg-well min-w-0 rounded border border-neutral-700/70 px-2 py-1 text-[13px] text-neutral-200 outline-none focus:border-neutral-500"
                  />
                </div>
                <p className="mt-2 text-[12px] text-neutral-500">
                  Tác giả và bản quyền dùng chung cho mọi preset. Ghi vào EXIF và XMP (giữ đúng dấu
                  tiếng Việt).
                </p>
              </Section>
            </>
          )}
        </div>
      </div>

      {/* ── Chân: tóm tắt + nút ── */}
      <div className="bg-bar flex shrink-0 items-center gap-3 border-t border-black/50 px-4 py-3">
        <div className="min-w-0 flex-1 text-[12.5px]">
          {error || blocker ? (
            <span className={error ? "text-red-400" : "text-amber-400/90"}>{error ?? blocker}</span>
          ) : (
            <span className="text-neutral-400">
              <span className="text-neutral-100">{targetIds.length} ảnh</span> ·{" "}
              {describeOutput(settings)} → <span className="text-neutral-300">{destDir}</span>
            </span>
          )}
        </div>
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="rounded-md px-3.5 py-1.5 text-[13px] text-neutral-300 transition-colors hover:bg-neutral-800"
          >
            Huỷ
          </button>
        )}
        <button
          type="button"
          onClick={() => void handleStart()}
          disabled={Boolean(blocker) || submitting}
          className="bg-lamp-400 hover:bg-lamp-300 rounded-md px-5 py-1.5 text-[13px] font-medium text-neutral-950 transition-colors disabled:cursor-not-allowed disabled:opacity-35"
        >
          {submitting
            ? "Đang xếp hàng…"
            : targetIds.length > 0
              ? `Xuất ${targetIds.length} ảnh`
              : "Xuất"}
        </button>
      </div>
    </div>
  );
}

/** Một mục cấu hình có tiêu đề. */
function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="border-b border-neutral-800/70 px-5 py-4">
      <h3 className="mb-2.5 text-[12px] font-semibold text-neutral-500">{title}</h3>
      {children}
    </section>
  );
}

/** Một dòng preset trong cột trái. */
function PresetItem({
  preset,
  active,
  onApply,
  onDelete,
}: {
  preset: ExportPreset;
  active: boolean;
  onApply: () => void;
  onDelete?: () => void;
}) {
  return (
    <div
      className={`group/preset relative mb-0.5 rounded-md transition-colors ${
        active ? "bg-lamp-600/20" : "hover:bg-neutral-800/70"
      }`}
    >
      <button type="button" onClick={onApply} className="w-full px-2.5 py-1.5 text-left">
        <div className={`truncate text-[13px] ${active ? "text-lamp-200" : "text-neutral-200"}`}>
          {preset.name}
        </div>
        <div className="truncate text-[11px] text-neutral-500">{preset.hint}</div>
      </button>
      {onDelete && (
        <button
          type="button"
          title="Xoá preset"
          onClick={onDelete}
          className="absolute top-1.5 right-1.5 px-1 text-[11px] text-transparent group-hover/preset:text-neutral-500 group-hover/preset:hover:text-red-400"
        >
          ✕
        </button>
      )}
    </div>
  );
}

/** Biểu tượng thư mục nhỏ. */
function FolderIcon() {
  return (
    <svg
      className="h-3.5 w-3.5 shrink-0 text-neutral-500"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      aria-hidden="true"
    >
      <path d="M2 4.5h4l1.5 1.5H14v6.5H2z" />
    </svg>
  );
}
