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
import {
  fetchPhotoIds,
  getOpenProject,
  pickExportFolder,
  startExportBatch,
} from "../api/export.api";
import { exportKeys } from "../api/export.keys";
import {
  BUILTIN_EXPORT_PRESETS,
  type ExportDialogContext,
  type ExportPreset,
  type ExportScope,
  resolveDestDir,
  SHARPEN_MEDIUM_LABELS,
  toExportProfile,
  useExportStore,
} from "../store/export.store";
import type { ConflictPolicy, SharpenAmount, SharpenMedium } from "../types";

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

  if (projectQuery.isPending) {
    return <div className="p-8 text-center text-[12px] text-neutral-500">Đang kiểm tra dự án…</div>;
  }
  if (!projectQuery.data) {
    return (
      <div className="p-8 text-center text-[12px] text-neutral-400">
        Chưa mở dự án nào. Hãy mở hoặc tạo dự án ở <strong>Thư viện</strong> trước khi xuất ảnh.
      </div>
    );
  }

  const scopeIds: Record<ExportScope, number[]> = {
    current: context.currentPhotoId ? [context.currentPhotoId] : [],
    pick: pickQuery.data ?? [],
    rated: ratedQuery.data ?? [],
    all: allQuery.data ?? [],
  };
  const targetIds = scopeIds[scope];
  const destDir = resolveDestDir({
    ...settings,
    subfolder: useSubfolder ? settings.subfolder : "",
  });

  const sampleStem = stem(context.currentFileName ?? "IMG_0001.ARW");
  const ext = settings.format === "jpeg" ? "jpg" : "tif";
  const template = settings.nameTemplate.trim() || "{name}";
  const sampleName = `${template.replaceAll("{name}", sampleStem).replaceAll("{seq}", "0001")}.${ext}`;
  const nameInvalid = INVALID_NAME_CHARS.test(
    template.replaceAll("{name}", "").replaceAll("{seq}", ""),
  );

  const blocker =
    targetIds.length === 0
      ? scope === "pick"
        ? "Chưa có ảnh nào được gắn cờ Pick."
        : scope === "rated"
          ? "Chưa có ảnh nào được gắn sao."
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
      await startExportBatch(targetIds, destDir, toExportProfile(settings));
      await qc.invalidateQueries({ queryKey: exportKeys.batches() });
      onStarted?.();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSubmitting(false);
    }
  };

  const formatLabel = settings.format === "jpeg" ? `JPEG ${settings.quality}%` : "TIFF 16-bit";
  const sizeLabel = settings.resize ? `cạnh dài ${settings.longEdge} px` : "kích thước gốc";
  const sharpenLabel =
    settings.sharpen === "off" ? "" : ` · làm nét ${SHARPEN_MEDIUM_LABELS[settings.sharpen]}`;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1">
        {/* ── Cột preset ── */}
        <aside className="flex w-[220px] shrink-0 flex-col border-r border-black/40 bg-[#18181b]">
          <div className="px-3 pt-3 pb-1.5 text-[10px] font-semibold tracking-wider text-neutral-500 uppercase">
            Preset xuất
          </div>
          <div className="flex-1 scrollbar-thin overflow-y-auto px-1.5 pb-2">
            {BUILTIN_EXPORT_PRESETS.map((p) => (
              <PresetItem
                key={p.id}
                preset={p}
                active={activePresetId === p.id}
                onApply={() => applyPreset(p)}
              />
            ))}
            {userPresets.length > 0 && (
              <div className="mt-2 px-1.5 pb-1 text-[10px] font-semibold tracking-wider text-neutral-500 uppercase">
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
                  className="rounded border border-neutral-700 bg-[#0f0f12] px-2 py-1 text-[11px] text-neutral-200 outline-none focus:border-sky-600"
                />
                <div className="flex justify-end gap-1.5">
                  <button
                    type="button"
                    onClick={() => setSavingPreset(false)}
                    className="px-2 py-0.5 text-[10.5px] text-neutral-400 hover:text-neutral-200"
                  >
                    Huỷ
                  </button>
                  <button
                    type="submit"
                    disabled={!presetName.trim()}
                    className="rounded bg-sky-600 px-2.5 py-0.5 text-[10.5px] font-medium text-white hover:bg-sky-500 disabled:opacity-35"
                  >
                    Lưu
                  </button>
                </div>
              </form>
            ) : (
              <button
                type="button"
                onClick={() => setSavingPreset(true)}
                className="w-full rounded-md border border-dashed border-neutral-700 py-1.5 text-[11px] text-neutral-400 transition-colors hover:border-neutral-500 hover:text-neutral-200"
              >
                + Lưu cấu hình thành preset
              </button>
            )}
          </div>
        </aside>

        {/* ── Cột cấu hình ── */}
        <div className="flex min-w-0 flex-1 scrollbar-thin flex-col gap-0 overflow-y-auto">
          <Section title="Ảnh xuất">
            <Segmented<ExportScope>
              value={scope}
              onChange={setScope}
              options={[
                ...(context.currentPhotoId
                  ? [{ value: "current" as const, label: "Ảnh đang chỉnh", count: 1 }]
                  : []),
                { value: "pick", label: "Đã Pick", count: scopeIds.pick.length },
                { value: "rated", label: "Có sao", count: scopeIds.rated.length },
                { value: "all", label: "Tất cả", count: scopeIds.all.length },
              ]}
            />
          </Section>

          <Section title="Vị trí lưu">
            <div className="flex gap-2">
              <div
                className={`flex min-w-0 flex-1 items-center rounded-md border border-neutral-700/70 bg-[#121215] px-2.5 py-1.5 text-[11.5px] ${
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
                className="shrink-0 rounded-md border border-neutral-700/70 bg-neutral-800 px-3 text-[11.5px] text-neutral-200 transition-colors hover:bg-neutral-700"
              >
                Chọn…
              </button>
            </div>
            <label className="mt-2 flex items-center gap-2 text-[11.5px] text-neutral-300">
              <input
                type="checkbox"
                checked={useSubfolder}
                onChange={(e) => setUseSubfolder(e.target.checked)}
                className="accent-sky-500"
              />
              Đặt vào thư mục con
              <input
                type="text"
                disabled={!useSubfolder}
                value={settings.subfolder}
                onChange={(e) => patch({ subfolder: e.target.value })}
                placeholder="vd: JPG-giao-khach"
                className="ml-1 min-w-0 flex-1 rounded border border-neutral-700/70 bg-[#121215] px-2 py-1 text-[11.5px] text-neutral-200 outline-none focus:border-neutral-500 disabled:opacity-40"
              />
            </label>
          </Section>

          <Section title="Đặt tên file">
            <div className="flex gap-2">
              <select
                value={NAME_TEMPLATES.some((t) => t.value === template) ? template : "custom"}
                onChange={(e) => {
                  if (e.target.value !== "custom") patch({ nameTemplate: e.target.value });
                  else patch({ nameTemplate: "Album_{seq}" });
                }}
                className="w-[190px] shrink-0 rounded-md border border-neutral-700/70 bg-[#121215] px-2 py-1.5 text-[11.5px] text-neutral-200 outline-none"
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
                className={`min-w-0 flex-1 rounded-md border bg-[#121215] px-2.5 py-1.5 font-mono text-[11.5px] text-neutral-200 outline-none ${
                  nameInvalid ? "border-red-700" : "border-neutral-700/70 focus:border-neutral-500"
                }`}
              />
            </div>
            <div className="mt-1.5 flex items-center gap-1.5 text-[10.5px] text-neutral-500">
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
              <span className="text-[11.5px] text-neutral-400">Khi trùng tên</span>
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
            <Segmented<"jpeg" | "tiff16">
              value={settings.format}
              onChange={(format) => patch({ format })}
              options={[
                { value: "jpeg", label: "JPEG" },
                { value: "tiff16", label: "TIFF 16-bit" },
              ]}
            />
            {settings.format === "jpeg" ? (
              <div className="mt-3 flex items-center gap-3">
                <span className="w-[72px] text-[11.5px] text-neutral-400">Chất lượng</span>
                <input
                  type="range"
                  min={50}
                  max={100}
                  value={settings.quality}
                  onChange={(e) => patch({ quality: Number(e.target.value) })}
                  className="flex-1 accent-sky-500"
                />
                <span className="w-9 text-right font-mono text-[11.5px] text-neutral-200">
                  {settings.quality}
                </span>
                <span className="w-24 text-[10.5px] text-neutral-500">
                  {settings.quality >= 95
                    ? "Tối đa"
                    : settings.quality >= 88
                      ? "Cao"
                      : settings.quality >= 75
                        ? "Vừa, file nhẹ"
                        : "Thấp"}
                </span>
              </div>
            ) : (
              <p className="mt-2 text-[10.5px] text-neutral-500">
                Giữ trọn độ sâu màu cho in ấn hoặc chỉnh tiếp ở phần mềm khác. File lớn (~6 byte mỗi
                điểm ảnh).
              </p>
            )}
            <p className="mt-2 text-[10.5px] text-neutral-500">
              Không gian màu: sRGB (nhúng profile ICC)
            </p>
          </Section>

          <Section title="Kích thước">
            <label className="flex items-center gap-2 text-[11.5px] text-neutral-300">
              <input
                type="checkbox"
                checked={settings.resize}
                onChange={(e) => patch({ resize: e.target.checked })}
                className="accent-sky-500"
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
                className="w-20 rounded border border-neutral-700/70 bg-[#121215] px-2 py-1 text-right font-mono text-[11.5px] text-neutral-200 outline-none focus:border-neutral-500 disabled:opacity-40"
              />
              <span className="text-neutral-500">px</span>
            </label>
            <div className="mt-2 flex gap-1.5 pl-6">
              {LONG_EDGE_CHIPS.map((px) => (
                <button
                  key={px}
                  type="button"
                  onClick={() => patch({ resize: true, longEdge: px })}
                  className={`rounded px-2 py-0.5 font-mono text-[10.5px] transition-colors ${
                    settings.resize && settings.longEdge === px
                      ? "bg-sky-600/25 text-sky-300"
                      : "bg-neutral-800 text-neutral-400 hover:bg-neutral-700 hover:text-neutral-200"
                  }`}
                >
                  {px}
                </button>
              ))}
            </div>
            <p className="mt-2 text-[10.5px] text-neutral-500">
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
                <span className="w-[72px] text-[11.5px] text-neutral-400">Mức</span>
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
            <p className="mt-2 text-[10.5px] text-neutral-500">
              Bù độ mềm sau khi thu nhỏ và khi in. Áp lúc xuất theo kích thước file đích, không hiện
              trong khung xem ở Develop.
            </p>
          </Section>

          <Section title="Thông tin ảnh">
            <label className="flex items-center gap-2 text-[11.5px] text-neutral-300">
              <input
                type="checkbox"
                checked={settings.writeCameraInfo}
                onChange={(e) => patch({ writeCameraInfo: e.target.checked })}
                className="accent-sky-500"
              />
              Ghi máy ảnh, ống kính, thông số và giờ chụp
            </label>
            <div className="mt-2.5 grid grid-cols-[72px_1fr] items-center gap-x-3 gap-y-2">
              <span className="text-[11.5px] text-neutral-400">Tác giả</span>
              <input
                type="text"
                value={settings.artist}
                onChange={(e) => patch({ artist: e.target.value })}
                placeholder="vd: Nguyễn Văn A"
                className="min-w-0 rounded border border-neutral-700/70 bg-[#121215] px-2 py-1 text-[11.5px] text-neutral-200 outline-none focus:border-neutral-500"
              />
              <span className="text-[11.5px] text-neutral-400">Bản quyền</span>
              <input
                type="text"
                value={settings.copyright}
                onChange={(e) => patch({ copyright: e.target.value })}
                placeholder="vd: © 2026 Tên studio"
                className="min-w-0 rounded border border-neutral-700/70 bg-[#121215] px-2 py-1 text-[11.5px] text-neutral-200 outline-none focus:border-neutral-500"
              />
            </div>
            <p className="mt-2 text-[10.5px] text-neutral-500">
              Tác giả và bản quyền dùng chung cho mọi preset. Ghi vào EXIF và XMP (giữ đúng dấu
              tiếng Việt).
            </p>
          </Section>
        </div>
      </div>

      {/* ── Chân: tóm tắt + nút ── */}
      <div className="flex shrink-0 items-center gap-3 border-t border-black/50 bg-[#202024] px-4 py-3">
        <div className="min-w-0 flex-1 text-[11px]">
          {error || blocker ? (
            <span className={error ? "text-red-400" : "text-amber-400/90"}>{error ?? blocker}</span>
          ) : (
            <span className="text-neutral-400">
              <span className="text-neutral-100">{targetIds.length} ảnh</span> · {formatLabel} ·{" "}
              {sizeLabel}
              {sharpenLabel} → <span className="text-neutral-300">{destDir}</span>
            </span>
          )}
        </div>
        {onCancel && (
          <button
            type="button"
            onClick={onCancel}
            className="rounded-md px-3.5 py-1.5 text-[12px] text-neutral-300 transition-colors hover:bg-neutral-800"
          >
            Huỷ
          </button>
        )}
        <button
          type="button"
          onClick={() => void handleStart()}
          disabled={Boolean(blocker) || submitting}
          className="rounded-md bg-sky-600 px-5 py-1.5 text-[12px] font-medium text-white transition-colors hover:bg-sky-500 disabled:cursor-not-allowed disabled:opacity-35"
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
      <h3 className="mb-2.5 text-[10.5px] font-semibold tracking-wider text-neutral-500 uppercase">
        {title}
      </h3>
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
        active ? "bg-sky-600/20" : "hover:bg-neutral-800/70"
      }`}
    >
      <button type="button" onClick={onApply} className="w-full px-2.5 py-1.5 text-left">
        <div className={`truncate text-[11.5px] ${active ? "text-sky-200" : "text-neutral-200"}`}>
          {preset.name}
        </div>
        <div className="truncate text-[10px] text-neutral-500">{preset.hint}</div>
      </button>
      {onDelete && (
        <button
          type="button"
          title="Xoá preset"
          onClick={onDelete}
          className="absolute top-1.5 right-1.5 px-1 text-[10px] text-transparent group-hover/preset:text-neutral-500 group-hover/preset:hover:text-red-400"
        >
          ✕
        </button>
      )}
    </div>
  );
}

/** Nhóm nút chọn một (segmented control), tuỳ chọn có số đếm. */
function Segmented<T extends string>({
  value,
  onChange,
  options,
}: {
  value: T;
  onChange: (value: T) => void;
  options: ReadonlyArray<{ value: T; label: string; count?: number }>;
}) {
  return (
    <div className="inline-flex rounded-md bg-[#121215] p-0.5">
      {options.map((opt) => (
        <button
          key={opt.value}
          type="button"
          onClick={() => onChange(opt.value)}
          className={`rounded-[5px] px-3 py-1 text-[11.5px] transition-colors ${
            value === opt.value
              ? "bg-neutral-700/90 text-neutral-50"
              : "text-neutral-400 hover:text-neutral-200"
          }`}
        >
          {opt.label}
          {opt.count !== undefined && (
            <span
              className={`ml-1.5 font-mono text-[10px] ${
                value === opt.value ? "text-neutral-300" : "text-neutral-600"
              }`}
            >
              {opt.count}
            </span>
          )}
        </button>
      ))}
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
