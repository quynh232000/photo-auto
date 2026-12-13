/**
 * @module commitlint.config
 * Kiểm tra commit message theo Conventional Commits (chạy ở hook `commit-msg` và CI).
 * Thêm type `spike` cho code thử nghiệm trong `spikes/` (đã dùng từ Phase 0).
 * Scope không bắt buộc theo danh sách; quy ước: tên crate/app/package hoặc `docs`, `ci`.
 */
export default {
  extends: ["@commitlint/config-conventional"],
  rules: {
    "type-enum": [
      2,
      "always",
      [
        "build",
        "chore",
        "ci",
        "docs",
        "feat",
        "fix",
        "perf",
        "refactor",
        "revert",
        "spike",
        "style",
        "test",
      ],
    ],
    // Commit message đôi khi cần nêu đường dẫn/số đo dài.
    "body-max-line-length": [1, "always", 100],
  },
};
