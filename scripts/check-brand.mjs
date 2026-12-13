/**
 * @module check-brand
 * Chặn tên thương mại bị viết cứng ngoài `config/brand.json` (ADR-11).
 *
 * - Đọc `productName` từ `config/brand.json`, tìm (không phân biệt hoa thường) trong mọi file
 *   git đang theo dõi hoặc đã stage.
 * - Bỏ qua: chính `config/brand.json`, tài liệu Markdown (`*.md`, viết cho người đọc, được
 *   phép nêu tên), `spikes/` (code thử nghiệm, không đóng gói), và file sinh từ brand.json
 *   (đánh dấu bằng chuỗi `@generated from config/brand.json` ở đầu file).
 * - Có vi phạm → in danh sách `file:dòng` và thoát mã 1. Chạy bằng `pnpm check:brand`
 *   (Lefthook pre-commit và CI).
 */
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

/** Đường dẫn file thương hiệu, tương đối từ gốc repo. */
const BRAND_FILE = "config/brand.json";

/** Dấu hiệu file được sinh tự động từ brand.json (được phép chứa tên). */
const GENERATED_MARK = "@generated from config/brand.json";

/**
 * File có được miễn kiểm tra không.
 * @param {string} path đường dẫn tương đối, dấu `/`
 * @returns {boolean}
 */
function isExempt(path) {
  return path === BRAND_FILE || path.endsWith(".md") || path.startsWith("spikes/");
}

/**
 * Liệt kê file git theo dõi (kể cả file mới đã stage), bỏ file đã xoá.
 * @returns {string[]}
 */
function trackedFiles() {
  const out = execFileSync("git", ["ls-files", "--cached", "-z"], { encoding: "utf8" });
  return out.split("\0").filter(Boolean);
}

/**
 * Tìm các dòng chứa tên thương mại trong một file văn bản.
 * @param {string} path file cần đọc
 * @param {RegExp} pattern biểu thức tìm tên
 * @returns {string[]} danh sách `path:dòng: nội dung`; file nhị phân/không đọc được → rỗng
 */
function findHits(path, pattern) {
  let text;
  try {
    text = readFileSync(path, "utf8");
  } catch {
    return [];
  }
  if (text.includes("\0") || text.includes(GENERATED_MARK)) return [];
  const hits = [];
  text.split("\n").forEach((line, i) => {
    if (pattern.test(line)) hits.push(`${path}:${i + 1}: ${line.trim()}`);
  });
  return hits;
}

const brand = JSON.parse(readFileSync(BRAND_FILE, "utf8"));
const escaped = String(brand.productName).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const pattern = new RegExp(escaped.replace(/\s+/g, "[\\s_-]*"), "i");

const hits = trackedFiles()
  .filter((f) => !isExempt(f))
  .flatMap((f) => findHits(f, pattern));

if (hits.length > 0) {
  console.error(
    `Tên thương mại "${brand.productName}" bị viết cứng (ADR-11). Lấy từ ${BRAND_FILE}:`,
  );
  for (const h of hits) console.error(`  ${h}`);
  process.exit(1);
}
console.log(`check-brand: ok (không có "${brand.productName}" ngoài ${BRAND_FILE}).`);
