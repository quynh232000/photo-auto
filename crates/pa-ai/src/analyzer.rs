//! Phân tích một ảnh cho culling (05 §4.1): mặt (YuNet), mắt (Face Landmarker v2 + blendshape), embedding (MobileNetV3), độ
//! nét, phơi sáng.
//!
//! Chia hai pha để gọi từ nhiều luồng mà vẫn tận dụng GPU:
//!
//! 1. [`prepare`] (CPU, chạy song song được): ảnh xám, chỉ số toàn ảnh, tensor YuNet + embedding.
//! 2. [`Analyzer::analyze`] (gửi worker; [`Supervisor`] tuần tự hoá các yêu cầu): suy luận rồi
//!    giải mã mặt, đo độ nét trên từng mặt, chạy landmarker + blendshape cho các mặt đủ lớn, chuẩn hoá
//!    embedding.
//!
//! Nhiều luồng gọi `prepare` cho ảnh kế tiếp trong khi ảnh hiện tại đang suy luận, nên phần tiền
//! xử lý (nút cổ chai ở spike D4) chồng lên phần GPU.

use crate::embedding::{embedding_input, l2_normalize};
use crate::face::{DEFAULT_SCORE_THRESHOLD, DecodeError, Face, YunetInput, decode_yunet, yunet_input};
use crate::identity::{decode_identity, identity_input};
use crate::inpaint::{decode_inpaint, inpaint_input};
use crate::landmark::{
    BLENDSHAPES_OUTPUT, LANDMARKS_OUTPUT, PRESENCE_OUTPUT, blendshape_input, decode_blendshapes, decode_mesh,
    mesh_batch, mesh_eligible,
};
use crate::models::{
    FACE_BLENDSHAPES, FACE_IDENTITY, FACE_LANDMARKER, IMAGE_EMBEDDING, INPAINTER, ModelError, ModelSpec,
    SKIN_SEGMENTER, YUNET, resolve_model,
};
use crate::protocol::{InferBatch, LoadModel, ModelInfo, Tensor, TensorData, TensorSource};
use crate::quality::{GlobalQuality, face_sharpness, global_quality, luma};
use crate::skin::{
    SKIN_OUTPUT, SkinCoverage, Square, crop_faces, decode_person, decode_skin, person_input, skin_input,
};
use crate::supervisor::{AiError, Supervisor};
use image::{GrayImage, RgbImage};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

/// Tên đầu ra của model embedding.
const EMBEDDING_OUTPUT: &str = "embedding";
/// Số mặt tối đa chạy landmarker mỗi ảnh (lớn trước). Ảnh đám đông không cần mắt của mọi người:
/// chấm điểm chỉ dùng mặt chủ thể.
pub const MAX_MESH_FACES: usize = 8;
/// Cỡ lô cố định của landmarker (đệm 0 khi ít mặt hơn, xem [`mesh_batch`]).
pub const MESH_BATCH: usize = 4;
/// Mặt có diện tích dưới tỉ lệ này so với mặt lớn nhất thì không chạy landmarker.
const MESH_MIN_REL_AREA: f32 = 0.15;

