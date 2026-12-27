//! Tìm ảnh theo danh sách mã khách gửi (tin nhắn Zalo, file ghi chú): `0123, 456, DSC_0789`, `120-125`,
//! danh sách đánh số `1. DSC_0123`.
//!
//! Chỉ so theo tên file. Mã khớp chắc chắn khi trùng tên (không kể hoa thường, dấu nối, phần mở rộng) hoặc khi là
//! số thuần và đúng một ảnh mang số đó. Mọi trường hợp còn lại (hai máy trùng số, chữ khác nhưng số giống) để
//! người dùng xem và chọn, không tự đoán.

use crate::import::is_photo_extension;
use pa_catalog::Photo;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Khoảng số dài nhất được hiểu là "từ … đến …". Hai số cách xa hơn, vd. `0123-4567`, là hai mã riêng.
const MAX_RANGE: u64 = 200;

/// Phần mở rộng khách hay gửi kèm mà app không nhập (ngoài [`is_photo_extension`]).
const OTHER_EXTENSIONS: &[&str] = &["png", "heic", "tif", "tiff", "webp", "psd"];

/// Mức chắc chắn của một mã.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchStatus {
    /// Chắc chắn.
    Found,
    /// Có ảnh có thể đúng, người dùng phải chọn.
    Review,
    /// Không có ảnh nào.
    Missing,
}

/// Kết quả tìm của một mã trong danh sách.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeMatch {
    /// Mã như khách viết (khoảng số viết thành `a-b`).
    pub code: String,
    /// Mức chắc chắn.
    pub status: MatchStatus,
    /// Các ảnh khớp, theo thứ tự chụp.
    pub photos: Vec<Photo>,
    /// Số ảnh khách muốn: 1, hoặc độ dài của khoảng số.
    pub expected: u64,
}

/// Kết quả của cả danh sách.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeReport {
    /// Từng mã theo thứ tự khách viết, mã lặp lại chỉ tính một lần.
    pub matches: Vec<CodeMatch>,
    /// Các chữ không phải mã ảnh (lời nhắn), bị bỏ qua.
    pub ignored: Vec<String>,
}

/// Bỏ số 0 ở đầu: `0123` và `123` là một số.
fn trim_zeros(digits: &str) -> &str {
    match digits.trim_start_matches('0') {
        "" => "0",
        rest => rest,
    }
}

/// Toàn chữ số 0–9 và không rỗng.
fn is_number(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// Số thứ tự ảnh trong tên file: cụm chữ số cuối cùng có từ 3 chữ số, để `IMG_0123_1` và `IMG_0123 (2)` vẫn là
/// 123; không có cụm nào như vậy thì lấy cụm cuối cùng. Đã bỏ số 0 ở đầu.
fn photo_number(stem: &str) -> Option<&str> {
    let runs = || stem.split(|c: char| !c.is_ascii_digit()).filter(|r| !r.is_empty());
    runs()
        .rfind(|r| r.len() >= 3)
        .or_else(|| runs().next_back())
        .map(trim_zeros)
}

/// Chỉ giữ chữ và số, viết thường: `_DSC-0789` và `dsc0789` là một.
fn squash(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Bỏ phần mở rộng ảnh nếu có; dấu chấm khác giữ nguyên.
fn without_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext)) if is_photo_extension(ext) || OTHER_EXTENSIONS.contains(&ext.to_lowercase().as_str()) => stem,
        _ => name,
    }
}

/// Bảng tra tên file của cả dự án.
struct Index<'a> {
    by_name: HashMap<String, Vec<&'a Photo>>,
    by_squashed: HashMap<String, Vec<&'a Photo>>,
    by_number: HashMap<String, Vec<&'a Photo>>,
}

impl<'a> Index<'a> {
    fn new(photos: &'a [Photo]) -> Self {
        let mut index = Self {
            by_name: HashMap::with_capacity(photos.len()),
            by_squashed: HashMap::with_capacity(photos.len()),
            by_number: HashMap::with_capacity(photos.len()),
        };
        for photo in photos {
            let Some(stem) = Path::new(&photo.source_path).file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            index.by_name.entry(stem.to_lowercase()).or_default().push(photo);
            index.by_squashed.entry(squash(stem)).or_default().push(photo);
            if let Some(n) = photo_number(stem) {
                index.by_number.entry(n.to_string()).or_default().push(photo);
            }
        }
        index
    }

