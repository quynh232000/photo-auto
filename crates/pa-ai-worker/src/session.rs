//! Xử lý yêu cầu trong worker: giữ session ONNX Runtime theo tên model, mở trên EP được giao
//! (hạ về CPU khi lỗi mềm), chạy model và đổi tensor giữa giao thức và `ort`.

use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor as OrtTensor, TensorElementType};
use pa_ai::protocol::{
    DType, ExecutionProvider, HealthInfo, InferBatch, InferOutput, IoSpec, LoadModel, ModelInfo, NamedTensor, Request,
    Response, TEST_OPS_ENV, Tensor, TensorData, TensorSource, WorkerError, WorkerErrorKind,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

/// Đổi lỗi bất kỳ sang chuỗi.
fn s<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Dựng phản hồi lỗi.
fn err(kind: WorkerErrorKind, message: impl Into<String>) -> Response {
    Response::Error(WorkerError {
        kind,
        message: message.into(),
    })
}

/// Một model đã nạp.
struct Loaded {
    session: Session,
}

/// Trạng thái worker: môi trường ORT, EP được giao, các session đang mở.
pub struct Worker {
    env: Environment,
    ep: ExecutionProvider,
    models: BTreeMap<String, Loaded>,
}

impl Worker {
    /// Khởi tạo môi trường ONNX Runtime.
    ///
    /// # Errors
    /// Không nạp được thư viện ONNX Runtime.
    pub fn new(ep: ExecutionProvider) -> Result<Self, String> {
        let env = ort::init().with_name("pa-ai-worker").build().map_err(s)?;
        Ok(Self {
            env,
            ep,
            models: BTreeMap::new(),
        })
    }

    /// Xử lý một yêu cầu. Không bao giờ panic vì lỗi của yêu cầu: lỗi trả về [`Response::Error`].
    pub fn handle(&mut self, req: Request) -> Response {
        match req {
            Request::Health => Response::Health(HealthInfo {
                ep: self.ep,
                models: self.models.keys().cloned().collect(),
            }),
            Request::LoadModel(lm) => self.load(lm),
            Request::InferBatch(b) => self.infer(b),
            Request::Unload { model } => {
                self.models.remove(&model);
                Response::Unloaded
            }
            Request::Shutdown => {
                self.models.clear();
                Response::Bye
            }
            Request::TestAbort => {
                if std::env::var_os(TEST_OPS_ENV).is_some() {
                    eprintln!("pa-ai-worker: TestAbort, giả lập driver sập");
                    std::process::abort();
                }
                err(WorkerErrorKind::Unsupported, "TestAbort chỉ bật khi chạy test")
            }
        }
    }

    /// Nạp model trên EP của worker; lỗi mềm thì mở lại trên CPU.
    fn load(&mut self, lm: LoadModel) -> Response {
        let t = Instant::now();
        let (session, ep, fallback_reason) = match open(&self.env, &lm.path, self.ep) {
            Ok(sess) => (sess, self.ep, None),
            Err(e) if self.ep != ExecutionProvider::Cpu => {
                eprintln!("pa-ai-worker: {} lỗi trên {}, hạ về CPU: {e}", lm.model, self.ep);
                match open(&self.env, &lm.path, ExecutionProvider::Cpu) {
                    Ok(sess) => (sess, ExecutionProvider::Cpu, Some(e)),
                    Err(cpu) => {
                        return err(
                            WorkerErrorKind::ModelLoad,
                            format!("{}: {cpu} (trên {}: {e})", lm.path.display(), self.ep),
                        );
                    }
                }
            }
            Err(e) => return err(WorkerErrorKind::ModelLoad, format!("{}: {e}", lm.path.display())),
        };
        let open_ms = t.elapsed().as_secs_f64() * 1000.0;
        let spec = |o: &ort::value::Outlet| IoSpec {
            name: o.name().to_string(),
            dtype: o.dtype().tensor_type().and_then(dtype_of),
            shape: o.dtype().tensor_shape().map(|sh| sh.to_vec()).unwrap_or_default(),
        };
        let info = ModelInfo {
            model: lm.model.clone(),
            ep,
            fallback_reason,
            open_ms,
            inputs: session.inputs().iter().map(spec).collect(),
            outputs: session.outputs().iter().map(spec).collect(),
        };
        self.models.insert(lm.model, Loaded { session });
        Response::ModelLoaded(info)
    }

    /// Chạy model với các đầu vào có tên.
    fn infer(&mut self, b: InferBatch) -> Response {
        let Some(loaded) = self.models.get_mut(&b.model) else {
            return err(WorkerErrorKind::BadRequest, format!("model chưa nạp: {}", b.model));
        };
        let mut inputs: Vec<(String, SessionInputValue<'static>)> = Vec::with_capacity(b.inputs.len());
        for (name, src) in b.inputs {
            let tensor = match materialize(src) {
                Ok(t) => t,
                Err(e) => return err(WorkerErrorKind::BadRequest, format!("đầu vào {name}: {e}")),
            };
            match to_ort(tensor) {
                Ok(v) => inputs.push((name, v.into())),
                Err(e) => return err(WorkerErrorKind::BadRequest, format!("đầu vào {name}: {e}")),
            }
        }
        let t = Instant::now();
        let outputs = match loaded.session.run(inputs) {
            Ok(o) => o,
            Err(e) => return err(WorkerErrorKind::Inference, s(e)),
        };
        let run_ms = t.elapsed().as_secs_f64() * 1000.0;
        let outputs = outputs
            .iter()
            .filter_map(|(name, value)| {
                from_ort(&value).map(|tensor| NamedTensor {
                    name: name.to_string(),
                    tensor,
                })
            })
            .collect();
        Response::Inferred(InferOutput { outputs, run_ms })
    }
}

/// Mở session cho `path` trên đúng `ep`, không hạ cấp. EP GPU đăng ký kiểu `error_on_failure`
/// để biết chắc EP nào đang chạy thật (spike D4).
fn open(env: &Environment, path: &Path, ep: ExecutionProvider) -> Result<Session, String> {
    let mut b = Session::builder(env)
        .map_err(s)?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(s)?;
    match ep {
        ExecutionProvider::Cpu => {}
        ExecutionProvider::DirectMl { device_id } => {
            #[cfg(windows)]
            {
                let id = i32::try_from(device_id).map_err(s)?;
                // DirectML yêu cầu (tài liệu ORT): tắt memory pattern, chạy tuần tự.
                b = b
                    .with_memory_pattern(false)
                    .map_err(s)?
                    .with_parallel_execution(false)
                    .map_err(s)?
                    .with_execution_providers([ort::ep::DirectML::default()
                        .with_device_id(id)
                        .build()
                        .error_on_failure()])
                    .map_err(s)?;
            }
            #[cfg(not(windows))]
            return Err(format!("bản worker này không có DirectML (thiết bị {device_id})"));
        }
        ExecutionProvider::CoreMl => {
            #[cfg(target_os = "macos")]
            {
                b = b
                    .with_execution_providers([ort::ep::CoreML::default().build().error_on_failure()])
                    .map_err(s)?;
            }
            #[cfg(not(target_os = "macos"))]
            return Err("bản worker này không có CoreML".to_string());
        }
    }
    b.commit_from_file(path).map_err(s)
}

/// Kiểu phần tử ORT → kiểu giao thức (chỉ các kiểu hỗ trợ).
fn dtype_of(t: TensorElementType) -> Option<DType> {
    match t {
        TensorElementType::Float32 => Some(DType::F32),
        TensorElementType::Uint8 => Some(DType::U8),
        TensorElementType::Int64 => Some(DType::I64),
        _ => None,
    }
}

/// Số phần tử theo `shape`; lỗi nếu có chiều âm hoặc tràn số.
fn element_count(shape: &[i64]) -> Result<usize, String> {
    shape.iter().try_fold(1usize, |acc, &d| {
        let d = usize::try_from(d).map_err(|_| format!("chiều âm trong {shape:?}"))?;
        acc.checked_mul(d).ok_or_else(|| format!("kích thước tràn: {shape:?}"))
    })
}

/// Đọc dữ liệu tensor: inline dùng ngay, file thì đọc byte little-endian và kiểm kích thước.
fn materialize(src: TensorSource) -> Result<Tensor, String> {
    match src {
        TensorSource::Inline { tensor } => {
            let n = element_count(&tensor.shape)?;
            if n != tensor.data.len() {
                return Err(format!("{:?} cần {n} phần tử, có {}", tensor.shape, tensor.data.len()));
            }
            Ok(tensor)
        }
        TensorSource::File { path, shape, dtype } => {
            let n = element_count(&shape)?;
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if bytes.len() != n * dtype.size() {
                return Err(format!(
                    "{}: {} byte, cần {} ({shape:?} × {dtype:?})",
                    path.display(),
                    bytes.len(),
                    n * dtype.size()
                ));
            }
            let data = match dtype {
                DType::F32 => TensorData::F32(
                    bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| f32::from_le_bytes(*c))
                        .collect(),
                ),
                DType::U8 => TensorData::U8(bytes),
                DType::I64 => TensorData::I64(
                    bytes
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|c| i64::from_le_bytes(*c))
                        .collect(),
                ),
            };
            Ok(Tensor { shape, data })
        }
    }
}