/// Lỗi khi khởi động hoặc chạy phân tích.
#[derive(Debug, thiserror::Error)]
pub enum AnalyzeError {
    /// Thiếu file model hoặc file sai bản.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// Lỗi từ worker hoặc supervisor (sập, quá hạn, lỗi suy luận).
    #[error(transparent)]
    Ai(#[from] AiError),
    /// Đầu ra YuNet sai dạng.
    #[error(transparent)]
    Decode(#[from] DecodeError),
    /// Đầu ra model khác sai dạng.
    #[error("đầu ra model không hợp lệ: {0}")]
    Output(String),
}

/// Dữ liệu đã tiền xử lý của một ảnh, sẵn sàng gửi worker.
#[derive(Debug, Clone)]
pub struct Prepared {
    rgb: RgbImage,
    yunet: YunetInput,
    embedding: Tensor,
    gray: GrayImage,
    quality: GlobalQuality,
    prepare_ms: f64,
}

impl Prepared {
    /// Chỉ số chất lượng toàn ảnh đã đo ở pha tiền xử lý.
    pub fn quality(&self) -> &GlobalQuality {
        &self.quality
    }
}

/// Tiền xử lý một ảnh RGB 8-bit (thường là preview 2048 px đã xoay đúng chiều).
///
/// Giữ một bản sao ảnh (~8 MB với preview 2048 px) để cắt mặt cho landmarker sau khi đã có khung
/// mặt. Chi phí trên máy dev: ~30–50 ms với preview 2048 px. Không cần worker.
pub fn prepare(img: &RgbImage) -> Prepared {
    let t0 = Instant::now();
    let gray = luma(img);
    let quality = global_quality(&gray);
    let yunet = yunet_input(img);
    let embedding = embedding_input(img);
    Prepared {
        rgb: img.clone(),
        yunet,
        embedding,
        gray,
        quality,
        prepare_ms: t0.elapsed().as_secs_f64() * 1e3,
    }
}

/// Thời gian từng phần của một lần phân tích (ms).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisTimings {
    /// Pha [`prepare`].
    pub prepare_ms: f64,
    /// Gửi + suy luận YuNet + giải mã + độ nét trên mặt.
    pub faces_ms: f64,
    /// Cắt mặt + suy luận landmarker (một lô) + blendshape (từng mặt) cho các mặt đủ lớn.
    pub eyes_ms: f64,
    /// Gửi + suy luận embedding.
    pub embedding_ms: f64,
}

/// Kết quả phân tích một ảnh.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoAnalysis {
    /// Mặt tìm được (toạ độ chuẩn hoá 0..1), xếp theo độ tin cậy giảm dần, có độ nét từng mặt và
    /// trạng thái mắt (mặt đủ lớn).
    pub faces: Vec<Face>,
    /// Embedding ảnh đã chuẩn hoá L2.
    pub embedding: Vec<f32>,
    /// Chỉ số chất lượng toàn ảnh.
    pub quality: GlobalQuality,
    /// Thời gian từng phần.
    pub timings: AnalysisTimings,
}

/// Bộ phân tích: giữ [`Supervisor`] và tên vào/ra của các model đã nạp.
pub struct Analyzer {
    sup: Supervisor,
    models: Vec<ModelInfo>,
    yunet_input: String,
    mesh_input: String,
    blendshape_input: String,
    embedding_input: String,
    face_threshold: f32,
    model_dirs: Vec<PathBuf>,
    /// Tên các đầu vào của những model chỉ nạp khi cần, theo tên model; trống tới lần dùng đầu tiên.
    lazy_inputs: Mutex<HashMap<&'static str, Vec<String>>>,
}

impl Analyzer {
    /// Tìm, kiểm SHA-256 và nạp các model culling vào worker.
    ///
    /// - `sup`: supervisor đã khởi động.
    /// - `model_dirs`: thư mục tìm file model, theo thứ tự ưu tiên.
    ///
    /// Mất 0,3–2 s mở session DirectML: gọi một lần, giữ lại dùng cho cả phiên.
    ///
    /// # Errors
    /// [`AnalyzeError::Model`] khi thiếu/sai file; [`AnalyzeError::Ai`] khi worker không mở được.
    pub fn start(sup: Supervisor, model_dirs: &[PathBuf]) -> Result<Self, AnalyzeError> {
        let load = |spec: &ModelSpec| -> Result<ModelInfo, AnalyzeError> {
            let path = resolve_model(spec, model_dirs)?;
            Ok(sup.load_model(LoadModel {
                model: spec.name.to_string(),
                path,
            })?)
        };
        let yunet = load(&YUNET)?;
        let mesh = load(&FACE_LANDMARKER)?;
        let blend = load(&FACE_BLENDSHAPES)?;
        let embed = load(&IMAGE_EMBEDDING)?;
        let first_input = |m: &ModelInfo| {
            m.inputs
                .first()
                .map(|i| i.name.clone())
                .ok_or_else(|| AnalyzeError::Output(format!("{} không có đầu vào", m.model)))
        };
        for (m, name) in [
            (&mesh, LANDMARKS_OUTPUT),
            (&mesh, PRESENCE_OUTPUT),
            (&blend, BLENDSHAPES_OUTPUT),
            (&embed, EMBEDDING_OUTPUT),
        ] {
            if !m.outputs.iter().any(|o| o.name == name) {
                return Err(AnalyzeError::Output(format!("{} thiếu đầu ra {name}", m.model)));
            }
        }
        Ok(Self {
            yunet_input: first_input(&yunet)?,
            mesh_input: first_input(&mesh)?,
            blendshape_input: first_input(&blend)?,
            embedding_input: first_input(&embed)?,
            models: vec![yunet, mesh, blend, embed],
            sup,
            face_threshold: DEFAULT_SCORE_THRESHOLD,
            model_dirs: model_dirs.to_vec(),
            lazy_inputs: Mutex::default(),
        })
    }

    /// Supervisor bên dưới (đọc EP hiện tại, lịch sử sập, danh sách chặn).
    pub fn supervisor(&self) -> &Supervisor {
        &self.sup
    }

