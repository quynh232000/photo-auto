/**
 * @module modules/delivery/components/delivery-workspace
 * Component gốc của route `/delivery`: chọn bộ ảnh sắp giao, xem các mục đáng nghi, sửa hoặc đánh dấu "cố ý",
 * rồi xuất đúng bộ đó.
 */
import { type ReactNode, useState } from "react";
import { useNavigate } from "react-router";
import type { BackState } from "@/core/lib/back-target";
import { Button, EmptyState, Segmented } from "@/core/ui";
import { EditedPhotoProvider } from "@/modules/edited-photo";
import { PhotoTileProvider } from "@/modules/normalize";
import { addToCollection, removeFromCollection, setFlag } from "../api/delivery.api";
import {
  useCollections,
  useDeliveryActions,
  useOpenProject,
  useReport,
} from "../hooks/use-delivery";
import { basename, count, gaps } from "../lib/labels";
import { useDeliveryStore } from "../store/delivery.store";
import type { DeliveryPhoto, DeliveryReport, DeliveryTarget, Finding } from "../types";
import { FindingCard } from "./finding-card";

/** Thuộc tính của {@link DeliveryWorkspace}. */
export interface DeliveryWorkspaceProps {
  /** Xuất bộ ảnh đang soát. */
  onExport: (target: DeliveryTarget) => void;
}

/** Chỉnh màu mở từ đây thì `Esc` quay lại đây. */
const BACK_HERE: BackState = { from: { path: "/delivery", label: "Soát lỗi" } };

/** Các nhóm mục, theo thứ tự hiện. */
const SECTIONS: ReadonlyArray<{ kind: Finding["kind"]; title: string }> = [
  { kind: "tone", title: "Lệch sáng, lệch màu" },
  { kind: "duplicate", title: "Ảnh gần trùng" },
  { kind: "forgotten", title: "Khách chọn nhưng bị thiếu" },
];

/** Màn Soát lỗi trước khi giao. */
export function DeliveryWorkspace({ onExport }: DeliveryWorkspaceProps) {
  const navigate = useNavigate();
  const project = useOpenProject();
  if (project.isPending) return null;
  if (project.isError) {
    return <EmptyState title="Không kết nối được Rust core">{project.error.message}</EmptyState>;
  }
  if (!project.data) {
    return (
      <EmptyState
        icon="inspect"
        title="Chưa mở dự án nào"
        action={
          <Button variant="primary" onClick={() => void navigate("/library")}>
            Mở Thư viện
          </Button>
        }
      />
    );
  }
  const { root } = project.data;
  return <ProjectDelivery key={root} root={root} onExport={onExport} />;
}