    /// Các ảnh mang số `digits`.
    fn numbered(&self, digits: &str) -> &[&'a Photo] {
        self.by_number.get(trim_zeros(digits)).map_or(&[], Vec::as_slice)
    }

    /// Có ảnh tên đúng là `stem` (không kể hoa thường).
    fn has_name(&self, stem: &str) -> bool {
        self.by_name.contains_key(&stem.to_lowercase())
    }

    /// Tìm một mã đã bỏ phần mở rộng.
    fn find(&self, stem: &str) -> (MatchStatus, Vec<Photo>) {
        let (sure, found) = if is_number(stem) {
            (true, self.numbered(stem))
        } else if let Some(v) = self
            .by_name
            .get(&stem.to_lowercase())
            .or_else(|| self.by_squashed.get(&squash(stem)))
        {
            (true, v.as_slice())
        } else {
            (false, photo_number(stem).map_or(&[][..], |n| self.numbered(n)))
        };
        let status = match found.len() {
            0 => MatchStatus::Missing,
            1 if sure => MatchStatus::Found,
            _ => MatchStatus::Review,
        };
        (status, found.iter().map(|&p| p.clone()).collect())
    }

    /// Tìm mọi ảnh có số trong `from..=to`. Số không có ảnh thì bỏ qua: giữa hai số thường có tấm đã xoá.
    fn find_range(&self, from: u64, to: u64) -> (MatchStatus, Vec<Photo>) {
        let mut photos = Vec::new();
        let mut status = MatchStatus::Found;
        for n in from..=to {
            let found = self.numbered(&n.to_string());
            if found.len() > 1 {
                status = MatchStatus::Review;
            }
            photos.extend(found.iter().map(|&p| p.clone()));
        }
        if photos.is_empty() {
            status = MatchStatus::Missing;
        }
        (status, photos)
    }
}

/// Khoảng số `a-b` nếu hợp lệ: tăng dần và không dài quá [`MAX_RANGE`].
fn range(from: &str, to: &str) -> Option<(u64, u64)> {
    if !is_number(from) || !is_number(to) {
        return None;
    }
    let (a, b) = (from.parse().ok()?, to.parse().ok()?);
    (a < b && b - a < MAX_RANGE).then_some((a, b))
}

/// Tách số thứ tự đầu dòng (`1. `, `2) `). Trả `(số, phần còn lại)`; phần còn lại phải có chữ số thì mới là mã.
fn list_marker(line: &str) -> Option<(usize, &str)> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 || line.starts_with('0') {
        return None;
    }
    let rest = line[digits..].strip_prefix(['.', ')'])?;
    let glued_number = rest.starts_with(|c: char| c.is_ascii_digit());
    (!glued_number && rest.contains(|c: char| c.is_ascii_digit()))
        .then(|| Some((line[..digits].parse().ok()?, rest)))
        .flatten()
}

/// Các dòng của danh sách, đã bỏ số thứ tự đầu dòng. Chỉ bỏ khi từ hai dòng trở lên được đánh số 1, 2, 3… liên
/// tục; nếu không thì số đầu dòng có thể chính là mã ảnh.
fn lines(text: &str) -> Vec<&str> {
    let all: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let markers: Vec<usize> = all.iter().filter_map(|l| list_marker(l)).map(|(n, _)| n).collect();
    let is_list = markers.len() >= 2 && markers.iter().enumerate().all(|(i, &n)| n == i + 1);
    if !is_list {
        return all;
    }
    all.into_iter()
        .map(|l| list_marker(l).map_or(l, |(_, rest)| rest.trim()))
        .collect()
}

/// Gom kết quả, bỏ mã lặp.
struct Collector<'a> {
    index: Index<'a>,
    seen: HashSet<String>,
    report: CodeReport,
}