    /// Thông tin các model đã nạp lúc khởi động (EP, lý do hạ cấp, thời gian mở).
    pub fn models(&self) -> &[ModelInfo] {
        &self.models
    }

    /// `model_ref` của từng loại kết quả: `(mặt, embedding)`.
    pub fn model_refs() -> (String, String) {
        (Self::faces_model_ref(), IMAGE_EMBEDDING.model_ref())
    }

    /// `model_ref` của kết quả mặt: `yunet@2023mar+face-landmarker@v2+face-blendshapes@v2`. Kết
    /// quả mặt gồm cả trạng thái mắt, nên đổi một trong ba model thì kết quả cũ thành "cũ" và
    /// phân tích lại.
    pub fn faces_model_ref() -> String {
        format!(
            "{}+{}+{}",
            YUNET.model_ref(),
            FACE_LANDMARKER.model_ref(),
            FACE_BLENDSHAPES.model_ref()
        )
    }

    /// Suy luận trên dữ liệu đã [`prepare`] và ghép kết quả.
    ///
    /// Gọi được từ nhiều luồng; supervisor xếp các yêu cầu tuần tự. Nếu worker sập, supervisor
    /// tự hạ EP, nạp lại model và chạy lại yêu cầu (ADR-02).
    ///
    /// # Errors
    /// [`AnalyzeError::Ai`] (kể cả sập trên CPU), [`AnalyzeError::Decode`], [`AnalyzeError::Output`].
    pub fn analyze(&self, prepared: Prepared) -> Result<PhotoAnalysis, AnalyzeError> {
        let Prepared {
            rgb,
            mut yunet,
            embedding,
            gray,
            quality,
            prepare_ms,
        } = prepared;

        let t0 = Instant::now();
        // Chuyển tensor (~4,9 MB) vào yêu cầu thay vì clone; giải mã chỉ cần tỉ lệ và kích thước.
        let tensor = std::mem::replace(&mut yunet.tensor, Tensor::f32(Vec::new(), Vec::new()));
        let out = self.sup.infer(InferBatch {
            model: YUNET.name.to_string(),
            inputs: vec![(self.yunet_input.clone(), TensorSource::Inline { tensor })],
        })?;
        let mut faces = decode_yunet(
            |n| out.outputs.iter().find(|o| o.name == n).map(|o| &o.tensor),
            &yunet,
            self.face_threshold,
        )?;
        for f in &mut faces {
            f.sharpness = face_sharpness(&gray, &f.bbox);
        }
        let faces_ms = t0.elapsed().as_secs_f64() * 1e3;

        let t_eyes = Instant::now();
        // Mặt cho landmarker: đủ lớn, không quá nhỏ so với mặt lớn nhất (khách ở nền không bao
        // giờ là chủ thể, 05 §4.3), lớn trước, tối đa MAX_MESH_FACES.
        let dims = rgb.dimensions();
        let max_area = faces.iter().map(Face::area).fold(0.0, f32::max);
        let mut picked: Vec<usize> = (0..faces.len())
            .filter(|&i| mesh_eligible(&faces[i], dims) && faces[i].area() >= MESH_MIN_REL_AREA * max_area)
            .collect();
        picked.sort_by(|&a, &b| faces[b].area().total_cmp(&faces[a].area()));
        picked.truncate(MAX_MESH_FACES);
        for chunk in picked.chunks(MESH_BATCH) {
            let refs: Vec<&Face> = chunk.iter().map(|&i| &faces[i]).collect();
            let batch = mesh_batch(&rgb, &refs, MESH_BATCH);
            let out = self.sup.infer(InferBatch {
                model: FACE_LANDMARKER.name.to_string(),
                inputs: vec![(self.mesh_input.clone(), TensorSource::Inline { tensor: batch.tensor })],
            })?;
            let meshes = decode_mesh(
                |n| out.outputs.iter().find(|o| o.name == n).map(|o| &o.tensor),
                MESH_BATCH,
            )?;
            for ((&i, mesh), roll) in chunk.iter().zip(&meshes).zip(batch.rolls) {
                let out = self.sup.infer(InferBatch {
                    model: FACE_BLENDSHAPES.name.to_string(),
                    inputs: vec![(
                        self.blendshape_input.clone(),
                        TensorSource::Inline {
                            tensor: blendshape_input(mesh),
                        },
                    )],
                })?;
                let eyes = decode_blendshapes(
                    |n| out.outputs.iter().find(|o| o.name == n).map(|o| &o.tensor),
                    mesh.presence,
                    roll,
                )?;
                faces[i].eyes = Some(eyes);
            }
        }
        drop(rgb);
        let eyes_ms = t_eyes.elapsed().as_secs_f64() * 1e3;

        let t1 = Instant::now();
        let embedding = self.embed(embedding)?;
        let embedding_ms = t1.elapsed().as_secs_f64() * 1e3;

        Ok(PhotoAnalysis {
            faces,
            embedding,
            quality,
            timings: AnalysisTimings {
                prepare_ms,
                faces_ms,
                eyes_ms,
                embedding_ms,
            },
        })
    }

