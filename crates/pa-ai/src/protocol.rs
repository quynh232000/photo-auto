//! Giao thức RPC giữa tiến trình chính và `pa-ai-worker` (01-architecture: "khung độ dài +
//! MessagePack" qua stdin/stdout).
//!
//! **Khung:** 4 byte độ dài (u32 little-endian) + thân MessagePack ([`write_frame`],
//! [`read_frame`]); thân tối đa [`MAX_FRAME_BYTES`]. Worker chỉ ghi khung lên stdout; log đi
//! stderr.
//!
//! **Luồng:** worker vừa chạy gửi ngay [`Response::Hello`] (id 0). Sau đó mỗi [`Request`] nhận
//! đúng một [`Response`] cùng `id`, theo thứ tự (một yêu cầu tại một thời điểm: lớp tài nguyên
//! `gpu` chỉ có một hàng đợi, 05 §9).
//!
//! **Dữ liệu ảnh:** tensor nhỏ đi thẳng trong khung ([`TensorSource::Inline`]); tensor lớn ghi ra
//! file tạm và chỉ gửi đường dẫn ([`TensorSource::File`]), không đẩy dữ liệu lớn qua pipe.
//!
//! Đổi giao thức theo hướng không tương thích thì tăng [`PROTOCOL_VERSION`]; supervisor từ chối
//! worker khác phiên bản.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;

/// Phiên bản giao thức. Supervisor và worker phải trùng nhau.
pub const PROTOCOL_VERSION: u32 = 2;

/// Kích thước thân khung tối đa (byte). Tensor lớn hơn phải đi qua [`TensorSource::File`].
pub const MAX_FRAME_BYTES: usize = 64 << 20;

/// Execution provider của ONNX Runtime mà một worker chạy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExecutionProvider {
    /// CPU (luôn có, là đích hạ cấp cuối cùng).
    Cpu,
    /// DirectML (Windows) trên GPU số `device_id` theo thứ tự DXGI ([`AdapterInfo::index`]).
    DirectMl {
        /// Chỉ số adapter DXGI.
        device_id: u32,
    },
    /// CoreML (macOS).
    CoreMl,
}

impl ExecutionProvider {
    /// Dạng tham số dòng lệnh của worker: `cpu`, `dml:<n>`, `coreml`.
    pub fn to_arg(self) -> String {
        match self {
            Self::Cpu => "cpu".to_string(),
            Self::DirectMl { device_id } => format!("dml:{device_id}"),
            Self::CoreMl => "coreml".to_string(),
        }
    }

    /// Đọc dạng tham số dòng lệnh ([`Self::to_arg`]); `None` nếu không hiểu.
    pub fn from_arg(s: &str) -> Option<Self> {
        match s {
            "cpu" => Some(Self::Cpu),
            "coreml" => Some(Self::CoreMl),
            _ => s
                .strip_prefix("dml:")
                .and_then(|n| n.parse().ok())
                .map(|device_id| Self::DirectMl { device_id }),
        }
    }
}

impl std::fmt::Display for ExecutionProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cpu => f.write_str("CPU"),
            Self::DirectMl { device_id } => write!(f, "DirectML #{device_id}"),
            Self::CoreMl => f.write_str("CoreML"),
        }
    }
}

/// Một GPU theo thứ tự DXGI (Windows), do worker liệt kê.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterInfo {
    /// Chỉ số DXGI (cũng là `device_id` của DirectML).
    pub index: u32,
    /// Tên hiển thị (vd. "NVIDIA GeForce GTX 1650 Ti").
    pub name: String,
    /// PCI vendor id (0x10DE NVIDIA, 0x1002 AMD, 0x8086 Intel).
    pub vendor_id: u32,
    /// PCI device id.
    pub device_id: u32,
    /// VRAM riêng (byte).
    pub dedicated_vram: u64,
    /// Adapter phần mềm (Microsoft Basic Render Driver).
    pub software: bool,
}

impl AdapterInfo {
    /// Khoá ổn định qua các lần khởi động (chỉ số DXGI có thể đổi): `vendor:device:tên`. Dùng cho
    /// danh sách chặn EP.
    pub fn key(&self) -> String {
        format!("{:04x}:{:04x}:{}", self.vendor_id, self.device_id, self.name)
    }
}

/// Thông điệp chào worker gửi ngay khi khởi động (id 0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    /// [`PROTOCOL_VERSION`] của worker.
    pub protocol_version: u32,
    /// Phiên bản crate worker.
    pub worker_version: String,
    /// EP worker này được giao (tham số `--ep`).
    pub ep: ExecutionProvider,
    /// EP được biên dịch vào worker (vd. `["cpu", "directml"]`).
    pub compiled_eps: Vec<String>,
    /// GPU liệt kê được (rỗng ngoài Windows).
    pub adapters: Vec<AdapterInfo>,
}

