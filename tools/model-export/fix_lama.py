"""Chuẩn bị LaMa cho DirectML: cố định đầu vào 1×512×512, tính sẵn các hằng số, và viết lại các phép DirectML không nhận.

Bản ONNX gốc (Carve/LaMa-ONNX) tính biến đổi Fourier bằng phép nhân ma trận 5 chiều `[n,n] @ [1,c,h,n,1]`, DirectML
báo "The parameter is incorrect". Phép đó bằng `[1,c,h,n] @ [n,n]ᵀ` rồi thêm lại chiều cuối, nên kết quả không đổi.
`Einsum("ij,jk->ik")` cũng đổi thành `MatMul`.

Chạy: python fix_lama.py <lama_fp32.onnx gốc> <file ra .onnx>. In độ lệch so với bản gốc, SHA-256 và kích thước.
"""

import hashlib
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
from onnx import helper, numpy_helper

EDGE = 512


def fold(src: Path) -> onnx.ModelProto:
    """Cố định lô = 1 rồi để ONNX Runtime tính sẵn mọi hằng số (chỉ mức BASIC: vẫn là phép ONNX chuẩn)."""
    model = onnx.load(str(src))
    for value in [*model.graph.input, *model.graph.output]:
        value.type.tensor_type.shape.dim[0].dim_value = 1
    with tempfile.TemporaryDirectory() as tmp:
        fixed, folded = Path(tmp) / "fixed.onnx", Path(tmp) / "folded.onnx"
        onnx.save(model, str(fixed))
        options = ort.SessionOptions()
        options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
        options.optimized_model_filepath = str(folded)
        ort.InferenceSession(str(fixed), options, providers=["CPUExecutionProvider"])
        return onnx.load(str(folded))


def rewrite(model: onnx.ModelProto) -> int:
    """Đổi các phép DirectML không nhận về dạng tương đương; trả số phép đã đổi."""
    graph = model.graph
    constants = {i.name: i for i in graph.initializer}
    made_by = {out: node for node in graph.node for out in node.output}
    transposed: dict[str, str] = {}
    nodes, changed = [], 0
    for node in graph.node:
        if node.op_type == "Einsum":
            equation = node.attribute[0].s.decode().replace(" ", "")
            if equation != "ij,jk->ik":
                raise SystemExit(f"chưa biết viết lại Einsum {equation}")
            nodes.append(helper.make_node("MatMul", node.input, node.output, node.name))
            changed += 1
            continue
        source = made_by.get(node.input[1]) if node.op_type == "MatMul" else None
        if source is None or source.op_type != "Unsqueeze" or node.input[0] not in constants:
            nodes.append(node)
            continue
        axes = numpy_helper.to_array(constants[source.input[1]])
        matrix = numpy_helper.to_array(constants[node.input[0]])
        if axes.tolist() not in ([-1], [4]) or matrix.ndim != 2:
            raise SystemExit(f"{node.name}: dạng chưa gặp, trục {axes}, ma trận {matrix.shape}")
        name = transposed.get(node.input[0])
        if name is None:
            name = transposed[node.input[0]] = f"{node.input[0]}_T"
            graph.initializer.append(numpy_helper.from_array(matrix.T.copy(), name))
        flat = f"{node.output[0]}_4d"
        nodes.append(helper.make_node("MatMul", [source.input[0], name], [flat], node.name))
        nodes.append(helper.make_node("Unsqueeze", [flat, source.input[1]], node.output, f"{node.name}_unsqueeze"))
        changed += 1
    used = {name for node in nodes for name in node.input} | {o.name for o in graph.output}
    nodes = [n for n in nodes if any(out in used for out in n.output)]
    del graph.node[:]
    graph.node.extend(nodes)
    used = {name for node in nodes for name in node.input}
    kept = [i for i in graph.initializer if i.name in used]
    del graph.initializer[:]
    graph.initializer.extend(kept)
    del graph.value_info[:]
    standard = [o for o in model.opset_import if o.domain in ("", "ai.onnx")]
    del model.opset_import[:]
    model.opset_import.extend(standard)
    return changed


def compare(a: Path, b: Path) -> float:
    """Độ lệch lớn nhất (thang 0..255) giữa hai model trên một ảnh ngẫu nhiên có vùng bị che."""
    rng = np.random.default_rng(0)
    image = rng.random((1, 3, EDGE, EDGE), np.float32)
    mask = np.zeros((1, 1, EDGE, EDGE), np.float32)
    mask[..., 180:330, 200:360] = 1
    outputs = []
    for path in (a, b):
        session = ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
        start = time.time()
        outputs.append(session.run(None, {"image": image, "mask": mask})[0])
        print(f"{path.name}: {time.time() - start:.1f} s")
    return float(np.abs(outputs[0] - outputs[1]).max())


def main() -> None:
    """Đọc tham số dòng lệnh, chuyển, đối chiếu rồi in thông tin cho `crates/pa-ai/src/models.rs`."""
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    src, dst = Path(sys.argv[1]), Path(sys.argv[2])
    model = fold(src)
    print("đã đổi", rewrite(model), "phép")
    onnx.checker.check_model(model)
    onnx.save(model, str(dst))
    print(f"lệch tối đa {compare(src, dst):.2e} (thang 0..255)")
    data = dst.read_bytes()
    print("sha256", hashlib.sha256(data).hexdigest(), "size", len(data))


if __name__ == "__main__":
    main()