    /// Tìm vùng da của một ảnh: một lượt cho cả ảnh rồi một lượt cho từng mặt đủ lớn, tối đa
    /// [`crate::MAX_SKIN_FACES`].
    ///
    /// - `img`: ảnh sRGB 8-bit đã xoay đúng chiều, cạnh dài khoảng 2048 px.
    /// - `faces`: các mặt trong chính ảnh đó (toạ độ chuẩn hoá).
    ///
    /// Lần gọi đầu nạp thêm model (16 MB), nên thiếu model này không cản trở culling.
    ///
    /// # Errors
    /// [`AnalyzeError::Model`] khi thiếu file model; [`AnalyzeError::Ai`], [`AnalyzeError::Output`].
    pub fn segment_skin(&self, img: &RgbImage, faces: &[Face]) -> Result<SkinCoverage, AnalyzeError> {
        let run = |at: Square| -> Result<Vec<f32>, AnalyzeError> {
            decode_skin(&self.segment(skin_input(img, at))?).map_err(AnalyzeError::Output)
        };
        let (w, h) = img.dimensions();
        let mut coverage = SkinCoverage::new(w, h, run(Square::whole(w, h))?);
        for face in crop_faces(faces) {
            let at = Square::around(face, w, h);
            coverage.push(at, run(at)?);
        }
        Ok(coverage)
    }

    /// Xác suất là người (cả tóc, quần áo, đồ cầm tay) của từng điểm trong một ảnh vuông cạnh
    /// [`crate::PERSON_EDGE`].
    ///
    /// - `rgb`: ảnh sRGB 0..=1 theo hàng; chỗ nằm ngoài ảnh thật để đen.
    ///
    /// Lần gọi đầu nạp thêm model (16 MB).
    ///
    /// # Errors
    /// [`AnalyzeError::Model`] khi thiếu file model; [`AnalyzeError::Ai`], [`AnalyzeError::Output`].
    ///
    /// # Panics
    /// Khi `rgb` không đủ `PERSON_EDGE²` điểm.
    pub fn segment_person(&self, rgb: &[[f32; 3]]) -> Result<Vec<f32>, AnalyzeError> {
        decode_person(&self.segment(person_input(rgb))?).map_err(AnalyzeError::Output)
    }

    /// Chạy model tách da và người trên một khung; trả logit của các lớp.
    fn segment(&self, tensor: Tensor) -> Result<Tensor, AnalyzeError> {
        let names = self.lazy_model(&SKIN_SEGMENTER)?;
        let input = names.first();
        let input = input.ok_or_else(|| AnalyzeError::Output(format!("{} không có đầu vào", SKIN_SEGMENTER.name)))?;
        let out = self.sup.infer(InferBatch {
            model: SKIN_SEGMENTER.name.to_string(),
            inputs: vec![(input.clone(), TensorSource::Inline { tensor })],
        })?;
        let grid = out.outputs.into_iter().find(|o| o.name == SKIN_OUTPUT);
        let grid = grid.ok_or_else(|| AnalyzeError::Output(format!("thiếu {SKIN_OUTPUT}")))?;
        Ok(grid.tensor)
    }

