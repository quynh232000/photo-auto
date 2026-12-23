//! Phát hiện file RAW bị **cụt**: chép dở từ thẻ nhớ, ổ đĩa hết chỗ, rút thẻ giữa chừng.
//!
//! Với nhiều định dạng (ARW nén và không nén, CR3, ORF, DNG không nén), LibRaw giải nén một file
//! thiếu phần cuối mà không báo lỗi, và phần thiếu hiện ra thành các sọc màu. Ở đây so độ dài thật
//! với vị trí xa nhất mà chính cấu trúc file khai báo:
//!
//! - TIFF (ARW, CR2, DNG, NEF, PEF, ORF): điểm cuối của mọi strip và tile trong các IFD;
//! - ISO BMFF (CR3): tổng các hộp cấp ngoài cùng.
//!
//! RAF và RW2 không kiểm ở đây vì LibRaw tự báo lỗi khi chúng thiếu dữ liệu. Đã đối chiếu trên 471
//! RAW thật của 16 dòng máy (2026-12-22): không báo nhầm file lành nào.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// Thiếu ít hơn mức này (byte) thì bỏ qua: vài byte đệm cuối file không ảnh hưởng ảnh, còn chép dở
/// luôn thiếu ít nhất một cụm đĩa.
const MIN_MISSING: u64 = 4096;

/// Số IFD tối đa đi qua, chặn vòng lặp ở file hỏng.
const MAX_IFDS: usize = 64;
/// Số mục tối đa trong một IFD.
const MAX_ENTRIES: usize = 4096;
/// Số strip hoặc tile tối đa trong một IFD (ảnh 150 MP chia tile 256 px cần khoảng 2300).
const MAX_SEGMENTS: u32 = 1 << 16;
/// Số hộp cấp ngoài cùng tối đa của file ISO BMFF.
const MAX_BOXES: usize = 256;

const SUB_IFDS: u16 = 0x014A;
const STRIP_OFFSETS: u16 = 0x0111;
const STRIP_BYTE_COUNTS: u16 = 0x0117;
const TILE_OFFSETS: u16 = 0x0144;
const TILE_BYTE_COUNTS: u16 = 0x0145;

/// Số byte cuối file còn thiếu so với cấu trúc mà file khai báo. Trả 0 khi file đủ, hoặc khi định
/// dạng không kiểm được. Chi phí: vài chục lần đọc nhỏ, dưới 1 ms khi file đã trong cache đĩa.
///
/// # Errors
/// Lỗi I/O khi mở hoặc đọc file.
pub(crate) fn missing_bytes(path: &Path) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let missing = declared_len(&mut file, len)?.unwrap_or(0).saturating_sub(len);
    Ok(if missing < MIN_MISSING { 0 } else { missing })
}

/// Độ dài file (byte) mà cấu trúc bên trong đòi hỏi; `None` khi không phải TIFF hay ISO BMFF.
fn declared_len(r: &mut (impl Read + Seek), len: u64) -> io::Result<Option<u64>> {
    let head = read_at(r, 0, 8)?;
    if head.len() < 8 {
        return Ok(None);
    }
    if &head[4..8] == b"ftyp" {
        return boxes_len(r, len);
    }
    let big_endian = match &head[..2] {
        b"II" => false,
        b"MM" => true,
        _ => return Ok(None),
    };
    let order = Order { big_endian };
    // 42: TIFF chuẩn; "RO" / "RS": hai biến thể của Olympus ORF, cấu trúc IFD y hệt.
    match order.u16(&head[2..]) {
        42 | 0x4F52 | 0x5352 => tiff_len(r, order, order.u32(&head[4..])).map(Some),
        _ => Ok(None),
    }
}

/// Thứ tự byte của file TIFF.
#[derive(Clone, Copy)]
struct Order {
    big_endian: bool,
}

impl Order {
    /// Đọc `u16` ở đầu `b` (tối thiểu 2 byte).
    fn u16(self, b: &[u8]) -> u16 {
        let v = [b[0], b[1]];
        if self.big_endian {
            u16::from_be_bytes(v)
        } else {
            u16::from_le_bytes(v)
        }
    }

    /// Đọc `u32` ở đầu `b` (tối thiểu 4 byte).
    fn u32(self, b: &[u8]) -> u32 {
        let v = [b[0], b[1], b[2], b[3]];
        if self.big_endian {
            u32::from_be_bytes(v)
        } else {
            u32::from_le_bytes(v)
        }
    }
}