/// Kiểu phần tử tensor được hỗ trợ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DType {
    /// `f32`.
    F32,
    /// `u8`.
    U8,
    /// `i64`.
    I64,
}

impl DType {
    /// Số byte mỗi phần tử.
    pub fn size(self) -> usize {
        match self {
            Self::F32 => 4,
            Self::U8 => 1,
            Self::I64 => 8,
        }
    }
}

/// Dữ liệu tensor theo kiểu phần tử.
///
/// Mọi kiểu đều ghi thành một khối bin MessagePack (little-endian) thay vì mảng số: tensor
/// YuNet 1,2 triệu phần tử tốn ~18 ms mỗi chiều khi ghi từng số, ~1 ms khi ghi khối byte
/// (giao thức v2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "dtype", content = "values", rename_all = "camelCase")]
pub enum TensorData {
    /// Mảng `f32`.
    F32(#[serde(with = "serde_le")] Vec<f32>),
    /// Mảng `u8`.
    U8(#[serde(with = "serde_bytes_compat")] Vec<u8>),
    /// Mảng `i64`.
    I64(#[serde(with = "serde_le")] Vec<i64>),
}

impl TensorData {
    /// Kiểu phần tử.
    pub fn dtype(&self) -> DType {
        match self {
            Self::F32(_) => DType::F32,
            Self::U8(_) => DType::U8,
            Self::I64(_) => DType::I64,
        }
    }

    /// Số phần tử.
    pub fn len(&self) -> usize {
        match self {
            Self::F32(v) => v.len(),
            Self::U8(v) => v.len(),
            Self::I64(v) => v.len(),
        }
    }

    /// Không có phần tử nào.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// `Vec<u8>` ghi dạng bin của MessagePack (gọn hơn mảng số nguyên) mà không cần `serde_bytes`.
mod serde_bytes_compat {
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Vec<u8>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("byte array")
            }
            fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
                Ok(v.to_vec())
            }
            fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> Result<Self::Value, E> {
                Ok(v)
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(b) = seq.next_element::<u8>()? {
                    out.push(b);
                }
                Ok(out)
            }
        }
        d.deserialize_byte_buf(V)
    }
}

/// Số có thể ghi/đọc little-endian, dùng cho [`serde_le`].
trait LeNum: Copy {
    /// Số byte mỗi phần tử.
    const SIZE: usize;
    /// Nối byte little-endian vào `out`.
    fn put(self, out: &mut Vec<u8>);
    /// Đọc từ đúng `SIZE` byte.
    fn get(b: &[u8]) -> Self;
}

impl LeNum for f32 {
    const SIZE: usize = 4;
    fn put(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
    fn get(b: &[u8]) -> Self {
        Self::from_le_bytes([b[0], b[1], b[2], b[3]])
    }
}

impl LeNum for i64 {
    const SIZE: usize = 8;
    fn put(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
    fn get(b: &[u8]) -> Self {
        let mut a = [0u8; 8];
        a.copy_from_slice(&b[..8]);
        Self::from_le_bytes(a)
    }
}

/// `Vec<f32>` / `Vec<i64>` ghi thành một khối bin little-endian.
mod serde_le {
    use super::LeNum;
    use serde::{Deserializer, Serializer};
    use std::marker::PhantomData;

    pub fn serialize<T: LeNum, S: Serializer>(v: &[T], s: S) -> Result<S::Ok, S::Error> {
        let mut buf = Vec::with_capacity(v.len() * T::SIZE);
        for x in v {
            x.put(&mut buf);
        }
        s.serialize_bytes(&buf)
    }

    pub fn deserialize<'de, T: LeNum, D: Deserializer<'de>>(d: D) -> Result<Vec<T>, D::Error> {
        struct V<T>(PhantomData<T>);
        impl<'de, T: LeNum> serde::de::Visitor<'de> for V<T> {
            type Value = Vec<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "khối byte little-endian, bội số của {}", T::SIZE)
            }
            fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
                if !v.len().is_multiple_of(T::SIZE) {
                    return Err(E::invalid_length(v.len(), &self));
                }
                Ok(v.chunks_exact(T::SIZE).map(T::get).collect())
            }
            fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> Result<Self::Value, E> {
                self.visit_bytes(&v)
            }
        }
        d.deserialize_byte_buf(V(PhantomData))
    }
}

/// Tensor có hình dạng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tensor {
    /// Kích thước từng chiều (vd. NCHW).
    pub shape: Vec<i64>,
    /// Dữ liệu phẳng, chiều cuối chạy nhanh nhất.
    pub data: TensorData,
}

impl Tensor {
    /// Tạo tensor `f32`.
    pub fn f32(shape: Vec<i64>, values: Vec<f32>) -> Self {
        Self {
            shape,
            data: TensorData::F32(values),
        }
    }
}

