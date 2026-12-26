"""Tính vector nhận diện cho mọi khuôn mặt đã tìm được của một dự án. Chỉ đọc dự án, không sửa gì.

Vector khuôn mặt là dữ liệu sinh trắc của người thật: file ra phải nằm ngoài repo và xoá sau khi đo.

Chạy: python embed.py <thư mục dự án> <ra.npz> <tên>=<model.onnx> [<tên>=<model.onnx> ...]
"""
import json
import sqlite3
import sys
import time
from pathlib import Path

import cv2
import numpy as np
import onnxruntime as ort

# Vị trí chuẩn của mắt, mũi, khoé miệng trên ảnh mặt 112×112 (mẫu ArcFace; SFace dùng cùng mẫu).
TEMPLATE = np.array(
    [[38.2946, 51.6963], [73.5318, 51.5014], [56.0252, 71.7366], [41.5493, 92.3655], [70.7299, 92.2041]],
    np.float32,
)


def similarity(src):
    """Phép xoay + phóng đều + dời đưa 5 điểm mốc `src` về TEMPLATE (Umeyama)."""
    ms, md = src.mean(0), TEMPLATE.mean(0)
    s, d = src - ms, TEMPLATE - md
    u, sv, vt = np.linalg.svd(d.T @ s / 5)
    sign = np.array([1.0, np.sign(np.linalg.det(u @ vt))])
    r = u @ np.diag(sign) @ vt
    k = (sv * sign).sum() / (s**2).sum() * 5
    return np.hstack([k * r, (md - k * r @ ms)[:, None]]).astype(np.float32)


def turned(p):
    """Mặt quay ngang bao nhiêu: mũi lệch khỏi giữa hai mắt, theo khoảng cách hai mắt. 0 = thẳng, từ 0,5 là nhìn nghiêng."""
    eyes = p[1] - p[0]
    return float(abs(np.dot(p[2] - (p[0] + p[1]) / 2, eyes)) / max(np.dot(eyes, eyes), 1e-6))


def main():
    project, out = Path(sys.argv[1]), sys.argv[2]
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    options.log_severity_level = 3
    models = {}
    for arg in sys.argv[3:]:
        name, path = arg.split("=", 1)
        models[name] = ort.InferenceSession(path, options, providers=["CPUExecutionProvider"])
        print(name, [(i.name, i.shape) for i in models[name].get_inputs()], flush=True)

    db = sqlite3.connect(f"file:{(project / 'catalog.db').as_posix()}?mode=ro&immutable=1", uri=True)
    rows = db.execute(
        "select p.id, p.file_hash, p.capture_time, a.payload from analysis a join photo p on p.id = a.photo_id"
        " where a.kind like '%face%' order by p.capture_time, p.id"
    )
    latest = {r[0]: r for r in rows}
    photo, when, box, score, turn, chips = [], [], [], [], [], []
    for pid, digest, t, payload in latest.values():
        faces = json.loads(payload).get("faces", [])
        if not faces:
            continue
        img = cv2.imdecode(np.fromfile(project / "cache/previews" / f"{digest}.jpg", np.uint8), cv2.IMREAD_COLOR)
        h, w = img.shape[:2]
        for f in faces:
            points = np.array(f["landmarks"], np.float32).reshape(5, 2) * [w, h]
            # Thu nhỏ nhiều lần thì phải làm mờ trước, nếu không ảnh mặt bị răng cưa.
            m = similarity(points)
            k = np.hypot(m[0, 0], m[0, 1])
            src = cv2.GaussianBlur(img, (0, 0), 0.45 / k) if k < 0.6 else img
            chips.append(cv2.cvtColor(cv2.warpAffine(src, m, (112, 112)), cv2.COLOR_BGR2RGB))
            x, y, bw, bh = f["bbox"]
            turn.append(turned(points))
            photo.append(pid), when.append(t), score.append(f["score"])
            box.append([x * w, y * h, bw * w, bh * h])
    chips = np.stack(chips)
    print(len(chips), "mặt trong", len(set(photo)), "ảnh", flush=True)

    vectors = {}
    for name, session in models.items():
        scale = (lambda x: x) if name.startswith("sface") else (lambda x: (x - 127.5) / 127.5)
        got, clock = [], time.time()
        for chip in chips:
            x = scale(chip.astype(np.float32)).transpose(2, 0, 1)[None]
            got.append(session.run(None, {session.get_inputs()[0].name: x})[0][0])
        ms = (time.time() - clock) / len(chips) * 1000
        v = np.array(got, np.float32)
        vectors[f"v_{name}"] = v / np.linalg.norm(v, axis=1, keepdims=True)
        print(f"{name}: {v.shape[1]} chiều, {ms:.0f} ms mỗi mặt (CPU 4 luồng)", flush=True)
    np.savez(out, photo=photo, when=when, box=box, score=score, turn=turn, chips=chips, **vectors)


main()
