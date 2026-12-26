/**
 * @module pe-imports
 * Đọc bảng import của file PE 64-bit (exe/DLL Windows) để biết nó cần DLL nào lúc khởi động.
 * Bộ đóng gói dùng để phát hiện DLL bị thiếu mà máy dev che mất (đã cài Visual C++, vcpkg…).
 */
import { existsSync, readFileSync } from "node:fs";
import { basename, join } from "node:path";

/** DLL runtime Visual C++: máy sạch có thể không có, nên phải nằm trong bộ cài. */
const VC_RUNTIME = /^(msvcp|vcruntime|vcomp|concrt|vccorlib)\d/i;

/**
 * Tên các DLL trong bảng import thường (không gồm delay-load).
 * @param {string} file đường dẫn exe/DLL x64
 * @returns {string[]} tên DLL, chữ thường
 * @throws {Error} khi file không phải PE32+ hợp lệ
 */
export function peImports(file) {
  const b = readFileSync(file);
  const pe = b.readUInt32LE(0x3c);
  if (b.toString("latin1", pe, pe + 4) !== "PE\0\0") throw new Error(`${file}: không phải file PE`);
  const optional = pe + 24;
  if (b.readUInt16LE(optional) !== 0x20b) throw new Error(`${file}: không phải bản 64-bit`);

  const sectionCount = b.readUInt16LE(pe + 6);
  const sections = optional + b.readUInt16LE(pe + 20);
  /** Đổi địa chỉ ảo (RVA) sang vị trí trong file. */
  const toOffset = (rva) => {
    for (let i = 0; i < sectionCount; i++) {
      const s = sections + i * 40;
      const start = b.readUInt32LE(s + 12);
      if (rva >= start && rva < start + b.readUInt32LE(s + 16)) {
        return rva - start + b.readUInt32LE(s + 20);
      }
    }
    throw new Error(`${file}: RVA ${rva} nằm ngoài mọi section`);
  };

  // Mục 1 của data directory là bảng import; mỗi bản ghi 20 byte, kết thúc bằng bản ghi có tên = 0.
  const importRva = b.readUInt32LE(optional + 112 + 8);
  if (importRva === 0) return [];
  const names = [];
  for (let d = toOffset(importRva); b.readUInt32LE(d + 12) !== 0; d += 20) {
    const at = toOffset(b.readUInt32LE(d + 12));
    names.push(b.toString("latin1", at, b.indexOf(0, at)).toLowerCase());
  }
  return names;
}

/**
 * Tìm DLL mà các file cần nhưng không có trong bộ cài và cũng không thuộc Windows.
 * @param {string[]} files exe/DLL sẽ nằm chung một thư mục khi cài
 * @returns {string[]} các dòng `file cần dll`; rỗng = đủ
 */
export function missingDlls(files) {
  const shipped = new Set(files.map((f) => basename(f).toLowerCase()));
  const system = join(process.env.SystemRoot ?? "C:\\Windows", "System32");
  return files.flatMap((file) =>
    peImports(file)
      .filter((dll) => !shipped.has(dll) && !/^(api|ext)-ms-/.test(dll))
      .filter((dll) => VC_RUNTIME.test(dll) || !existsSync(join(system, dll)))
      .map((dll) => `${basename(file)} cần ${dll}`),
  );
}
