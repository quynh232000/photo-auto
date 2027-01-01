/**
 * @module modules/library/components/client-codes-panel
 * Tab "Theo mã" của hộp thoại tìm ảnh khách chọn: dán tin nhắn chứa mã ảnh, xem mã nào tìm thấy, mã nào cần chọn
 * tay (hai máy trùng số, tên gần giống) và mã nào không có.
 */
import { useEffect, useRef } from "react";
import { Button } from "@/core/ui";
import type { CodeMatch, CodeReport, MatchStatus, Photo } from "../types";
import { Group, Thumbs } from "./match-results";

/** Thuộc tính của {@link ClientCodesPanel}. */
export interface ClientCodesPanelProps {
  /** Nội dung đang dán. */
  text: string;
  /** Người dùng sửa nội dung. */
  onText: (text: string) => void;
  /** Bấm tìm. */
  onSearch: () => void;
  /** Đang tìm. */
  pending: boolean;
  /** Lỗi lần tìm gần nhất. */
  error: Error | null;
  /** Kết quả của đúng nội dung đang hiện. */
  report: CodeReport | undefined;
  /** Id các ảnh đang chọn. */
  picked: ReadonlySet<number>;
  /** Chọn hoặc bỏ chọn một ảnh. */
  onToggle: (id: number) => void;
}

const count = (n: number) => n.toLocaleString("vi-VN");

/** Ô dán mã và kết quả. */
export function ClientCodesPanel({
  text,
  onText,
  onSearch,
  pending,
  error,
  report,
  picked,
  onToggle,
}: ClientCodesPanelProps) {
  const input = useRef<HTMLTextAreaElement>(null);
  useEffect(() => input.current?.focus(), []);

  const withStatus = (status: MatchStatus) =>
    report?.matches.filter((m) => m.status === status) ?? [];
  const found = withStatus("found");
  const review = withStatus("review");
  const missing = withStatus("missing");

  return (
    <>
      <div className="flex w-[260px] shrink-0 flex-col gap-2">
        <textarea
          ref={input}
          value={text}
          spellCheck={false}
          aria-label="Danh sách mã ảnh"
          placeholder={"Dán tin nhắn của khách, vd:\n0123, 456, DSC_0789\n120-125"}
          onChange={(e) => onText(e.target.value)}
          className="bg-well min-h-0 flex-1 resize-none rounded-md border border-neutral-700/70 p-2.5 text-[13px] text-neutral-100 outline-none focus:border-neutral-500"
        />
        <Button
          variant={report ? "secondary" : "primary"}
          disabled={text.trim() === "" || pending}
          onClick={onSearch}
        >
          {pending ? "Đang tìm…" : "Tìm ảnh"}
        </Button>
      </div>

      <div className="min-h-0 min-w-0 flex-1 overflow-y-auto pr-1 text-[13px]">
        {error ? (
          <p role="alert" className="text-red-300">
            Chưa tìm được: {error.message}
          </p>
        ) : !report ? (
          <p className="text-neutral-500">
            App so theo tên file: số có hay không có số 0 ở đầu đều được, và hiểu cả khoảng số như
            120-125.
          </p>
        ) : report.matches.length === 0 ? (
          <p className="text-amber-300">Không thấy mã ảnh nào trong nội dung vừa dán.</p>
        ) : (
          <div className="flex flex-col gap-5">
            {missing.length > 0 ? (
              <Group
                title={`Không thấy (${count(missing.length)})`}
                tone="text-red-300"
                hint="Hỏi lại khách, hoặc kiểm tra đã nhập đủ thư mục ảnh chưa."
              >
                <p className="[overflow-wrap:anywhere] text-neutral-200 select-text">
                  {missing.map((m) => m.code).join(", ")}
                </p>
              </Group>
            ) : null}
            {review.length > 0 ? (
              <Group
                title={`Cần chọn (${count(review.length)})`}
                tone="text-amber-300"
                hint="Nhiều ảnh trùng số, hoặc tên chỉ gần giống. Bấm vào ảnh đúng."
              >
                <div className="flex flex-col gap-3">
                  {review.map((m) => (
                    <div key={m.code}>
                      <p className="mb-1 text-neutral-200">Khách ghi: {m.code}</p>
                      <Thumbs photos={m.photos} picked={picked} onToggle={onToggle} />
                    </div>
                  ))}
                </div>
              </Group>
            ) : null}
            {found.length > 0 ? (
              <Group
                title={`Đã thấy (${count(found.length)} mã)`}
                tone="text-emerald-300"
                hint={rangeNote(found)}
              >
                <Thumbs photos={uniquePhotos(found)} picked={picked} onToggle={onToggle} />
              </Group>
            ) : null}
            {report.ignored.length > 0 ? (
              <p className="text-[12px] [overflow-wrap:anywhere] text-neutral-500">
                Bỏ qua chữ không phải mã: {report.ignored.join(" ")}
              </p>
            ) : null}
          </div>
        )}
      </div>
    </>
  );
}

/** Các ảnh khác nhau của nhiều mã (một ảnh có thể khớp cả mã lẻ lẫn khoảng số). */
function uniquePhotos(matches: CodeMatch[]): Photo[] {
  return [...new Map(matches.flatMap((m) => m.photos).map((p) => [p.id, p])).values()];
}

/** Nói rõ khoảng số nào thiếu ảnh, vì các số còn lại trong khoảng không được báo "không thấy". */
function rangeNote(found: CodeMatch[]): string | undefined {
  const partial = found.filter((m) => m.photos.length < m.expected);
  if (partial.length === 0) return undefined;
  const parts = partial.map((m) => `${m.code} có ${m.photos.length}/${m.expected} ảnh`);
  return `Khoảng số thiếu ảnh: ${parts.join("; ")}.`;
}
