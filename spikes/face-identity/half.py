"""Nén model ONNX từ 32-bit xuống 16-bit; đầu vào và đầu ra vẫn 32-bit nên code gọi không đổi.

Chạy: uv run --no-project --python 3.12 --with onnx==1.17.0 --with onnxconverter-common --with "numpy<2.1" python half.py <vào.onnx> <ra.onnx>
"""
import sys

import onnx
from onnxconverter_common import float16

onnx.save(float16.convert_float_to_float16(onnx.load(sys.argv[1]), keep_io_types=True), sys.argv[2])