    /// Dựng lại các điểm bị che của một ảnh vuông cạnh [`crate::INPAINT_EDGE`] bằng LaMa.
    ///
    /// - `rgb`: ảnh sRGB 0..=1 theo hàng; nội dung ở chỗ bị che không ảnh hưởng tới kết quả.
    /// - `hole`: `true` ở điểm cần dựng lại.
    ///
    /// Trả ảnh cùng cỡ; chỉ những điểm bị che là đáng dùng. Lần gọi đầu nạp thêm model (208 MB, vài giây).
    ///
    /// # Errors
    /// [`AnalyzeError::Model`] khi thiếu file model; [`AnalyzeError::Ai`], [`AnalyzeError::Output`].
    ///
    /// # Panics
    /// Khi `rgb` hoặc `hole` không đủ `INPAINT_EDGE²` điểm.
    pub fn inpaint(&self, rgb: &[[f32; 3]], hole: &[bool]) -> Result<Vec<[f32; 3]>, AnalyzeError> {
        let names = self.lazy_model(&INPAINTER)?;
        let [image, mask] = names.as_slice() else {
            return Err(AnalyzeError::Output(format!("{} phải có hai đầu vào", INPAINTER.name)));
        };
        let (pixels, holes) = inpaint_input(rgb, hole);
        let out = self.sup.infer(InferBatch {
            model: INPAINTER.name.to_string(),
            inputs: vec![
                (image.clone(), TensorSource::Inline { tensor: pixels }),
                (mask.clone(), TensorSource::Inline { tensor: holes }),
            ],
        })?;
        let first = out.outputs.first();
        let first = first.ok_or_else(|| AnalyzeError::Output(format!("{} không có đầu ra", INPAINTER.name)))?;
        decode_inpaint(&first.tensor).map_err(AnalyzeError::Output)
    }

    /// Vector nhận diện (512 chiều, chuẩn hoá L2) của từng mặt, để biết hai mặt có phải cùng một người.
    ///
    /// - `img`: ảnh sRGB 8-bit đã xoay đúng chiều; `faces`: các mặt trong chính ảnh đó.
    ///
    /// Khoảng 20 ms mỗi mặt trên GTX 1650 Ti, 90 ms trên CPU của máy dev. Lần gọi đầu nạp thêm model (130 MB).
    ///
    /// # Errors
    /// [`AnalyzeError::Model`] khi thiếu file model; [`AnalyzeError::Ai`], [`AnalyzeError::Output`].
    pub fn identify(&self, img: &RgbImage, faces: &[&Face]) -> Result<Vec<Vec<f32>>, AnalyzeError> {
        if faces.is_empty() {
            return Ok(Vec::new());
        }
        let missing = |what| AnalyzeError::Output(format!("{} không có {what}", FACE_IDENTITY.name));
        let names = self.lazy_model(&FACE_IDENTITY)?;
        let input = names.first().ok_or_else(|| missing("đầu vào"))?;
        let one = |face: &&Face| {
            let tensor = identity_input(img, face);
            let out = self.sup.infer(InferBatch {
                model: FACE_IDENTITY.name.to_string(),
                inputs: vec![(input.clone(), TensorSource::Inline { tensor })],
            })?;
            let first = out.outputs.into_iter().next().ok_or_else(|| missing("đầu ra"))?;
            decode_identity(first.tensor).map_err(AnalyzeError::Output)
        };
        faces.iter().map(one).collect()
    }

    /// Nạp model chỉ dùng khi cần, nếu chưa nạp; trả tên các đầu vào của nó.
    fn lazy_model(&self, spec: &ModelSpec) -> Result<Vec<String>, AnalyzeError> {
        let mut known = self.lazy_inputs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(names) = known.get(spec.name) {
            return Ok(names.clone());
        }
        let info = self.sup.load_model(LoadModel {
            model: spec.name.to_string(),
            path: resolve_model(spec, &self.model_dirs)?,
        })?;
        let names: Vec<String> = info.inputs.into_iter().map(|i| i.name).collect();
        known.insert(spec.name, names.clone());
        Ok(names)
    }

    /// Chỉ tính embedding (chuẩn hoá L2) từ tensor của [`embedding_input`]. Dùng khi ảnh đã có kết
    /// quả mặt và độ nét còn hợp lệ, chỉ thiếu embedding (vd. vừa đổi model embedding).
    ///
    /// # Errors
    /// [`AnalyzeError::Ai`] (kể cả sập trên CPU), [`AnalyzeError::Output`].
    pub fn embed(&self, tensor: Tensor) -> Result<Vec<f32>, AnalyzeError> {
        let out = self.sup.infer(InferBatch {
            model: IMAGE_EMBEDDING.name.to_string(),
            inputs: vec![(self.embedding_input.clone(), TensorSource::Inline { tensor })],
        })?;
        let emb = out
            .outputs
            .into_iter()
            .find(|o| o.name == EMBEDDING_OUTPUT)
            .ok_or_else(|| AnalyzeError::Output(format!("thiếu {EMBEDDING_OUTPUT}")))?;
        let TensorData::F32(mut embedding) = emb.tensor.data else {
            return Err(AnalyzeError::Output(format!("{EMBEDDING_OUTPUT} không phải f32")));
        };
        if embedding.is_empty() {
            return Err(AnalyzeError::Output(format!("{EMBEDDING_OUTPUT} rỗng")));
        }
        l2_normalize(&mut embedding);
        Ok(embedding)
    }
}