/// Nguồn của một tensor đầu vào.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TensorSource {
    /// Dữ liệu nằm trong khung (tensor nhỏ).
    Inline {
        /// Tensor.
        tensor: Tensor,
    },
    /// Dữ liệu thô little-endian trong file tạm do tiến trình chính ghi (tensor lớn). Worker chỉ
    /// đọc, không xoá.
    File {
        /// Đường dẫn file.
        path: PathBuf,
        /// Kích thước từng chiều.
        shape: Vec<i64>,
        /// Kiểu phần tử.
        dtype: DType,
    },
}

/// Yêu cầu nạp model ONNX.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadModel {
    /// Tên định danh do tiến trình chính đặt (vd. `yunet@2023mar`), dùng ở các yêu cầu sau.
    pub model: String,
    /// Đường dẫn file `.onnx`.
    pub path: PathBuf,
}

/// Mô tả một đầu vào/đầu ra của model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IoSpec {
    /// Tên trong đồ thị ONNX.
    pub name: String,
    /// Kiểu phần tử (`None` nếu không phải tensor hoặc kiểu chưa hỗ trợ).
    pub dtype: Option<DType>,
    /// Kích thước; `-1` = chiều động.
    pub shape: Vec<i64>,
}

/// Kết quả nạp model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    /// Tên định danh của model.
    pub model: String,
    /// EP thực sự chạy model (có thể là CPU nếu EP của worker lỗi mềm).
    pub ep: ExecutionProvider,
    /// Lý do hạ về CPU khi mở trên EP của worker thất bại (lỗi mềm, ADR-02).
    pub fallback_reason: Option<String>,
    /// Thời gian mở session (ms).
    pub open_ms: f64,
    /// Các đầu vào.
    pub inputs: Vec<IoSpec>,
    /// Các đầu ra.
    pub outputs: Vec<IoSpec>,
}

/// Yêu cầu chạy model một lần.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferBatch {
    /// Model đã nạp.
    pub model: String,
    /// Đầu vào theo tên.
    pub inputs: Vec<(String, TensorSource)>,
}

/// Một đầu ra có tên.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedTensor {
    /// Tên đầu ra trong đồ thị.
    pub name: String,
    /// Giá trị.
    pub tensor: Tensor,
}

/// Kết quả chạy model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InferOutput {
    /// Đầu ra kiểu tensor hỗ trợ được (bỏ qua đầu ra khác kiểu).
    pub outputs: Vec<NamedTensor>,
    /// Thời gian chạy trong worker (ms), không tính đọc khung.
    pub run_ms: f64,
}

/// Trạng thái worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthInfo {
    /// EP của worker.
    pub ep: ExecutionProvider,
    /// Model đang nạp.
    pub models: Vec<String>,
}

/// Yêu cầu gửi worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Request {
    /// Hỏi trạng thái.
    Health,
    /// Nạp model (mở session một lần rồi giữ: DirectML mất 0,3–1,3 s để mở, ADR-02).
    LoadModel(LoadModel),
    /// Chạy model.
    InferBatch(InferBatch),
    /// Giải phóng model.
    Unload {
        /// Tên model.
        model: String,
    },
    /// Thoát gọn (worker trả [`Response::Bye`] rồi kết thúc).
    Shutdown,
    /// Chỉ cho test: worker `abort()` để giả lập driver sập. Worker từ chối nếu không có biến
    /// môi trường [`TEST_OPS_ENV`].
    TestAbort,
}

/// Biến môi trường bật [`Request::TestAbort`] trong worker (chỉ dùng trong test).
pub const TEST_OPS_ENV: &str = "PA_AI_WORKER_TEST_OPS";

/// Loại lỗi worker trả về (lỗi không làm worker chết).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorkerErrorKind {
    /// Yêu cầu sai (model chưa nạp, sai tên đầu vào, sai kích thước…).
    BadRequest,
    /// Không mở được model, kể cả trên CPU (file hỏng, thiếu).
    ModelLoad,
    /// ONNX Runtime báo lỗi khi chạy.
    Inference,
    /// Thao tác không hỗ trợ ở bản worker này.
    Unsupported,
}

/// Lỗi trả về trong [`Response::Error`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{kind:?}: {message}")]
pub struct WorkerError {
    /// Loại lỗi.
    pub kind: WorkerErrorKind,
    /// Thông điệp.
    pub message: String,
}

/// Phản hồi của worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Response {
    /// Chào khi khởi động.
    Hello(Hello),
    /// Trả lời [`Request::Health`].
    Health(HealthInfo),
    /// Trả lời [`Request::LoadModel`].
    ModelLoaded(ModelInfo),
    /// Trả lời [`Request::InferBatch`].
    Inferred(InferOutput),
    /// Trả lời [`Request::Unload`].
    Unloaded,
    /// Trả lời [`Request::Shutdown`].
    Bye,
    /// Yêu cầu lỗi; worker vẫn sống.
    Error(WorkerError),
}

