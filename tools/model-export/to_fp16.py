# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["onnx==1.17.0", "onnxconverter-common==1.16.0", "numpy<2.1"]
# ///
"""Nén trọng số model ONNX từ 32-bit xuống 16-bit; đầu vào và đầu ra vẫn 32-bit nên code gọi không đổi.

Môi trường riêng (khai báo ở đầu file) vì onnxconverter-common không cần TensorFlow.
Chạy: uv run --script to_fp16.py <vào.onnx> <ra.onnx>
"""

import hashlib
import sys
import warnings
from pathlib import Path

import onnx
from onnxconverter_common import float16


def main() -> None:
    source, target = map(Path, sys.argv[1:3])
    # Trọng số nhỏ hơn mức 16-bit biểu diễn được bị làm tròn, mỗi lần một cảnh báo.
    warnings.filterwarnings("ignore", message="the float32 number")
    onnx.save(float16.convert_float_to_float16(onnx.load(source), keep_io_types=True), target)
    data = target.read_bytes()
    print(f"{target.name}: {len(data)} byte, SHA-256 {hashlib.sha256(data).hexdigest()}")


if __name__ == "__main__":
    main()
