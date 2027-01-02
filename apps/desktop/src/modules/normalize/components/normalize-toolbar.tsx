/**
 * @module modules/normalize/components/normalize-toolbar
 * Đầu trang màn Cảnh: số cảnh, cỡ ảnh, xem trước / sau khi cân, bỏ cân, cân lại. Hàng thứ hai chỉ hiện
 * khi có điều cần biết: đang đo, ảnh chưa được cân, ảnh chưa tìm khuôn mặt, ảnh lỗi.
 */
import { type ReactNode, useState } from "react";
import { useNavigate } from "react-router";
import { useKeyHints } from "@/core/hotkeys";
import { Button, Icon, Segmented, TileSizeSlider } from "@/core/ui";
import type { Balance } from "../hooks/use-balance";
import type { SceneActions } from "../hooks/use-normalize";
import { count, failedText, referenceText } from "../lib/labels";
import { SCENE_COMMANDS } from "../lib/shortcuts";
import { TILE_SIZE, useNormalizeStore } from "../store/normalize.store";
import type { NormalizeOverview } from "../types";
import { MeasureStatus } from "./measure-status";

/** Thuộc tính của {@link NormalizeToolbar}. */
export interface NormalizeToolbarProps {
  /** Kết quả cân hiện có. */
  overview: NormalizeOverview;
  /** Luồng đo rồi cân. */
  balance: Balance;
  /** Các thao tác trên kết quả. */
  actions: SceneActions;
}

/** Đầu trang của màn Cảnh. */
export function NormalizeToolbar({ overview, balance, actions }: NormalizeToolbarProps) {
  const { hint } = useKeyHints();
  const before = useNormalizeStore((s) => s.before);
  const toggleBefore = useNormalizeStore((s) => s.toggleBefore);
  const tileSize = useNormalizeStore((s) => s.tileSize);
  const setTileSize = useNormalizeStore((s) => s.setTileSize);
  const photos = overview.scenes.reduce((n, scene) => n + scene.count, 0);
  const working = balance.starting || balance.measuring || actions.busy;
  const failed = balance.progress?.failed ?? 0;
  /** Ảnh cân được mà chưa vào cảnh nào. */
  const waiting = Math.max(0, overview.unassigned - failed);

  return (
    <header className="shrink-0 border-b border-black/60">
      <div className="bg-panel flex min-h-13 flex-wrap items-center gap-x-3 gap-y-2 px-4 py-2">
        <h1 className="text-base font-semibold text-neutral-50">Cân theo cảnh</h1>
        <span className="text-[13px] text-neutral-400 tabular-nums">
          {count(overview.scenes.length)} cảnh, {count(photos)} ảnh
        </span>
        {actions.summary ? (
          <span role="status" className="flex items-center gap-1.5 text-[13px] text-neutral-300">
            <Icon name="check" className="h-4 w-4 text-emerald-400" />
            Vừa cân {count(actions.summary.photos)} ảnh
          </span>
        ) : null}
        {actions.referenceSummary ? (
          <span role="status" className="flex items-center gap-1.5 text-[13px] text-neutral-300">
            <Icon name="check" className="h-4 w-4 text-emerald-400" />
            {referenceText(actions.referenceSummary)}
          </span>
        ) : null}
        <div className="ml-auto flex flex-wrap items-center gap-3">
          <TileSizeSlider value={tileSize} {...TILE_SIZE} onChange={setTileSize} />
          <Segmented
            value={before ? "before" : "after"}
            onChange={toggleBefore}
            options={[
              {
                value: "before",
                label: "Trước",
                title: hint("Ảnh khi chưa cân", SCENE_COMMANDS.before),
              },
              {
                value: "after",
                label: "Sau",
                title: hint("Ảnh sau khi cân", SCENE_COMMANDS.before),
              },
            ]}
          />
          <div className="flex items-center gap-1.5">
            <ClearButton disabled={working} onClear={actions.clear} />
            <Button
              icon="scene"
              variant={waiting > 0 ? "primary" : "secondary"}
              title="Chia cảnh và tính lại mọi cảnh chưa khoá"
              disabled={working}
              onClick={() => void balance.start()}
            >
              {actions.running ? "Đang cân…" : "Cân lại"}
            </Button>
          </div>
        </div>
      </div>
      <Notices balance={balance} waiting={waiting} error={actions.error} />
    </header>
  );
}

/** Các điều cần biết, mỗi điều một dòng; không có gì thì không chiếm chỗ. */
function Notices({
  balance,
  waiting,
  error,
}: {
  balance: Balance;
  waiting: number;
  error: string | null;
}) {
  const navigate = useNavigate();
  const { progress, measuring } = balance;
  const problem = error ?? balance.error;
  const failed = progress ? failedText(progress) : null;
  const faceless = progress ? progress.total - progress.faces - progress.failed : 0;
  const notices: ReactNode[] = [];

  if (measuring) notices.push(<MeasureStatus key="measuring" balance={balance} />);
  else if (waiting > 0) {
    notices.push(
      <Notice key="waiting">
        {count(waiting)} ảnh mới nhập hoặc vừa bỏ cờ loại chưa được cân. Bấm Cân lại để đưa vào
        cảnh.
      </Notice>,
    );
  }
  if (faceless > 0) {
    notices.push(
      <Notice key="faces">
        {count(faceless)} ảnh chưa tìm khuôn mặt nên độ sáng và màu da kém chính xác. Phân tích AI ở
        Thư viện, xong thì Cân lại.
        <Button variant="ghost" onClick={() => void navigate("/library")}>
          Mở Thư viện
        </Button>
      </Notice>,
    );
  }
  if (failed) {
    notices.push(
      <p key="failed" title={failed} className="truncate text-red-300">
        {failed}
      </p>,
    );
  }
  if (problem) {
    notices.push(
      <p key="error" role="alert" className="text-red-300">
        {problem}
      </p>,
    );
  }

  if (notices.length === 0) return null;
  return (
    <div className="bg-bar flex flex-col gap-1.5 px-4 py-1.5 text-[13px] text-neutral-300">
      {notices.map((notice, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: dòng bọc không giữ state
        <div key={i} className="flex min-h-8 min-w-0 items-center">
          {notice}
        </div>
      ))}
    </div>
  );
}

/** Dòng nhắc có biểu tượng. */
function Notice({ children }: { children: ReactNode }) {
  return (
    <span className="flex items-center gap-2">
      <Icon name="info" className="h-4 w-4 text-neutral-400" />
      {children}
    </span>
  );
}

/** Nút "Bỏ cân" hỏi lại ngay tại chỗ, vì nó xoá cả phần đã chỉnh cho từng cảnh. */
function ClearButton({ disabled, onClear }: { disabled: boolean; onClear: () => void }) {
  const [asking, setAsking] = useState(false);
  if (!asking) {
    return (
      <Button
        variant="ghost"
        disabled={disabled}
        title="Đưa mọi ảnh về như trước khi cân"
        onClick={() => setAsking(true)}
      >
        Bỏ cân
      </Button>
    );
  }
  return (
    <span className="flex items-center gap-1.5 text-[13px] text-neutral-200">
      Xoá mọi cảnh? Chỉnh tay từng ảnh vẫn giữ.
      <Button
        variant="danger"
        disabled={disabled}
        onClick={() => {
          setAsking(false);
          onClear();
        }}
      >
        Xoá mọi cảnh
      </Button>
      <Button variant="ghost" onClick={() => setAsking(false)}>
        Huỷ
      </Button>
    </span>
  );
}
