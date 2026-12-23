/**
 * @module modules/normalize/components/normalize-welcome
 * Màn Cảnh khi dự án chưa được cân: nói rõ app sẽ làm gì, nhắc phân tích AI trước nếu chưa có, và nút
 * bắt đầu.
 */
import { useNavigate } from "react-router";
import { Button, EmptyState } from "@/core/ui";
import type { Balance } from "../hooks/use-balance";
import type { SceneActions } from "../hooks/use-normalize";
import { count, failedText } from "../lib/labels";
import { MeasureStatus } from "./measure-status";

/** Thuộc tính của {@link NormalizeWelcome}. */
export interface NormalizeWelcomeProps {
  /** Luồng đo rồi cân. */
  balance: Balance;
  /** Các thao tác trên kết quả. */
  actions: SceneActions;
}

/** Lời mời cân lần đầu. */
export function NormalizeWelcome({ balance, actions }: NormalizeWelcomeProps) {
  const navigate = useNavigate();
  const { progress, measuring, starting } = balance;
  const problem = actions.error ?? balance.error ?? (progress ? failedText(progress) : null);
  if (!progress) {
    return problem ? <EmptyState title="Không đọc được dự án">{problem}</EmptyState> : null;
  }

  const openLibrary = () => void navigate("/library");
  if (progress.total === 0) {
    return (
      <EmptyState
        icon="scene"
        title="Chưa có ảnh để cân"
        action={
          <Button variant="primary" onClick={openLibrary}>
            Mở Thư viện
          </Button>
        }
      >
        Nhập ảnh ở Thư viện trước. Ảnh gắn cờ Loại không được cân.
      </EmptyState>
    );
  }

  const noFaces = progress.faces === 0;
  const working = starting || actions.busy;
  const start = (
    <Button
      variant={noFaces ? "ghost" : "primary"}
      icon={noFaces ? undefined : "scene"}
      disabled={working}
      onClick={() => void balance.start()}
    >
      {actions.running
        ? "Đang cân…"
        : `${noFaces ? "Cân luôn" : "Cân"} ${count(progress.total)} ảnh`}
    </Button>
  );
  return (
    <EmptyState
      icon="scene"
      title="Cân sáng và màu cho cả buổi chụp"
      action={
        measuring ? (
          <MeasureStatus balance={balance} />
        ) : noFaces ? (
          <span className="flex items-center gap-2">
            <Button variant="primary" icon="sparkle" onClick={openLibrary}>
              Phân tích AI trước
            </Button>
            {start}
          </span>
        ) : (
          start
        )
      }
    >
      <p>
        App chia ảnh thành từng cảnh theo ánh sáng, rồi bù để da người sáng đều nhau và màu trắng
        không ngả vàng hay xanh. Chỉnh tay và preset của bạn giữ nguyên.
      </p>
      {noFaces && !measuring ? (
        <p className="mt-2 text-amber-200">
          Dự án chưa được Phân tích AI nên app chưa biết khuôn mặt ở đâu. Phân tích trước thì kết
          quả chính xác hơn nhiều.
        </p>
      ) : null}
      {problem ? (
        <p role="alert" className="mt-2 text-red-300">
          {problem}
        </p>
      ) : null}
    </EmptyState>
  );
}
