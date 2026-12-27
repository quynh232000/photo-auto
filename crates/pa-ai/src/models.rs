//! Registry model (05 §8): mô tả các model app biết dùng, nơi tìm file và kiểm tính toàn vẹn.
//!
//! Mỗi [`ModelSpec`] ghi tên, version, file, SHA-256, giấy phép và kích thước đầu vào. `model_ref`
//! (`tên@version`) được lưu cùng mỗi kết quả phân tích (02-domain bất biến 6): đổi model thì kết
//! quả cũ thành "cũ" và phân tích lại, không lẫn kết quả hai model.
//!
//! Tìm file theo thứ tự thư mục truyền vào ([`resolve_model`]); file thiếu hoặc sai SHA-256 thì
//! báo lỗi rõ ràng thay vì nạp model lạ vào worker.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Mô tả một model trong registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    /// Tên ngắn, dùng làm khoá trong worker (`LoadModel::model`).
    pub name: &'static str,
    /// Version của trọng số (đổi khi đổi file).
    pub version: &'static str,
    /// Tên file `.onnx` trong thư mục model.
    pub file: &'static str,
    /// SHA-256 của file (hex chữ thường).
    pub sha256: &'static str,
    /// Kích thước file (byte), để báo lỗi nhanh trước khi băm.
    pub size: u64,
    /// Cạnh đầu vào của model (px; với model nhận điểm thì là số điểm).
    pub input_edge: u32,
    /// Giấy phép code + trọng số (đã xác minh cho dùng thương mại, ADR-02).
    pub license: &'static str,
    /// Nguồn file.
    pub source: &'static str,
}

impl ModelSpec {
    /// `tên@version`, lưu cùng kết quả phân tích.
    pub fn model_ref(&self) -> String {
        format!("{}@{}", self.name, self.version)
    }
}

/// YuNet 2023mar: phát hiện mặt + 5 điểm mốc, đầu vào 640×640 BGR 0..255.
pub const YUNET: ModelSpec = ModelSpec {
    name: "yunet",
    version: "2023mar",
    file: "face_detection_yunet_2023mar.onnx",
    sha256: "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    size: 232_589,
    input_edge: 640,
    license: "MIT",
    source: "OpenCV Zoo (opencv/opencv_zoo, models/face_detection_yunet)",
};

/// Model embedding ảnh đang dùng: MobileNetV3-Large cắt tới lớp gộp trung bình
/// (`tools/model-export/trim_embedding.py`), 960 chiều, đầu vào 1×3×224×224 RGB chuẩn hoá ImageNet.
///
/// Thay CLIP ViT-B/32 (352 MB). Đổi model này thì phải hiệu chỉnh lại các ngưỡng cosine trong
/// `pa_culling::CullingPolicy` và `pa-normalize` (mỗi model có thang cosine riêng).
pub const IMAGE_EMBEDDING: ModelSpec = ModelSpec {
    name: "mobilenetv3-large",
    version: "ra-in1k-gap",
    file: "mobilenetv3_large_embed.onnx",
    sha256: "66d8bc8a38e7b2bad040eb3187b36fbce634ba64ff2ab52326e69d0ae8ea25df",
    size: 11_878_785,
    input_edge: 224,
    license: "Apache-2.0",
    source: "timm/mobilenetv3_large_100.ra_in1k (ONNX: onnx-community), tools/model-export/trim_embedding.py",
};

/// MediaPipe Face Landmarker v2, phần điểm mốc (`face_landmarks_detector.tflite` trong
/// `face_landmarker.task`, bản float16), chuyển sang ONNX bằng `tools/model-export/tflite_to_onnx.py`
/// (lệch TFLite tối đa 9,8e-4 px trên khung 256): 478 điểm, đầu vào N×256×256×3 RGB 0..1 NHWC.
pub const FACE_LANDMARKER: ModelSpec = ModelSpec {
    name: "face-landmarker",
    version: "v2",
    file: "face_landmarker_v2.onnx",
    sha256: "2f967f0040ae84b523d6b6ee0226be0a89dc862a96f555bbb460d74b4f3fea9a",
    size: 4_823_330,
    input_edge: 256,
    license: "Apache-2.0",
    source: "google-ai-edge/mediapipe face_landmarker.task (float16/latest), tools/model-export/tflite_to_onnx.py",
};