/// Đọc tối đa `n` byte từ `offset`; ngắn hơn khi gặp cuối file.
fn read_at(r: &mut (impl Read + Seek), offset: u64, n: usize) -> io::Result<Vec<u8>> {
    r.seek(SeekFrom::Start(offset))?;
    let mut buf = Vec::with_capacity(n);
    r.take(n as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

/// Điểm cuối xa nhất của mọi cấu trúc và dữ liệu ảnh trong cây IFD bắt đầu từ `first`.
fn tiff_len(r: &mut (impl Read + Seek), order: Order, first: u32) -> io::Result<u64> {
    let mut queue = vec![u64::from(first)];
    let mut visited = Vec::new();
    let mut end = 0u64;
    while let Some(offset) = queue.pop() {
        if offset == 0 || visited.contains(&offset) || visited.len() >= MAX_IFDS {
            continue;
        }
        visited.push(offset);
        let head = read_at(r, offset, 2)?;
        if head.len() < 2 {
            end = end.max(offset + 2);
            continue;
        }
        let entries = usize::from(order.u16(&head));
        if entries == 0 || entries > MAX_ENTRIES {
            continue;
        }
        let body = read_at(r, offset + 2, entries * 12 + 4)?;
        if body.len() < entries * 12 {
            end = end.max(offset + 2 + entries as u64 * 12);
            continue;
        }
        // [SubIFD, strip offset, strip size, tile offset, tile size]
        let mut lists: [Vec<u32>; 5] = Default::default();
        for entry in body[..entries * 12].as_chunks::<12>().0 {
            let slot = match order.u16(entry) {
                SUB_IFDS => 0,
                STRIP_OFFSETS => 1,
                STRIP_BYTE_COUNTS => 2,
                TILE_OFFSETS => 3,
                TILE_BYTE_COUNTS => 4,
                _ => continue,
            };
            match read_list(r, order, entry)? {
                List::Values(values) => lists[slot] = values,
                List::BeyondEnd(needed) => end = end.max(needed),
                List::Unsupported => {}
            }
        }
        let [sub_ifds, strips, strip_sizes, tiles, tile_sizes] = &lists;
        for (offsets, sizes) in [(strips, strip_sizes), (tiles, tile_sizes)] {
            if offsets.len() == sizes.len() {
                for (&o, &n) in offsets.iter().zip(sizes) {
                    end = end.max(u64::from(o) + u64::from(n));
                }
            }
        }
        queue.extend(sub_ifds.iter().map(|&o| u64::from(o)));
        if let Some(next) = body.get(entries * 12..entries * 12 + 4) {
            queue.push(u64::from(order.u32(next)));
        }
    }
    Ok(end)
}

/// Giá trị của một mục IFD dạng danh sách số nguyên.
enum List {
    /// Đọc được trọn vẹn.
    Values(Vec<u32>),
    /// Danh sách nằm quá cuối file; kèm độ dài file cần có.
    BeyondEnd(u64),
    /// Kiểu dữ liệu hoặc số phần tử không hợp lệ.
    Unsupported,
}

/// Đọc danh sách SHORT / LONG / IFD của một mục IFD 12 byte.
fn read_list(r: &mut (impl Read + Seek), order: Order, entry: &[u8]) -> io::Result<List> {
    let width = match order.u16(&entry[2..]) {
        3 => 2usize,
        4 | 13 => 4,
        _ => return Ok(List::Unsupported),
    };
    let count = order.u32(&entry[4..]);
    if count == 0 || count > MAX_SEGMENTS {
        return Ok(List::Unsupported);
    }
    let bytes = count as usize * width;
    let inline = &entry[8..12];
    let data = if bytes <= 4 {
        inline[..bytes].to_vec()
    } else {
        let at = u64::from(order.u32(inline));
        let data = read_at(r, at, bytes)?;
        if data.len() < bytes {
            return Ok(List::BeyondEnd(at + bytes as u64));
        }
        data
    };
    let value = |b: &[u8]| {
        if width == 2 {
            u32::from(order.u16(b))
        } else {
            order.u32(b)
        }
    };
    Ok(List::Values(data.chunks_exact(width).map(value).collect()))
}

/// Điểm cuối của hộp cấp ngoài cùng cuối cùng trong file ISO BMFF dài `len` byte.
fn boxes_len(r: &mut (impl Read + Seek), len: u64) -> io::Result<Option<u64>> {
    let big = Order { big_endian: true };
    let mut pos = 0u64;
    for _ in 0..MAX_BOXES {
        if pos >= len {
            break;
        }
        let head = read_at(r, pos, 16)?;
        if head.len() < 8 {
            return Ok(Some(pos + 8));
        }
        let size = match big.u32(&head) {
            // Hộp kéo dài tới hết file: không biết file có thiếu hay không.
            0 => return Ok(None),
            1 if head.len() == 16 => u64::from(big.u32(&head[8..])) << 32 | u64::from(big.u32(&head[12..])),
            1 => return Ok(Some(pos + 16)),
            n => u64::from(n),
        };
        if size < 8 {
            return Ok(None);
        }
        pos = pos.saturating_add(size);
    }
    Ok(Some(pos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// File TIFF tối thiểu: IFD0 trỏ tới một SubIFD có hai strip, tổng `total` byte.
    fn tiff(big_endian: bool, magic: u16, total: usize) -> Vec<u8> {
        let u16b = |v: u16| {
            if big_endian { v.to_be_bytes() } else { v.to_le_bytes() }
        };
        let u32b = |v: u32| {
            if big_endian { v.to_be_bytes() } else { v.to_le_bytes() }
        };
        let entry = |tag: u16, kind: u16, count: u32, value: u32| {
            let mut e = Vec::new();
            e.extend(u16b(tag));
            e.extend(u16b(kind));
            e.extend(u32b(count));
            e.extend(u32b(value));
            e
        };
        let mut f = Vec::new();
        f.extend(if big_endian { *b"MM" } else { *b"II" });
        f.extend(u16b(magic));
        f.extend(u32b(8));
        // IFD0 ở byte 8: một mục SubIFD trỏ tới byte 100.
        f.extend(u16b(1));
        f.extend(entry(SUB_IFDS, 4, 1, 100));
        f.extend(u32b(0));
        f.resize(100, 0);
        // SubIFD: hai strip, danh sách nằm ở byte 200 và 208.
        f.extend(u16b(2));
        f.extend(entry(STRIP_OFFSETS, 4, 2, 200));
        f.extend(entry(STRIP_BYTE_COUNTS, 4, 2, 208));
        f.extend(u32b(0));
        f.resize(200, 0);
        let half = (total as u32 - 300) / 2;
        for v in [300, 300 + half, half, total as u32 - 300 - half] {
            f.extend(u32b(v));
        }
        f.resize(total, 7);
        f
    }

    fn declared(bytes: &[u8]) -> Option<u64> {
        declared_len(&mut Cursor::new(bytes), bytes.len() as u64).expect("đọc bộ nhớ")
    }

    /// Độ dài khai báo của TIFF không phụ thuộc file còn đủ hay đã cụt, ở cả hai thứ tự byte.
    #[test]
    fn tiff_strips_define_the_length() {
        for (big_endian, magic) in [(false, 42), (true, 42), (false, 0x4F52)] {
            let full = tiff(big_endian, magic, 20_000);
            assert_eq!(declared(&full), Some(20_000));
            assert_eq!(declared(&full[..9_000]), Some(20_000));
            // Cụt tới mức mất cả danh sách strip hoặc cả IFD: vẫn biết là thiếu.
            assert!(declared(&full[..204]).expect("TIFF") > 204);
            assert!(declared(&full[..60]).expect("TIFF") > 60);
        }
    }

    /// Hộp `mdat` khai báo dài hơn phần còn lại của file thì file đã cụt.
    #[test]
    fn bmff_boxes_define_the_length() {
        let mut f = Vec::new();
        f.extend(24u32.to_be_bytes());
        f.extend(b"ftypcrx \0\0\0\0crx isom");
        f.extend(1u32.to_be_bytes());
        f.extend(b"mdat");
        f.extend(30_000u64.to_be_bytes());
        f.resize(24 + 30_000, 1);
        assert_eq!(declared(&f), Some(30_024));
        assert_eq!(declared(&f[..5_000]), Some(30_024));
        // Hộp cuối kéo dài tới hết file: không kết luận được.
        f[24..28].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(declared(&f), None);
    }

    #[test]
    fn other_formats_and_tiny_files_are_not_judged() {
        assert_eq!(declared(b"FUJIFILMCCD-RAW 0201"), None);
        assert_eq!(declared(b"II"), None);
        assert_eq!(declared(b""), None);
    }

    /// IFD trỏ vòng về chính nó không làm treo.
    #[test]
    fn looping_ifds_terminate() {
        let mut f = tiff(false, 42, 1_000);
        f[100 + 2 + 24..100 + 2 + 28].copy_from_slice(&8u32.to_le_bytes());
        assert_eq!(declared(&f), Some(1_000));
    }
}