impl Collector<'_> {
    /// Thêm một mã (đã bỏ phần mở rộng).
    fn code(&mut self, stem: &str) {
        let key = if is_number(stem) {
            trim_zeros(stem).to_string()
        } else {
            stem.to_lowercase()
        };
        if self.seen.insert(key) {
            let (status, photos) = self.index.find(stem);
            self.push(stem.to_string(), status, photos, 1);
        }
    }

    /// Thêm một khoảng số.
    fn range(&mut self, (from, to): (u64, u64)) {
        let code = format!("{from}-{to}");
        if self.seen.insert(code.clone()) {
            let (status, photos) = self.index.find_range(from, to);
            self.push(code, status, photos, to - from + 1);
        }
    }

    fn push(&mut self, code: String, status: MatchStatus, photos: Vec<Photo>, expected: u64) {
        self.report.matches.push(CodeMatch {
            code,
            status,
            photos,
            expected,
        });
    }

    /// Phân loại một từ không có khoảng trắng.
    fn word(&mut self, word: &str) {
        let trimmed = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
        let stem = without_extension(trimmed);
        if stem.is_empty() {
            return;
        }
        if self.index.has_name(stem) {
            return self.code(stem);
        }
        if !stem.contains(|c: char| c.is_ascii_digit()) {
            self.report.ignored.push(trimmed.to_string());
            return;
        }
        if let Some(r) = stem.split_once('-').and_then(|(a, b)| range(a, b)) {
            return self.range(r);
        }
        // `0123.0456`, `0123-4567`: nhiều mã viết liền.
        let parts: Vec<&str> = stem.split(['.', '-']).collect();
        if parts.len() > 1 && parts.iter().all(|p| is_number(p)) {
            parts.into_iter().for_each(|p| self.code(p));
        } else {
            self.code(stem);
        }
    }

    /// Đọc một đoạn giữa hai dấu phẩy: cả đoạn là tên file có khoảng trắng, hoặc nhiều từ.
    fn segment(&mut self, segment: &str) {
        let whole = without_extension(segment.trim());
        if self.index.has_name(whole) {
            return self.code(whole);
        }
        let words: Vec<&str> = segment.split_whitespace().collect();
        let mut i = 0;
        while i < words.len() {
            // `120 - 125`, `120 đến 125`.
            if let [from, "-" | "đến" | "tới", to, ..] = words[i..]
                && let Some(r) = range(from, to.trim_end_matches('.'))
            {
                self.range(r);
                i += 3;
                continue;
            }
            self.word(words[i]);
            i += 1;
        }
    }
}

