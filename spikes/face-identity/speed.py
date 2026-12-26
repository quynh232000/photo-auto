"""Đo tốc độ một model nhận diện và so vector của nó với bản gốc trên cùng các mặt. Mỗi lần chạy đo một thiết bị.

DirectML trên Intel UHD có thể làm sập tiến trình (ADR-02), nên không gộp nhiều thiết bị vào một lần chạy.

Chạy: python speed.py <mặt.npz từ embed.py> <model.onnx> <tên vector gốc trong npz> cpu|<số card DirectML>
"""
import sys
import time

import numpy as np
import onnxruntime as ort


def main():
    data = np.load(sys.argv[1])
    device = sys.argv[4]
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    options.log_severity_level = 3
    providers = ["CPUExecutionProvider"]
    if device != "cpu":
        options.enable_mem_pattern = False
        providers = [("DmlExecutionProvider", {"device_id": int(device)})]
    start = time.perf_counter()
    session = ort.InferenceSession(sys.argv[2], options, providers=providers)
    name = session.get_inputs()[0].name
    step = max(1, len(data["chips"]) // 100)
    faces = data["chips"][::step][:100].astype(np.float32).transpose(0, 3, 1, 2)
    faces = (faces - 127.5) / 127.5
    session.run(None, {name: faces[:1]})
    print(f"{device} {session.get_providers()[0]}: nạp + lần đầu {time.perf_counter() - start:.1f} s")
    out, spent = [], []
    for face in faces:
        start = time.perf_counter()
        out.append(session.run(None, {name: face[None]})[0][0])
        spent.append((time.perf_counter() - start) * 1000)
    out = np.array(out)
    out /= np.linalg.norm(out, axis=1, keepdims=True)
    same = (out * data["v_" + sys.argv[3]][::step][:100]).sum(1)
    print(f"  {np.median(spent):.1f} ms/mặt (P95 {np.percentile(spent, 95):.1f}); giống bản gốc: thấp nhất {same.min():.5f}, trung bình {same.mean():.5f}")


main()
