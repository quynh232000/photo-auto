/**
 * @module modules/develop/lib/shortcuts
 * Mô tả phím tắt của màn Chỉnh màu và các công cụ Cắt, Xoá vật thể, Bóp eo, Chỉnh từng vùng cho bảng phím tắt. Xử lý phím nằm ở
 * `components/develop-workspace`, `components/develop-canvas`, `hooks/use-crop-keys`, `hooks/use-retouch-keys` và
 * `core/ui/slider-row`.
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
        { keys: [["A"]], label: "Tự động chỉnh sáng" },
        { keys: [["I"]], label: "Hút màu trắng để cân bằng trắng" },
        { keys: [["R"]], label: "Mở công cụ Cắt và xoay" },
        { keys: [["Q"]], label: "Mở công cụ Xoá vật thể" },
        { keys: [["W"]], label: "Mở công cụ Bóp eo" },
        { keys: [["M"]], label: "Mở công cụ Chỉnh từng vùng" },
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
        { keys: [["Esc"]], label: "Thôi chỉnh da từng người, hoặc về màn trước" },
      ],
    },
  ],
};

/** Phím tắt khi đang mở công cụ Xoá vật thể. */
export const RETOUCH_SHORTCUTS: ShortcutScreen = {
  id: "retouch",
  title: "Xoá vật thể",
  groups: [
    {
      title: "Cọ",
      items: [
        { keys: [["["], ["]"]], label: "Cọ nhỏ hơn, lớn hơn" },
        { keys: [["lăn chuột"]], label: "Đổi cỡ cọ" },
        { keys: [["Shift", "tô"]], label: "Tô nhiều nét, nhả Shift mới xoá" },
        { keys: [["Ctrl", "Z"]], label: "Bỏ nét vừa tô, hoặc hoàn tác" },
      ],
    },
    {
      title: "Vùng đã xoá",
      items: [
        { keys: [["Del"]], label: "Khôi phục vùng đang chọn" },
        { keys: [["H"]], label: "Ẩn hoặc hiện ghim" },
      ],
    },
    {
      title: "Xem",
      items: [
        { keys: [["Space", "kéo"]], label: "Di chuyển ảnh khi phóng to" },
        { keys: [["Ctrl", "lăn chuột"]], label: "Phóng to quanh con trỏ" },
        { keys: [["\\"]], label: "Xem ảnh trước khi chỉnh" },
        { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau (công cụ vẫn mở)" },
      ],
    },
    {
      title: "Kết thúc",
      items: [
        { keys: [["Enter"], ["Q"]], label: "Xong" },
        { keys: [["Esc"]], label: "Bỏ nét đang tô, rồi đóng công cụ" },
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

/** Phím tắt khi đang mở công cụ Bóp eo. */
export const WAIST_SHORTCUTS: ShortcutScreen = {
  id: "waist",
  title: "Bóp eo",
  groups: [
    {
      title: "Đường eo",
      items: [
        { keys: [["kéo"]], label: "Kẻ từ mép eo này sang mép eo kia" },
        { keys: [["Del"]], label: "Bỏ đường đang chọn" },
        { keys: [["H"]], label: "Ẩn hoặc hiện các đường" },
        { keys: [["Ctrl", "Z"]], label: "Hoàn tác" },
      ],
    },
    {
      title: "Xem",
      items: [
        { keys: [["Space", "kéo"]], label: "Di chuyển ảnh khi phóng to" },
        { keys: [["Ctrl", "lăn chuột"]], label: "Phóng to quanh con trỏ" },
        { keys: [["\\"]], label: "Xem ảnh trước khi chỉnh" },
        { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau (công cụ vẫn mở)" },
      ],
    },
    {
      title: "Đóng công cụ",
      items: [{ keys: [["Enter"], ["W"], ["Esc"]], label: "Xong" }],
    },
  ],
};

/** Phím tắt khi đang mở công cụ Chỉnh từng vùng. */
export const LOCAL_SHORTCUTS: ShortcutScreen = {
  id: "local",
  title: "Chỉnh từng vùng",
  groups: [
    {
      title: "Vùng",
      items: [
        { keys: [["H"]], label: "Tô đỏ vùng đang chọn để xem nó phủ tới đâu" },
        { keys: [["Del"]], label: "Bỏ vùng đang chọn" },
        { keys: [["Shift", "kéo"]], label: "Giữ hình tròn đều, hoặc dải chuyển thẳng ngang, dọc" },
        { keys: [["Ctrl", "Z"]], label: "Bỏ nét đang tô, hoặc hoàn tác" },
      ],
    },
    {
      title: "Cọ",
      items: [
        { keys: [["["], ["]"]], label: "Cọ nhỏ hơn, lớn hơn" },
        { keys: [["lăn chuột"]], label: "Đổi cỡ cọ khi đang cầm cọ" },
        { keys: [["Alt", "tô"]], label: "Tạm đổi giữa tô thêm và bớt đi" },
      ],
    },
    {
      title: "Xem",
      items: [
        { keys: [["Space", "kéo"]], label: "Di chuyển ảnh khi phóng to" },
        { keys: [["Ctrl", "lăn chuột"]], label: "Phóng to quanh con trỏ" },
        { keys: [["\\"]], label: "Xem ảnh trước khi chỉnh" },
        { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau (công cụ vẫn mở)" },
      ],
    },
    {
      title: "Kết thúc",
      items: [
        { keys: [["Enter"], ["M"]], label: "Xong" },
        { keys: [["Esc"]], label: "Bỏ nét đang tô, buông cọ, rồi đóng công cụ" },
      ],
    },
  ],
};
