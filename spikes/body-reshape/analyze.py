"""Nhận dáng người trên ảnh xem trước của một dự án và đo mức dùng được cho bóp eo, kéo chân.

Chỉ ĐỌC ảnh; không đổi điểm ảnh nào. In bảng số liệu; `--sheet` ghi thêm ảnh ghép có vẽ khung xương để xem bằng mắt
(chứa ảnh khách: không commit).

Chạy: python analyze.py <thư mục previews> <rtmo.onnx> <skin_segmenter.onnx> [--count 48] [--sheet sheet.jpg]
"""

import argparse
import time
from pathlib import Path

import numpy as np
import onnxruntime as ort
from PIL import Image, ImageDraw

EDGE = 640
# Thứ tự COCO: 5/6 vai, 7/8 khuỷu, 9/10 cổ tay, 11/12 hông, 13/14 gối, 15/16 cổ chân.
BONES = [(5, 6), (5, 7), (7, 9), (6, 8), (8, 10), (5, 11), (6, 12), (11, 12), (11, 13), (13, 15), (12, 14), (14, 16)]
SURE = 0.5


def session(path):
    return ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])


def poses(net, image):
    """Người trong ảnh: [(khung xyxy, điểm, 17 điểm (x, y, độ tin))], toạ độ px của `image`."""
    scale = EDGE / max(image.size)
    small = image.resize([round(s * scale) for s in image.size], Image.BILINEAR)
    canvas = np.full((EDGE, EDGE, 3), 114, np.float32)
    canvas[: small.height, : small.width] = np.asarray(small)[..., ::-1]
    dets, points = net.run(None, {net.get_inputs()[0].name: canvas.transpose(2, 0, 1)[None]})
    out = []
    for det, p in zip(dets[0], points[0]):
        if det[4] > 0.3:
            out.append((det[:4] / scale, float(det[4]), np.column_stack([p[:, :2] / scale, p[:, 2]])))
    return out


def person_mask(net, image, box):
    """Xác suất là người (không phải nền) trên khung vuông quanh `box`, lưới 256; kèm khung (x, y, cạnh)."""
    x0, y0, x1, y1 = box
    side = max(x1 - x0, y1 - y0) * 1.15
    x, y = (x0 + x1 - side) / 2, (y0 + y1 - side) / 2
    crop = image.crop([round(v) for v in (x, y, x + side, y + side)]).resize((256, 256), Image.BILINEAR)
    pixels = np.asarray(crop, np.float32) / 255
    spec = net.get_inputs()[0]
    data = pixels[None] if spec.shape[-1] == 3 else pixels.transpose(2, 0, 1)[None]
    logits = net.run(None, {spec.name: data})[0][0]
    if logits.shape[0] == 6:
        logits = logits.transpose(1, 2, 0)
    e = np.exp(logits - logits.max(-1, keepdims=True))
    return 1 - (e / e.sum(-1, keepdims=True))[..., 0], (x, y, side)


def verdict(p, image, people, i):
    """Vì sao người `i` dùng được hay không cho eo và chân."""
    w, h = image.size
    sure = lambda *k: all(p[j, 2] >= SURE for j in k)
    inside = lambda *k: all(0 < p[j, 0] < w and 0 < p[j, 1] < h for j in k)
    waist, legs = [], []
    if not (sure(5, 6, 11, 12) and inside(5, 6, 11, 12)):
        waist.append("thiếu vai/hông")
    else:
        sh, hip = (p[5, :2] + p[6, :2]) / 2, (p[11, :2] + p[12, :2]) / 2
        torso = np.linalg.norm(sh - hip)
        mid = hip + 0.35 * (sh - hip)
        for j in (9, 10):
            if p[j, 2] >= SURE and np.linalg.norm(p[j, :2] - mid) < 0.45 * torso:
                waist.append("tay che eo")
                break
        for k, (box, _, _) in enumerate(people):
            if k != i and box[0] < mid[0] < box[2] and box[1] < mid[1] < box[3]:
                waist.append("chồng người khác")
                break
    if not (sure(11, 12, 13, 14, 15, 16) and inside(13, 14, 15, 16)):
        legs.append("thiếu gối/cổ chân")
    return waist, legs


def main():
    a = argparse.ArgumentParser()
    a.add_argument("previews", type=Path)
    a.add_argument("pose")
    a.add_argument("segmenter")
    a.add_argument("--count", type=int, default=48)
    a.add_argument("--sheet")
    a = a.parse_args()
    files = sorted(f for f in a.previews.iterdir() if f.suffix.lower() in (".jpg", ".jpeg", ".webp", ""))
    files = files[:: max(1, len(files) // a.count)][: a.count]
    pose, seg = session(a.pose), session(a.segmenter)
    total, ok_waist, ok_legs, why, took, tiles = 0, 0, 0, {}, [], []
    for f in files:
        image = Image.open(f).convert("RGB")
        t = time.perf_counter()
        people = poses(pose, image)
        took.append(time.perf_counter() - t)
        # Chỉ người đủ lớn mới là người khách muốn chỉnh.
        big = [k for k, (b, _, _) in enumerate(people) if b[3] - b[1] > 0.35 * image.height]
        draw_on = image.copy() if a.sheet else None
        for i in big:
            box, _, p = people[i]
            waist, legs = verdict(p, image, people, i)
            total += 1
            ok_waist += not waist
            ok_legs += not legs
            for r in waist + legs:
                why[r] = why.get(r, 0) + 1
            if draw_on:
                m, (x, y, side) = person_mask(seg, image, box)
                full = Image.fromarray((m * 110).astype(np.uint8)).resize([round(side)] * 2, Image.BILINEAR)
                draw_on.paste((0, 160, 255), (round(x), round(y)), full)
                d = ImageDraw.Draw(draw_on)
                for q, r in BONES:
                    if min(p[q, 2], p[r, 2]) >= SURE:
                        d.line([*p[q, :2], *p[r, :2]], fill=(80, 255, 80) if not waist else (255, 170, 0), width=9)
        if draw_on:
            draw_on.thumbnail((360, 360))
            tiles.append(draw_on)
    if a.sheet:
        sheet = Image.new("RGB", (6 * 364, -(-len(tiles) // 6) * 364))
        for i, t in enumerate(tiles):
            sheet.paste(t, (i % 6 * 364, i // 6 * 364))
        sheet.save(a.sheet, quality=88)
    print(f"{len(files)} ảnh, {total} người lớn hơn 35% chiều cao ảnh")
    print(f"eo dùng được: {ok_waist}; chân dùng được: {ok_legs}")
    print("lý do bỏ:", why)
    print(f"tìm dáng (CPU): {np.median(took) * 1000:.0f} ms mỗi ảnh")


main()