/// MediaPipe Face Landmarker v2, phần blendshape (`face_blendshapes.tflite`): 146 điểm (x, y) →
/// 52 hệ số biểu cảm. Lệch TFLite tối đa 1,4e-6.
pub const FACE_BLENDSHAPES: ModelSpec = ModelSpec {
    name: "face-blendshapes",
    version: "v2",
    file: "face_blendshapes_v2.onnx",
    sha256: "19a0b5ccf90cf2e92aa2dc4b39cc6055983aa13c971f99d910529c6ea21147a2",
    size: 1_814_182,
    input_edge: 146,
    license: "Apache-2.0",
    source: "google-ai-edge/mediapipe face_landmarker.task (float16/latest), tools/model-export/tflite_to_onnx.py",
};

/// MediaPipe selfie multiclass (float32/latest): 6 lớp trên khung 256×256 RGB 0..1, dùng để tách da cho công cụ
/// làm mịn da. Không thuộc [`CULLING_MODELS`]: chỉ nạp khi cần, thiếu nó thì culling vẫn chạy.
pub const SKIN_SEGMENTER: ModelSpec = ModelSpec {
    name: "selfie-multiclass",
    version: "256",
    file: "skin_segmenter.onnx",
    sha256: "8106b6f08fe050eb71c0530b085274d98a96092ed3afd609836bd6914b5895e5",
    size: 16_305_693,
    input_edge: 256,
    license: "Apache-2.0",
    source: "MediaPipe image_segmenter/selfie_multiclass_256x256 (chuyển sang ONNX bằng tools/model-export)",
};

/// LaMa (big-lama): dựng lại vùng ảnh bị che, đầu vào cố định 512×512. Không thuộc [`CULLING_MODELS`]: chỉ nạp khi
/// người dùng xoá vật thể lần đầu. Bản ONNX gốc không chạy được trên DirectML nên đồ thị được viết lại bằng
/// `tools/model-export/fix_lama.py` (lệch bản gốc tối đa 1,6e-3 trên thang 0..255).
pub const INPAINTER: ModelSpec = ModelSpec {
    name: "lama",
    version: "big-512",
    file: "lama_512.onnx",
    sha256: "c12a1e8233f6344d0b450bf0f42c2e401d989ea5e9ce87e2449a3c72189b7f19",
    size: 209_035_188,
    input_edge: 512,
    license: "Apache-2.0",
    source: "advimman/lama (big-lama), ONNX: Carve/LaMa-ONNX, tools/model-export/fix_lama.py",
};

/// AuraFace-v1 (ResNet-100), bản 16-bit: vector 512 chiều của một khuôn mặt đã cắt thẳng 112×112, để nhận ra cùng một người
/// giữa các ảnh. Không thuộc [`CULLING_MODELS`]: chỉ nạp khi người dùng yêu cầu tìm người.
///
/// Tác giả làm ra để dùng thương mại nhưng không công bố tên bộ ảnh huấn luyện: hỏi lại trước khi bán. Chỉ lấy file này
/// trong gói; các file khác của gói là của InsightFace (phi thương mại).
pub const FACE_IDENTITY: ModelSpec = ModelSpec {
    name: "auraface",
    version: "1-fp16",
    file: "auraface_fp16.onnx",
    sha256: "2f1bb55fd852fedb992ab44178205053e84a40d5cd322bfe851c5136c399e3ca",
    size: 130_399_718,
    input_edge: 112,
    license: "Apache-2.0",
    source: "fal/AuraFace-v1 (glintr100.onnx), tools/model-export/to_fp16.py",
};

/// Các model của gói culling (05 §8, gói `core`).
pub const CULLING_MODELS: [ModelSpec; 4] = [YUNET, FACE_LANDMARKER, FACE_BLENDSHAPES, IMAGE_EMBEDDING];

