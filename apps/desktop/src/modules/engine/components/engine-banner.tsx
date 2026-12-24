/**
 * @module modules/engine/components/engine-banner
 * Dải nhắc dưới thanh công cụ khi dự án còn ảnh dùng nền màu cũ: mời chuyển cả dự án một lần. Không bao giờ tự
 * chuyển, vì ảnh đang chỉnh dở sẽ đổi màu mà người dùng không biết vì sao (02-domain, bất biến 5).
 */
import { type ReactNode, useEffect } from "react";
import { Button, Icon } from "@/core/ui";
import { useEngineStatus, useEngineUpgrade } from "../hooks/use-engine";
import { useEngineStore } from "../store/engine.store";

/** Thuộc tính của {@link EngineBanner}. */
export interface EngineBannerProps {
  /** Việc phải xong trước khi chuyển, vd. lưu chỉnh sửa đang chờ. Ném lỗi thì không chuyển. */
  before?: () => Promise<void>;
  /** Câu thêm riêng cho màn đang đặt dải nhắc. */
  children?: ReactNode;
}

const count = (n: number) => n.toLocaleString("vi-VN");

/** Dải nhắc chuyển nền màu; không chiếm chỗ khi không còn ảnh nào dùng nền cũ hoặc người dùng đã trả lời. */
export function EngineBanner({ before, children }: EngineBannerProps) {
  const status = useEngineStatus().data;
  const answeredRoot = useEngineStore((s) => s.answeredRoot);
  const dismiss = useEngineStore((s) => s.dismiss);
  const upgrade = useEngineUpgrade(before);

  if (upgrade.isSuccess) {
    return (
      <Strip tone="done" icon="check">
        <span className="flex-1">
          Đã chuyển {count(upgrade.data)} ảnh sang nền màu mới. Muốn lấy lại hình cũ của ảnh nào thì
          mở Lịch sử của ảnh đó.
        </span>
        <Button variant="ghost" onClick={upgrade.reset}>
          Đóng
        </Button>
      </Strip>
    );
  }
  // Đang chuyển thì tình trạng có thể đã được đọc lại thành 0 ảnh: giữ số lúc bấm.
  const photos = upgrade.isPending ? upgrade.variables.photos : (status?.outdated ?? 0);
  if (!status || photos === 0 || status.root === answeredRoot) return null;

  // Xong rồi thì không mời lại, kể cả khi người dùng cố ý đưa một ảnh về hình cũ.
  const start = () => upgrade.mutate({ photos }, { onSuccess: () => dismiss(status.root) });

  return (
    <Strip tone="invite" icon="info">
      <p className="min-w-0 flex-1 leading-5">
        <strong className="font-medium text-neutral-100">
          {count(photos)} ảnh còn dùng nền màu cũ, tối hơn JPEG của máy.
        </strong>{" "}
        Nền mới sáng đúng như máy hiện; ảnh đã cân hoặc đã chỉnh giữ nguyên độ sáng da. {children}
        {upgrade.error ? (
          <span role="alert" className="block text-red-300">
            Chưa chuyển được, mọi ảnh vẫn như cũ: {upgrade.error.message}
          </span>
        ) : null}
      </p>
      <Button variant="ghost" onClick={() => dismiss(status.root)}>
        Để sau
      </Button>
      <Button onClick={start}>Chuyển {count(photos)} ảnh</Button>
      {upgrade.isPending ? <Progress photos={photos} /> : null}
    </Strip>
  );
}

/** Khung dải nhắc. */
function Strip({
  tone,
  icon,
  children,
}: {
  tone: "invite" | "done";
  icon: "info" | "check";
  children: ReactNode;
}) {
  return (
    <div
      role="status"
      className={`flex shrink-0 items-center gap-3 border-b px-4 py-1.5 text-[13px] text-neutral-300 ${
        tone === "invite"
          ? "border-lamp-900/60 bg-lamp-950/40"
          : "border-emerald-900/60 bg-emerald-950/30"
      }`}
    >
      <Icon
        name={icon}
        className={`h-4 w-4 ${tone === "invite" ? "text-lamp-400" : "text-emerald-400"}`}
      />
      {children}
    </div>
  );
}

/** Tấm phủ trong lúc chuyển: chỉnh tiếp lúc này thì chỉnh sửa sẽ bị ghi đè, nên chặn cả chuột lẫn phím. */
function Progress({ photos }: { photos: number }) {
  useEffect(() => {
    const swallow = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60">
      <div
        role="alertdialog"
        aria-label="Đang chuyển nền màu"
        className="bg-bar flex items-center gap-3.5 rounded-xl px-6 py-5 shadow-[0_24px_80px_rgba(0,0,0,0.7)]"
      >
        <span className="border-t-lamp-500 h-5 w-5 animate-spin rounded-full border-2 border-neutral-700" />
        <span>
          <span className="block text-[14px] font-medium text-neutral-100">
            Đang chuyển {count(photos)} ảnh sang nền màu mới…
          </span>
          <span className="block text-[12.5px] text-neutral-400">
            Ảnh chưa đo thì phải mở file gốc, nên có thể mất vài phút.
          </span>
        </span>
      </div>
    </div>
  );
}