/// Tìm ảnh cho từng mã trong `text` giữa `photos` (mọi ảnh của dự án, theo thứ tự chụp).
pub fn match_codes(text: &str, photos: &[Photo]) -> CodeReport {
    let mut out = Collector {
        index: Index::new(photos),
        seen: HashSet::new(),
        report: CodeReport {
            matches: Vec::new(),
            ignored: Vec::new(),
        },
    };
    let text = text.replace(['–', '—'], "-");
    for line in lines(&text) {
        for segment in line.split([',', ';', '\t', '/', '\\', '|', '+', '&']) {
            out.segment(segment);
        }
    }
    out.report
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_catalog::{Catalog, NewPhoto};

    /// Ảnh lấy từ catalog thật, tên file theo `names`.
    async fn photos(names: &[&str]) -> Vec<Photo> {
        let dir = tempfile::tempdir().expect("tempdir");
        let cat = Catalog::create(&dir.path().join("Dự án"), "p").await.expect("dự án");
        let source = cat.add_source(Path::new("E:/Ảnh")).await.expect("nguồn");
        let new: Vec<NewPhoto> = names
            .iter()
            .map(|n| NewPhoto {
                source_path: format!("E:/Ảnh/{n}"),
                orientation: 1,
                ..NewPhoto::default()
            })
            .collect();
        cat.upsert_photos(source, &new).await.expect("ảnh");
        let all = cat.photos(&Default::default()).await.expect("đọc");
        cat.close().await;
        all
    }

    /// Kết quả rút gọn: `mã:trạng thái:tên file…`.
    fn brief(text: &str, photos: &[Photo]) -> Vec<String> {
        match_codes(text, photos)
            .matches
            .iter()
            .map(|m| {
                let status = match m.status {
                    MatchStatus::Found => "ok",
                    MatchStatus::Review => "xem",
                    MatchStatus::Missing => "thiếu",
                };
                let names: Vec<_> = m.photos.iter().map(|p| p.source_path.replace("E:/Ảnh/", "")).collect();
                format!("{}:{status}:{}", m.code, names.join(","))
            })
            .collect()
    }

    /// Tin nhắn thường gặp: số có hoặc không có số 0 đầu, tên đầy đủ, mã lặp, lời nhắn xen giữa.
    #[tokio::test]
    async fn reads_a_chat_message() {
        let p = photos(&["DSC_0123.NEF", "DSC_0456.NEF", "DSC_0789.NEF", "DSC_1123.NEF"]).await;
        assert_eq!(
            brief("Chị lấy ảnh 0123, 456 và dsc0789.JPG nha\n123; 999", &p),
            [
                "0123:ok:DSC_0123.NEF",
                "456:ok:DSC_0456.NEF",
                "dsc0789:ok:DSC_0789.NEF",
                "999:thiếu:",
            ]
        );
        let ignored = match_codes("Chị lấy ảnh 0123 nha!", &p).ignored;
        assert_eq!(ignored, ["Chị", "lấy", "ảnh", "nha"]);
    }

    /// Hai máy trùng số, hoặc chữ khác nhưng số giống: không tự chọn. Gõ đủ tên thì chắc chắn.
    #[tokio::test]
    async fn leaves_doubtful_codes_to_the_user() {
        let p = photos(&["A/DSC_0123.NEF", "B/IMG_0123.CR3", "B/IMG_0200.CR3"]).await;
        assert_eq!(
            brief("123 IMG_0123 DSC_0200 z9988776655_a1.jpg", &p),
            [
                "123:xem:A/DSC_0123.NEF,B/IMG_0123.CR3",
                "IMG_0123:ok:B/IMG_0123.CR3",
                "DSC_0200:xem:B/IMG_0200.CR3",
                "z9988776655_a1:thiếu:",
            ]
        );
    }

    /// Khoảng số viết liền hoặc cách, gồm cả dấu gạch dài; quá xa nhau thì là hai mã.
    #[tokio::test]
    async fn reads_ranges() {
        let p = photos(&["DSC_0120.NEF", "DSC_0122.NEF", "DSC_0125.NEF", "DSC_4567.NEF"]).await;
        assert_eq!(
            brief("0120–0122, 124 - 126; 0120-4567, 300 đến 310", &p),
            [
                "120-122:ok:DSC_0120.NEF,DSC_0122.NEF",
                "124-126:ok:DSC_0125.NEF",
                "0120:ok:DSC_0120.NEF",
                "4567:ok:DSC_4567.NEF",
                "300-310:thiếu:",
            ]
        );
    }

    /// Danh sách đánh số thì bỏ số thứ tự; số đầu dòng không theo thứ tự thì là mã ảnh.
    #[tokio::test]
    async fn skips_list_numbers_but_never_real_codes() {
        let p = photos(&["DSC_0001.NEF", "DSC_0002.NEF", "DSC_0456.NEF", "DSC_0789.NEF"]).await;
        assert_eq!(
            brief("1. DSC_0456\n2) 789", &p),
            ["DSC_0456:ok:DSC_0456.NEF", "789:ok:DSC_0789.NEF"]
        );
        assert_eq!(
            brief("456. 789.\n2. 1", &p),
            [
                "456:ok:DSC_0456.NEF",
                "789:ok:DSC_0789.NEF",
                "2:ok:DSC_0002.NEF",
                "1:ok:DSC_0001.NEF",
            ]
        );
    }

    /// Tên file có khoảng trắng, có đuôi `_1`, có ngày ở đầu.
    #[tokio::test]
    async fn handles_unusual_file_names() {
        let p = photos(&["Cưới Lan 07.jpg", "IMG_0123_1.CR3", "20261212_0042.ARW"]).await;
        assert_eq!(
            brief("cưới lan 07.jpg, 123, 42", &p),
            [
                "cưới lan 07:ok:Cưới Lan 07.jpg",
                "123:ok:IMG_0123_1.CR3",
                "42:ok:20261212_0042.ARW",
            ]
        );
    }
}
