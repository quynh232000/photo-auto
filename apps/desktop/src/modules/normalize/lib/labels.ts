/**
 * @module modules/normalize/lib/labels
 * Chữ và số hiển thị của màn Cảnh: lý do cần duyệt, khoảng giờ chụp, EV, độ ấm.
 */
import type {
  CeremonyCount,
  MeasureProgress,
  ReferenceSummary,
  SceneIssue,
  SceneView,
} from "../types";

/** Độ tin dưới mức này thì cảnh nên được xem lại bằng mắt (khớp `SceneView.confidence` ở Rust). */
const REVIEW_BELOW = 0.5;

/** Giải thích từng lý do cho người duyệt. */
export const ISSUE_TEXT: Readonly<Record<SceneIssue, string>> = {
  no_faces: "Không có khuôn mặt để đối chiếu, nên độ sáng và màu chỉ đoán từ khung hình.",
  few_faces: "Chỉ một ảnh trong cảnh có khuôn mặt rõ.",
  no_neutral:
    "Không thấy mặt người hay vùng xám để đoán màu ánh sáng, nên gần như giữ cân bằng trắng lúc chụp.",
  light_conflict:
    "Màu da và màu của nền cho hai đáp án khác nhau về ánh sáng. Xem lại độ ấm của cảnh.",
  uneven_exposure: "Các ảnh trong cảnh cần bù sáng chênh nhau nhiều.",
  mixed_light: "Màu ánh sáng đổi giữa các ảnh, có thể do lẫn nhiều loại đèn.",
  out_of_range: "Ảnh cần bù nhiều hơn mức app cho phép, nên kết quả có thể chưa đủ.",
};

/** Cảnh cần người duyệt xem lại: độ tin thấp và chưa khoá. */
export function needsReview(scene: Pick<SceneView, "confidence" | "locked">): boolean {
  return !scene.locked && scene.confidence < REVIEW_BELOW;
}

/** Giờ:phút theo giờ máy tính, từ Unix giây. */
function clock(seconds: number): string {
  const d = new Date(seconds * 1000);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Khoảng giờ chụp của cảnh, vd. `08:12 – 08:31`. */
export function timeRange({ start, end }: Pick<SceneView, "start" | "end">): string {
  if (start === null) return "Không rõ giờ chụp";
  const from = clock(start);
  const to = clock(end ?? start);
  return from === to ? from : `${from} – ${to}`;
}

/** Số có dấu với số chữ số thập phân cho trước, vd. `+0.35`, `0`, `-1.20`. */
export function signed(value: number, digits = 0): string {
  const text = value.toFixed(digits);
  if (Number(text) === 0) return (0).toFixed(digits);
  return value > 0 ? `+${text}` : text;
}

/** Tên file từ đường dẫn. */
export function basename(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Số đếm theo cách viết tiếng Việt. */
export function count(n: number): string {
  return n.toLocaleString("vi-VN");
}

/** Câu báo sau khi chọn ảnh màu da chuẩn. */
export function referenceText({ scenes, locked }: ReferenceSummary): string {
  const done = `Đã cân ${count(scenes)} cảnh theo màu da chuẩn`;
  return locked > 0 ? `${done}, ${count(locked)} cảnh đã khoá giữ nguyên` : done;
}

/** Câu báo số ảnh không đo được kèm một lỗi làm ví dụ; `null` khi không có ảnh nào lỗi. */
export function failedText({ failed, error }: Pick<MeasureProgress, "failed" | "error">) {
  return failed > 0 ? `${count(failed)} ảnh không đo được: ${error ?? "không rõ lý do"}` : null;
}

/** Các phần lễ gộp theo nhóm, nhóm xếp theo phần đầu tiên của nó. */
export function ceremonyGroups(
  items: ReadonlyArray<CeremonyCount>,
): { group: string; items: CeremonyCount[] }[] {
  const groups = new Map<string, CeremonyCount[]>();
  for (const c of items) groups.set(c.group, [...(groups.get(c.group) ?? []), c]);
  return [...groups].map(([group, members]) => ({ group, items: members }));
}
