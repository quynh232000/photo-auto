/**
 * @module modules/develop/lib/shortcuts
 * Mô tả phím tắt của màn Chỉnh màu và công cụ Cắt cho bảng phím tắt. Xử lý phím nằm ở
 * `components/develop-workspace`, `components/develop-canvas`, `hooks/use-crop-keys` và `core/ui/slider-row`.
 */
import type { ShortcutScreen } from "@/core/lib/shortcuts";

/** Phím tắt của màn Chỉnh màu. */
export const DEVELOP_SHORTCUTS: ShortcutScreen = {
  id: "develop",
  title: "Chỉnh màu",
  groups: [
    {
      title: "Chỉnh sửa",
      items: [
        { keys: [["Ctrl", "Z"]], label: "Hoàn tác" },
        {
          keys: [
            ["Ctrl", "Y"],
            ["Ctrl", "Shift", "Z"],
          ],
          label: "Làm lại",
        },
        { keys: [["Ctrl", "Shift", "C"]], label: "Sao chép chỉnh sửa" },
        { keys: [["Ctrl", "Shift", "V"]], label: "Dán chỉnh sửa" },
        { keys: [["Ctrl", "Shift", "R"]], label: "Đặt lại tất cả" },
        { keys: [["R"]], label: "Mở công cụ Cắt và xoay" },
        { keys: [["Ctrl", "Shift", "E"]], label: "Xuất ảnh" },
      ],
    },
    {
      title: "Thanh trượt",
      items: [
        { keys: [["nhấp vào số"]], label: "Gõ giá trị" },
        { keys: [["Tab"]], label: "Nhận số, sang thanh kế tiếp" },
        { keys: [["↑"], ["↓"]], label: "Tăng, giảm một bước (giữ Shift: mười bước)" },
        { keys: [["nhấp đúp"]], label: "Đặt lại về mặc định" },
      ],
    },
    {
      title: "Xem",
      items: [
        { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau" },
        { keys: [["\\"]], label: "Xem ảnh trước khi chỉnh" },
        { keys: [["Y"]], label: "Thanh quét so sánh trước và sau" },
        { keys: [["Z"]], label: "Vừa khung hoặc 100%" },
        { keys: [["Ctrl", "lăn chuột"]], label: "Phóng to quanh con trỏ" },
        { keys: [["Tab"]], label: "Ẩn hoặc hiện hai bảng bên" },
        { keys: [["F6"]], label: "Dải ảnh dưới" },
        { keys: [["F7"]], label: "Bảng trái" },
        { keys: [["F8"]], label: "Bảng phải" },
        { keys: [["Esc"]], label: "Về màn trước" },
      ],
    },
  ],
};

/** Phím tắt khi đang mở công cụ Cắt. */
export const CROP_SHORTCUTS: ShortcutScreen = {
  id: "crop",
  title: "Cắt và xoay",
  groups: [
    {
      title: "Khung cắt",
      items: [
        { keys: [["←"], ["→"], ["↑"], ["↓"]], label: "Dịch khung 1 điểm ảnh" },
        { keys: [["Shift", "←"]], label: "Dịch 10 điểm ảnh (với mọi mũi tên)" },
        { keys: [["X"]], label: "Đổi khung dọc, ngang" },
        { keys: [["O"]], label: "Đổi lưới hướng dẫn" },
        { keys: [["Shift", "kéo góc"]], label: "Giữ tỉ lệ khung" },
        { keys: [["Alt", "kéo góc"]], label: "Đối xứng quanh tâm" },
      ],
    },
    {
      title: "Kết thúc",
      items: [
        { keys: [["Enter"], ["R"]], label: "Xong" },
        { keys: [["Esc"]], label: "Huỷ, về khung cũ" },
      ],
    },
  ],
};