/// Bọc thông điệp kèm id yêu cầu (phản hồi mang id của yêu cầu; Hello có id 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope<T> {
    /// Id yêu cầu, tăng dần từ 1.
    pub id: u64,
    /// Nội dung.
    pub body: T,
}

/// Ghi một khung (độ dài u32 LE + MessagePack) và flush.
///
/// # Errors
/// Lỗi I/O, lỗi tuần tự hoá, hoặc thân vượt [`MAX_FRAME_BYTES`] (`InvalidData`).
pub fn write_frame<T: Serialize, W: Write>(w: &mut W, msg: &T) -> io::Result<()> {
    let body = rmp_serde::to_vec_named(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("khung {} byte vượt giới hạn {MAX_FRAME_BYTES}", body.len()),
        ));
    }
    w.write_all(&(body.len() as u32).to_le_bytes())?;
    w.write_all(&body)?;
    w.flush()
}

/// Đọc một khung. `Ok(None)` khi đầu kia đóng pipe đúng ranh giới khung (EOF sạch).
///
/// # Errors
/// Lỗi I/O, EOF giữa khung (`UnexpectedEof`), khung quá lớn hoặc không giải mã được
/// (`InvalidData`).
pub fn read_frame<T: for<'de> Deserialize<'de>, R: Read>(r: &mut R) -> io::Result<Option<T>> {
    let mut len = [0u8; 4];
    let mut got = 0;
    while got < 4 {
        match r.read(&mut len[got..])? {
            0 if got == 0 => return Ok(None),
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => got += n,
        }
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("khung {len} byte vượt giới hạn {MAX_FRAME_BYTES}"),
        ));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    rmp_serde::from_slice(&body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ep_arg_round_trip() {
        for ep in [
            ExecutionProvider::Cpu,
            ExecutionProvider::CoreMl,
            ExecutionProvider::DirectMl { device_id: 3 },
        ] {
            assert_eq!(ExecutionProvider::from_arg(&ep.to_arg()), Some(ep));
        }
        assert_eq!(ExecutionProvider::from_arg("dml:x"), None);
        assert_eq!(ExecutionProvider::from_arg("cuda"), None);
    }

    /// Nhiều khung liên tiếp đọc lại đúng; EOF sạch trả `None`, EOF giữa khung là lỗi.
    #[test]
    fn frames_round_trip() {
        let req = Envelope {
            id: 7,
            body: Request::InferBatch(InferBatch {
                model: "yunet".into(),
                inputs: vec![
                    (
                        "input".into(),
                        TensorSource::Inline {
                            tensor: Tensor::f32(vec![1, 3, 2, 2], (0..12).map(|i| i as f32 * 0.5).collect()),
                        },
                    ),
                    (
                        "mask".into(),
                        TensorSource::Inline {
                            tensor: Tensor {
                                shape: vec![4],
                                data: TensorData::U8(vec![0, 1, 254, 255]),
                            },
                        },
                    ),
                    (
                        "big".into(),
                        TensorSource::File {
                            path: PathBuf::from("D:/tạm/ảnh.bin"),
                            shape: vec![1, 3, 640, 640],
                            dtype: DType::F32,
                        },
                    ),
                ],
            }),
        };
        let bye: Envelope<Response> = Envelope {
            id: 8,
            body: Response::Bye,
        };
        let mut buf = Vec::new();
        write_frame(&mut buf, &req).expect("ghi");
        write_frame(&mut buf, &bye).expect("ghi");

        let mut r = buf.as_slice();
        let got: Envelope<Request> = read_frame(&mut r).expect("đọc").expect("có khung");
        assert_eq!(got, req);
        let got: Envelope<Response> = read_frame(&mut r).expect("đọc").expect("có khung");
        assert_eq!(got, bye);
        assert!(read_frame::<Envelope<Response>, _>(&mut r).expect("eof").is_none());

        let mut cut = &buf[..buf.len() - 3];
        let _: Option<Envelope<Request>> = read_frame(&mut cut).expect("khung đầu");
        assert_eq!(
            read_frame::<Envelope<Response>, _>(&mut cut).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    /// `u8` đi dạng bin của MessagePack: gọn ~1 byte/phần tử.
    #[test]
    fn u8_tensor_is_compact() {
        let t = Tensor {
            shape: vec![4096],
            data: TensorData::U8(vec![200; 4096]),
        };
        let bytes = rmp_serde::to_vec_named(&t).expect("encode");
        assert!(bytes.len() < 4096 + 64, "{} byte", bytes.len());
    }

    #[test]
    fn oversized_frame_is_rejected() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_le_bytes());
        let err = read_frame::<Envelope<Request>, _>(&mut buf.as_slice()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