/** Màn soát của một dự án. */
function ProjectDelivery({ root, onExport }: DeliveryWorkspaceProps & { root: string }) {
  const navigate = useNavigate();
  const chosen = useDeliveryStore((s) => s.target);
  const setTarget = useDeliveryStore((s) => s.setTarget);
  const collectionsQuery = useCollections();
  const collections = collectionsQuery.data ?? [];
  // Bộ sưu tập đang chọn có thể đã bị xoá, hoặc thuộc dự án mở trước đó.
  const gone =
    chosen.scope === "collection" &&
    collectionsQuery.isSuccess &&
    !collections.some((c) => c.id === chosen.collectionId);
  const target: DeliveryTarget = gone ? { scope: "pick" } : chosen;
  const report = useReport(root, target);
  const { ignore, restore, change } = useDeliveryActions();
  /** Thay đổi gần nhất trên bộ giao, để hoàn tác. */
  const [last, setLast] = useState<{ text: string; undo: () => Promise<unknown> } | null>(null);
  const busy = ignore.isPending || restore.isPending || change.isPending;
  const failed = ignore.error ?? restore.error ?? change.error;
  const newest = collections.at(-1);

  const apply = (text: string, run: () => Promise<unknown>, undo: () => Promise<unknown>) =>
    change.mutate(run, { onSuccess: () => setLast({ text, undo }) });
  const drop = (photo: DeliveryPhoto) => {
    const text = `Đã bỏ ${basename(photo.sourcePath)} khỏi bộ giao.`;
    if (target.scope === "collection") {
      const id = target.collectionId;
      apply(
        text,
        () => removeFromCollection(id, photo.id),
        () => addToCollection(id, photo.id),
      );
    } else {
      apply(
        text,
        () => setFlag(photo.id, "none"),
        () => setFlag(photo.id, photo.flag),
      );
    }
  };
  const add = (photo: DeliveryPhoto) =>
    apply(
      `Đã thêm ${basename(photo.sourcePath)} vào bộ giao.`,
      () => setFlag(photo.id, "pick"),
      () => setFlag(photo.id, photo.flag),
    );

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="bg-bar flex min-h-12 shrink-0 flex-wrap items-center gap-3 border-b border-black/50 px-4 py-2">
        <h1 className="text-[14px] font-medium text-neutral-100">Soát lỗi trước khi giao</h1>
        <Segmented<DeliveryTarget["scope"]>
          value={target.scope}
          onChange={(scope) => {
            setLast(null);
            if (scope !== "collection") setTarget({ scope });
            else if (newest) setTarget({ scope, collectionId: newest.id });
          }}
          options={[
            { value: "pick", label: "Ảnh giữ" },
            { value: "rated", label: "Có sao" },
            ...(newest ? [{ value: "collection" as const, label: "Bộ sưu tập" }] : []),
          ]}
        />
        {target.scope === "collection" ? (
          <select
            aria-label="Bộ sưu tập cần soát"
            value={target.collectionId}
            onChange={(e) => {
              setLast(null);
              setTarget({ scope: "collection", collectionId: Number(e.target.value) });
            }}
            className="bg-well rounded-md border border-neutral-700/70 px-2 py-1.5 text-[13px] text-neutral-200"
          >
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        ) : null}
        <div className="flex-1" />
        <Button
          disabled={!report.data?.checked}
          icon="export"
          variant="primary"
          onClick={() => onExport(target)}
        >
          Xuất bộ này
        </Button>
      </header>
      {last || failed ? (
        <div className="bg-panel flex shrink-0 items-center gap-3 px-4 py-1.5 text-[13px]">
          <span role="status" className={failed ? "text-red-300" : "text-neutral-300"}>
            {failed ? failed.message : last?.text}
          </span>
          {last && !failed ? (
            <Button
              variant="ghost"
              icon="undo"
              disabled={busy}
              onClick={() => change.mutate(last.undo, { onSuccess: () => setLast(null) })}
            >
              Hoàn tác
            </Button>
          ) : null}
        </div>
      ) : null}
      <div className="min-h-0 flex-1 overflow-auto px-4 py-4">
        {report.isPending ? (
          <EmptyState title="Đang soát bộ ảnh…" />
        ) : report.isError ? (
          <EmptyState
            icon="warning"
            title="Không soát được bộ ảnh"
            action={<Button onClick={() => void report.refetch()}>Thử lại</Button>}
          >
            {report.error.message}
          </EmptyState>
        ) : (
          <EditedPhotoProvider>
            <PhotoTileProvider>
              <Results
                report={report.data}
                restoring={busy}
                onRestore={() => restore.mutate()}
                renderCard={(finding, key) => (
                  <FindingCard
                    key={key}
                    finding={finding}
                    busy={busy}
                    onOpen={(id) => void navigate(`/develop/${id}`, { state: BACK_HERE })}
                    onIgnore={() => {
                      setLast(null);
                      ignore.mutate(finding);
                    }}
                    // Bộ "Có sao": bỏ ảnh nghĩa là xoá số sao, việc đó để người dùng tự làm ở Thư viện.
                    onDrop={target.scope === "rated" ? undefined : drop}
                    onAdd={target.scope === "pick" ? add : undefined}
                  />
                )}
              />
            </PhotoTileProvider>
          </EditedPhotoProvider>
        )}
      </div>
    </div>
  );
}

/** Tóm tắt rồi các mục theo nhóm. */
function Results({
  report,
  restoring,
  onRestore,
  renderCard,
}: {
  report: DeliveryReport;
  restoring: boolean;
  onRestore: () => void;
  renderCard: (finding: Finding, key: string) => ReactNode;
}) {
  if (report.checked === 0) {
    return (
      <EmptyState icon="inspect" title="Bộ này chưa có ảnh nào">
        Đánh dấu giữ, gắn sao hoặc lưu danh sách khách chọn ở Thư viện rồi quay lại đây.
      </EmptyState>
    );
  }
  const { findings, ignored } = report;
  const missing = gaps(report);
  return (
    <div className="mx-auto max-w-[1100px]">
      <p className="text-[15px] font-medium text-neutral-100">
        {findings.length === 0
          ? `Không thấy mục nào đáng nghi trong ${count(report.checked)} ảnh`
          : `${count(findings.length)} mục nên xem lại trong ${count(report.checked)} ảnh`}
      </p>
      {missing.map((text) => (
        <p key={text} className="mt-1 text-[13px] text-amber-400/90">
          {text}
        </p>
      ))}
      {ignored > 0 ? (
        <p className="mt-1 text-[13px] text-neutral-400">
          {count(ignored)} mục đã đánh dấu cố ý.
          <Button variant="ghost" className="ml-1" disabled={restoring} onClick={onRestore}>
            Báo lại tất cả
          </Button>
        </p>
      ) : null}
      {SECTIONS.map(({ kind, title }) => {
        const items = findings.filter((f) => f.kind === kind);
        return items.length > 0 ? (
          <section key={kind} className="mt-6">
            <h2 className="mb-2.5 text-[13px] font-semibold text-neutral-300">
              {title} <span className="text-neutral-500">{count(items.length)}</span>
            </h2>
            <ul className="flex flex-col gap-3">{items.map((f) => renderCard(f, keyOf(f)))}</ul>
          </section>
        ) : null;
      })}
    </div>
  );
}

/** Khoá ổn định của một mục trong danh sách. */
function keyOf(finding: Finding): string {
  switch (finding.kind) {
    case "tone":
      return String(finding.photo.photo.id);
    case "duplicate":
      return finding.photos.map((p) => p.id).join("-");
    case "forgotten":
      return String(finding.photo.id);
  }
}
