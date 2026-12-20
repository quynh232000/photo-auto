"""Chuyển một model MediaPipe `.tflite` (Apache-2.0) sang ONNX cho registry của pa-ai.

Dùng:
    uv run tflite_to_onnx.py <model.tflite> <model.onnx>

- Ra: file ONNX đã chuẩn hoá (trùng từng byte giữa các lần chạy, xem `canonicalize`); in
  SHA-256, kích thước, tên/dạng đầu vào ra để chép vào `crates/pa-ai/src/models.rs`.
- Kiểm: chạy cùng 8 đầu vào ngẫu nhiên (seed cố định) qua TFLite và ONNX Runtime (CPU), sai lệch
  tuyệt đối lớn nhất phải < 1e-3 (05 §8), nếu không thì thoát mã 1.

Model đã chuyển (nguồn: `face_landmarker.task` của MediaPipe, là file zip):
- `face_landmarks_detector.tflite` → `face_landmarker_v2.onnx`: 478 điểm, vào 1×256×256×3 RGB 0..1.
- `face_blendshapes.tflite` → `face_blendshapes_v2.onnx`: 146 điểm (x, y) → 52 hệ số biểu cảm.
"""

import hashlib
import sys
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
import tensorflow as tf
import tf2onnx

OPSET = 17
TOLERANCE = 1e-3


def canonicalize(model: onnx.ModelProto) -> None:
    """Đưa đồ thị về dạng chuẩn để file ra trùng từng byte giữa các lần chạy.

    tf2onnx sinh tên hằng và tên node kèm số đếm (`const_fold_opt__485`, `max_pooling2d_7`)
    và thứ tự node đổi theo mỗi lần chạy, nên SHA-256 không ổn định. Registry (pa-ai
    `models.rs`) cần một SHA-256 cố định. Cách làm:

    1. Chữ ký cấu trúc mỗi tensor: hằng = băm nội dung, đầu ra node = băm (loại phép,
       thuộc tính, chữ ký các đầu vào, vị trí đầu ra). Không phụ thuộc tên.
    2. Sắp topo (Kahn), khi nhiều node cùng sẵn sàng thì lấy chữ ký nhỏ nhất.
    3. Đặt lại tên theo thứ tự đó: hằng `const_k`, tensor trung gian `t_k`, node `n_k`.
       Tên đầu vào/đầu ra của đồ thị giữ nguyên.
    """
    g = model.graph
    inits = {i.name: i for i in g.initializer}
    graph_io = {v.name for v in g.input} | {v.name for v in g.output}
    sig: dict[str, str] = {n: "in:" + n for n in graph_io}
    for name, t in inits.items():
        sig[name] = "c:" + hashlib.sha256(t.SerializeToString().replace(name.encode(), b"")).hexdigest()

    producers = {o: node for node in g.node for o in node.output}
    node_sig: dict[int, str] = {}

    def of_node(node: onnx.NodeProto) -> str:
        key = id(node)
        if key not in node_sig:
            ins = [of_tensor(i) for i in node.input]
            attrs = sorted(a.SerializeToString().hex() for a in node.attribute)
            node_sig[key] = hashlib.sha256(repr((node.op_type, node.domain, attrs, ins)).encode()).hexdigest()
        return node_sig[key]

    def of_tensor(name: str) -> str:
        if name not in sig:
            node = producers[name]
            sig[name] = f"{of_node(node)}:{list(node.output).index(name)}"
        return sig[name] if name else ""

    sys.setrecursionlimit(10_000)
    for node in g.node:
        of_node(node)

    # Sắp topo xác định.
    pending = {id(n): sum(1 for i in n.input if i in producers) for n in g.node}
    consumers: dict[str, list[onnx.NodeProto]] = {}
    for n in g.node:
        for i in n.input:
            consumers.setdefault(i, []).append(n)
    ready = sorted((n for n in g.node if pending[id(n)] == 0), key=of_node)
    ordered: list[onnx.NodeProto] = []
    while ready:
        n = ready.pop(0)
        ordered.append(n)
        for o in n.output:
            for c in consumers.get(o, []):
                pending[id(c)] -= 1
                if pending[id(c)] == 0:
                    ready.append(c)
        ready.sort(key=of_node)

    # Đặt lại tên.
    rename: dict[str, str] = {}
    init_order: list[str] = []
    for n in ordered:
        for i in n.input:
            if i in inits and i not in rename:
                rename[i] = f"const_{len(init_order)}"
                init_order.append(i)
    for k, n in enumerate(ordered):
        for o in n.output:
            if o not in graph_io:
                rename[o] = f"t_{len(rename)}"
        n.name = f"n_{k}"
    for n in ordered:
        n.input[:] = [rename.get(i, i) for i in n.input]
        n.output[:] = [rename.get(o, o) for o in n.output]
        n.doc_string = ""
    new_inits = [inits[i] for i in init_order]
    for t in new_inits:
        t.name = rename[t.name]
    del g.value_info[:]
    del g.node[:]
    g.node.extend(ordered)
    del g.initializer[:]
    g.initializer.extend(new_inits)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    src, dst = Path(sys.argv[1]), Path(sys.argv[2])
    dst.parent.mkdir(parents=True, exist_ok=True)

    model, _ = tf2onnx.convert.from_tflite(str(src), opset=OPSET)
    canonicalize(model)
    onnx.checker.check_model(model)
    onnx.save(model, str(dst))

    interp = tf.lite.Interpreter(model_path=str(src))
    interp.allocate_tensors()
    tin = interp.get_input_details()[0]
    touts = interp.get_output_details()

    sess = ort.InferenceSession(str(dst), providers=["CPUExecutionProvider"])
    oin = sess.get_inputs()[0]
    print(f"vào: {oin.name} {oin.shape}")
    for o in sess.get_outputs():
        print(f"ra:  {o.name} {o.shape}")

    rng = np.random.default_rng(42)
    worst = 0.0
    for _ in range(8):
        x = rng.random(tin["shape"], dtype=np.float32)
        if "blendshape" in src.name:
            x *= 256.0  # toạ độ điểm theo px khung 256
        interp.set_tensor(tin["index"], x)
        interp.invoke()
        ref = {d["name"]: interp.get_tensor(d["index"]) for d in touts}
        got = sess.run(None, {oin.name: x})
        # tf2onnx giữ thứ tự đầu ra của TFLite.
        for r, g in zip(ref.values(), got):
            worst = max(worst, float(np.abs(r.reshape(-1) - g.reshape(-1)).max()))

    data = dst.read_bytes()
    print(f"file: {dst}")
    print(f"size: {len(data)}")
    print(f"sha256: {hashlib.sha256(data).hexdigest()}")
    print(f"max |Δ| TFLite vs ONNX: {worst:.2e}")
    if worst >= TOLERANCE:
        print("LỖI: lệch quá ngưỡng", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