/// Tensor giao thức → giá trị ORT.
fn to_ort(t: Tensor) -> Result<DynValue, String> {
    let shape = t.shape;
    Ok(match t.data {
        TensorData::F32(v) => OrtTensor::from_array((shape, v)).map_err(s)?.into_dyn(),
        TensorData::U8(v) => OrtTensor::from_array((shape, v)).map_err(s)?.into_dyn(),
        TensorData::I64(v) => OrtTensor::from_array((shape, v)).map_err(s)?.into_dyn(),
    })
}

/// Giá trị ORT → tensor giao thức; `None` nếu không phải tensor kiểu hỗ trợ.
fn from_ort(v: &ort::value::ValueRef<'_>) -> Option<Tensor> {
    if let Ok((shape, d)) = v.try_extract_tensor::<f32>() {
        return Some(Tensor {
            shape: shape.to_vec(),
            data: TensorData::F32(d.to_vec()),
        });
    }
    if let Ok((shape, d)) = v.try_extract_tensor::<u8>() {
        return Some(Tensor {
            shape: shape.to_vec(),
            data: TensorData::U8(d.to_vec()),
        });
    }
    if let Ok((shape, d)) = v.try_extract_tensor::<i64>() {
        return Some(Tensor {
            shape: shape.to_vec(),
            data: TensorData::I64(d.to_vec()),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_count_checks() {
        assert_eq!(element_count(&[1, 3, 640, 640]), Ok(1_228_800));
        assert_eq!(element_count(&[]), Ok(1));
        assert!(element_count(&[1, -1]).is_err());
    }

    /// Đầu vào file: đọc đúng f32 little-endian; sai kích thước báo lỗi rõ.
    #[test]
    fn file_source_reads_le_and_checks_size() {
        let dir = std::env::temp_dir().join(format!("pa-ai-worker-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("tensor ảnh.bin");
        let vals = [1.5f32, -2.0, 0.25, 8.0];
        std::fs::write(&path, vals.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).expect("ghi");
        let t = materialize(TensorSource::File {
            path: path.clone(),
            shape: vec![2, 2],
            dtype: DType::F32,
        })
        .expect("đọc");
        assert_eq!(t.data, TensorData::F32(vals.to_vec()));
        let bad = materialize(TensorSource::File {
            path: path.clone(),
            shape: vec![3, 2],
            dtype: DType::F32,
        });
        assert!(bad.unwrap_err().contains("cần 24"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
