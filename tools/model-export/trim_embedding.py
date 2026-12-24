"""Cắt MobileNetV3-Large (bản ONNX đủ bộ phân loại) thành model embedding cho registry của pa-ai.

Dùng:
    uv run trim_embedding.py <nguồn.onnx> <model.onnx>

- Nguồn: `onnx-community/mobilenetv3_large_100.ra_in1k` (`onnx/model.onnx`), chuyển từ
  `timm/mobilenetv3_large_100.ra_in1k` (Apache-2.0). Script kiểm SHA-256 của nguồn.
- Ra: đồ thị từ `pixel_values` (1×3×224×224, cố định) tới `embedding` (1×960) là đầu ra của lớp
  gộp trung bình; bỏ `conv_head` và bộ phân loại 1000 lớp. In SHA-256 và kích thước để chép vào
  `crates/pa-ai/src/models.rs`.
- Kiểm: 8 đầu vào ngẫu nhiên (seed cố định), lệch lớn nhất so với đồ thị gốc phải < 1e-3 (05 §8),
  nếu không thì thoát mã 1.
"""

import hashlib
import sys
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
from onnx.utils import Extractor

SOURCE_SHA256 = "a88a7545cb3fbafffeb6f09140d56c88f73cebf6a892cd80cf8c5ce4f2a0293d"
INPUT = "pixel_values"
POOL = "/global_pool/pool/GlobalAveragePool_output_0"
OUTPUT = "embedding"
SHAPE = (1, 3, 224, 224)
DIM = 960
TOLERANCE = 1e-3


def trim(src: onnx.ModelProto) -> onnx.ModelProto:
    """Trả model mới chỉ gồm phần từ đầu vào tới lớp gộp, đầu ra dạng `1×960`, kích thước cố định."""
    f32 = onnx.TensorProto.FLOAT
    if POOL not in {v.name for v in src.graph.value_info}:
        src.graph.value_info.append(onnx.helper.make_tensor_value_info(POOL, f32, (1, DIM, 1, 1)))
    model = Extractor(src).extract_model([INPUT], [POOL])
    g = model.graph
    g.node.append(onnx.helper.make_node("Flatten", [POOL], [OUTPUT], name="embedding_flatten", axis=1))
    del g.input[:], g.output[:], g.value_info[:]
    g.input.append(onnx.helper.make_tensor_value_info(INPUT, f32, SHAPE))
    g.output.append(onnx.helper.make_tensor_value_info(OUTPUT, f32, (1, DIM)))
    return model


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    src_path, dst = Path(sys.argv[1]), Path(sys.argv[2])
    digest = hashlib.sha256(src_path.read_bytes()).hexdigest()
    if digest != SOURCE_SHA256:
        print(f"LỖI: file nguồn không đúng bản mong đợi (SHA-256 {digest})", file=sys.stderr)
        return 1

    model = trim(onnx.load(str(src_path)))
    onnx.checker.check_model(model)
    dst.parent.mkdir(parents=True, exist_ok=True)
    onnx.save(model, str(dst))

    full = onnx.load(str(src_path))
    full.graph.output.append(onnx.helper.make_tensor_value_info(POOL, onnx.TensorProto.FLOAT, None))
    cpu = ["CPUExecutionProvider"]
    ref = ort.InferenceSession(full.SerializeToString(), providers=cpu)
    got = ort.InferenceSession(str(dst), providers=cpu)
    rng = np.random.default_rng(42)
    worst = 0.0
    for _ in range(8):
        x = rng.standard_normal(SHAPE, dtype=np.float32)
        a = ref.run([POOL], {INPUT: x})[0].reshape(-1)
        b = got.run([OUTPUT], {INPUT: x})[0].reshape(-1)
        worst = max(worst, float(np.abs(a - b).max()))

    data = dst.read_bytes()
    print(f"file: {dst}")
    print(f"size: {len(data)}")
    print(f"sha256: {hashlib.sha256(data).hexdigest()}")
    print(f"max |Δ| gốc vs cắt: {worst:.2e}")
    if worst >= TOLERANCE:
        print("LỖI: lệch quá ngưỡng", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