/// Lỗi khi tìm hoặc kiểm file model.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    /// Không thấy file trong thư mục nào.
    #[error("không tìm thấy model {file} trong: {searched}")]
    NotFound {
        /// Tên file cần tìm.
        file: String,
        /// Các thư mục đã tìm, nối bằng `; `.
        searched: String,
    },
    /// File có nhưng sai kích thước hoặc SHA-256.
    #[error("model {path} không đúng bản mong đợi: {reason}")]
    Mismatch {
        /// Đường dẫn file.
        path: PathBuf,
        /// Lý do (kích thước hoặc SHA-256 thực tế).
        reason: String,
    },
    /// Lỗi đọc file.
    #[error("đọc model {path}: {source}")]
    Io {
        /// Đường dẫn file.
        path: PathBuf,
        /// Lỗi gốc.
        source: io::Error,
    },
}

/// Tìm file của `spec` trong `dirs` (theo thứ tự) và kiểm kích thước + SHA-256.
///
/// - `dirs`: các thư mục ứng viên (vd. `PA_AI_MODELS`, `resources/models` cạnh app).
/// - Trả đường dẫn file đầu tiên tìm thấy.
///
/// Băm cả file (các model culling cộng lại ~19 MB), nên chỉ gọi một lần mỗi phiên, khi khởi động AI.
///
/// # Errors
/// [`ModelError::NotFound`], [`ModelError::Mismatch`], [`ModelError::Io`].
pub fn resolve_model(spec: &ModelSpec, dirs: &[PathBuf]) -> Result<PathBuf, ModelError> {
    let Some(path) = dirs.iter().map(|d| d.join(spec.file)).find(|p| p.is_file()) else {
        return Err(ModelError::NotFound {
            file: spec.file.to_string(),
            searched: dirs
                .iter()
                .map(|d| d.display().to_string())
                .collect::<Vec<_>>()
                .join("; "),
        });
    };
    verify(spec, &path)?;
    Ok(path)
}

/// Kiểm kích thước và SHA-256 của file `path` so với `spec`.
///
/// # Errors
/// [`ModelError::Mismatch`] khi lệch; [`ModelError::Io`] khi không đọc được.
pub fn verify(spec: &ModelSpec, path: &Path) -> Result<(), ModelError> {
    let io_err = |source| ModelError::Io {
        path: path.to_path_buf(),
        source,
    };
    let size = std::fs::metadata(path).map_err(io_err)?.len();
    if size != spec.size {
        return Err(ModelError::Mismatch {
            path: path.to_path_buf(),
            reason: format!("kích thước {size} byte, cần {}", spec.size),
        });
    }
    let digest = sha256_file(path).map_err(io_err)?;
    if digest != spec.sha256 {
        return Err(ModelError::Mismatch {
            path: path.to_path_buf(),
            reason: format!("SHA-256 {digest}"),
        });
    }
    Ok(())
}

/// SHA-256 của một file, dạng hex chữ thường (đọc từng khối 1 MiB).
///
/// # Errors
/// Lỗi I/O khi mở hoặc đọc file.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ref_is_name_at_version() {
        assert_eq!(YUNET.model_ref(), "yunet@2023mar");
        assert_eq!(IMAGE_EMBEDDING.model_ref(), "mobilenetv3-large@ra-in1k-gap");
        assert_eq!(FACE_LANDMARKER.model_ref(), "face-landmarker@v2");
    }

    #[test]
    fn missing_and_mismatched_files_are_reported() {
        let dir = std::env::temp_dir().join(format!("pa-ai-models-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let err = resolve_model(&YUNET, std::slice::from_ref(&dir)).unwrap_err();
        assert!(matches!(err, ModelError::NotFound { .. }), "{err}");

        std::fs::write(dir.join(YUNET.file), b"not a model").unwrap();
        let err = resolve_model(&YUNET, std::slice::from_ref(&dir)).unwrap_err();
        assert!(matches!(err, ModelError::Mismatch { .. }), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sha256_of_known_bytes() {
        let path = std::env::temp_dir().join(format!("pa-ai-sha-{}.bin", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_file(&path).unwrap();
    }
}
