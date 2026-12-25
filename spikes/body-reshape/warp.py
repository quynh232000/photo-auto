"""So ba cách bóp eo trên **hình nộm vẽ bằng máy** (không có người thật), có đáp án đúng để đo.

Nền là tường kẻ sọc dọc, dễ lộ chỗ cong nhất. Đáp án = vẽ lại chính hình nộm đó với eo nhỏ hơn.
- `liquify`: kéo cả người lẫn nền quanh eo, dịu dần ra xa (như công cụ Liquify).
- `layers`: tách người bằng mask, bóp riêng lớp người, nền bị lộ do LaMa dựng lại.
- `layers-coarse`: như trên nhưng mask thô như model 256 điểm cho ra.
- `layers-refined`: mask thô đó được làm sắc theo chính ảnh (guided filter màu).

Chạy: python warp.py <lama_512.onnx> [--sheet out.png]
"""

import argparse

import numpy as np
import onnxruntime as ort
from PIL import Image, ImageDraw, ImageFilter

N = 512
CX, WAIST_Y = N / 2, 260
HALF = 52  # nửa bề rộng eo ban đầu (px)


def half_width(y, squeeze):
    """Nửa bề rộng thân ở hàng `y`; eo thu lại `squeeze` phần, tắt dần về vai và hông."""
    base = np.interp(y, [110, 150, 260, 340, 500], [30, 78, HALF, 80, 95])
    return base * (1 - squeeze * np.exp(-(((y - WAIST_Y) / 48.0) ** 2)))


def background(kind):
    img = np.full((N, N, 3), 0.82, np.float32)
    x, y = np.meshgrid(np.arange(N), np.arange(N))
    if kind == "sọc":
        img[(x // 14) % 2 == 0] = (0.62, 0.66, 0.72)
    elif kind == "gạch":
        img[((y % 40) < 3) | (((x + (y // 40 % 2) * 40) % 80) < 3)] = (0.5, 0.42, 0.38)
    img += np.random.default_rng(1).normal(0, 0.008, img.shape).astype(np.float32)
    return img


def figure(squeeze, tint=(1, 0.5, 0.55)):
    """Hình nộm 4 lần cỡ rồi thu nhỏ: (màu, alpha)."""
    s = 4
    mask = Image.new("L", (N * s, N * s))
    d = ImageDraw.Draw(mask)
    ys = np.arange(110, N, 1.0)
    hw = half_width(ys, squeeze)
    d.polygon([(s * (CX - w), s * y) for y, w in zip(ys, hw)] + [(s * (CX + w), s * y) for y, w in zip(ys[::-1], hw[::-1])], fill=255)
    d.ellipse([s * (CX - 34), s * 30, s * (CX + 34), s * 118], fill=255)
    a = np.asarray(mask.resize((N, N), Image.BOX), np.float32) / 255
    y = np.arange(N, dtype=np.float32)[:, None]
    # Hoạ tiết dính theo thân, để thấy lớp người co đúng.
    u = (np.arange(N)[None] - CX) / np.maximum(half_width(y, squeeze), 1)
    shade = 0.45 + 0.12 * np.sin(u * 9) * np.sin(y / 9)
    return (shade[..., None] * np.array(tint)).astype(np.float32), a


def over(fg, a, bg):
    return fg * a[..., None] + bg * (1 - a[..., None])


def sample(img, x, y):
    x, y = np.clip(x, 0, N - 1.001), np.clip(y, 0, N - 1.001)
    x0, y0 = x.astype(int), y.astype(int)
    fx, fy = (x - x0)[..., None], (y - y0)[..., None]
    img = img if img.ndim == 3 else img[..., None]
    out = (img[y0, x0] * (1 - fx) + img[y0, x0 + 1] * fx) * (1 - fy) + (img[y0 + 1, x0] * (1 - fx) + img[y0 + 1, x0 + 1] * fx) * fy
    return out if out.shape[-1] > 1 else out[..., 0]


def pull_in(squeeze, reach):
    """Toạ độ nguồn khi bóp eo: trong thân co đều, ngoài thân tắt dần trong `reach` px."""
    y, x = np.mgrid[0:N, 0:N].astype(np.float32)
    old, new = half_width(y, 0), half_width(y, squeeze)
    dx = np.abs(x - CX)
    shift = old - new
    inside = dx * old / new
    t = np.clip((dx - new) / (reach + shift), 0, 1)
    outside = dx + shift * (1 - t) ** 2
    return CX + np.sign(x - CX) * np.where(dx <= new, inside, outside), y


def lama(net, image, hole):
    a, b = net.get_inputs()
    out = net.run(None, {a.name: image.transpose(2, 0, 1)[None].astype(np.float32), b.name: hole[None, None].astype(np.float32)})[0]
    return out[0].transpose(1, 2, 0) / 255


def layers(net, image, alpha, squeeze):
    m = Image.fromarray((alpha * 255).astype(np.uint8))
    hole = np.asarray(m.filter(ImageFilter.MaxFilter(13)), np.float32) > 12
    clean = np.where(hole[..., None], lama(net, image, hole), image)
    # Bỏ màu nền lẫn trong viền: lấy màu của điểm chắc chắn thuộc thân gần nhất theo hàng.
    solid = alpha > 0.98
    cols = np.arange(N)
    fg = image.copy()
    for row in range(N):
        inner = cols[solid[row]]
        if inner.size:
            near = inner[np.abs(cols[:, None] - inner[None]).argmin(1)]
            fg[row] = image[row, near]
    y, x = np.mgrid[0:N, 0:N].astype(np.float32)
    ratio = half_width(y, 0) / half_width(y, squeeze)
    x = CX + (x - CX) * ratio
    out = over(sample(fg, x, y), sample(alpha, x, y), clean)
    # Hàng nào gần như không đổi thì giữ nguyên điểm ảnh gốc.
    moved = np.clip((half_width(np.arange(N), 0) - half_width(np.arange(N), squeeze)) / 0.5, 0, 1)
    return image + (out - image) * moved[:, None, None]


def box(img, r):
    """Trung bình trong cửa sổ `2r+1`, mép ảnh lặp lại."""
    for axis in (0, 1):
        pad = [(0, 0)] * img.ndim
        pad[axis] = (r + 1, r)
        c = np.cumsum(np.pad(img, pad, mode="edge"), axis=axis, dtype=np.float64)
        n = img.shape[axis]
        img = (np.take(c, np.arange(2 * r + 1, 2 * r + 1 + n), axis) - np.take(c, np.arange(n), axis)) / (2 * r + 1)
    return img


def refine(image, coarse, r=12, eps=1e-4):
    """Làm sắc mask theo màu ảnh: guided filter 3 kênh, rồi kéo tương phản quanh 0,5."""
    mi, mp = box(image, r), box(coarse, r)
    cov = box(image * coarse[..., None], r) - mi * mp[..., None]
    var = box(image[..., :, None] * image[..., None, :], r) - mi[..., :, None] * mi[..., None, :]
    a = np.linalg.solve(var + eps * np.eye(3), cov[..., None])[..., 0]
    b = mp - (a * mi).sum(-1)
    q = (box(a, r) * image).sum(-1) + box(b, r)
    q = np.clip((q - 0.15) / 0.7, 0, 1)
    return np.where(coarse > 0.98, 1, np.where(coarse < 0.02, 0, q)).astype(np.float32)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("lama")
    p.add_argument("--sheet")
    p = p.parse_args()
    net = ort.InferenceSession(p.lama, providers=["CPUExecutionProvider"])
    rows = []
    print("sai lệch TB của nền quanh eo (thang 0..255)")
    for kind, tint in (("trơn", (1, 0.5, 0.55)), ("sọc", (1, 0.5, 0.55)), ("gạch", (1, 0.5, 0.55)), ("sáng", (1.6, 1.6, 1.62))):
        bg = background("gạch" if kind == "sáng" else kind)
        fg, a = figure(0, tint)
        image = over(fg, a, bg)
        coarse = Image.fromarray((a * 255).astype(np.uint8)).resize((64, 64), Image.BOX).resize((N, N), Image.BICUBIC)
        coarse = np.asarray(coarse, np.float32) / 255
        fine = refine(image, coarse)
        edge = np.abs(np.arange(N)[:, None] - WAIST_Y) < 90
        print(f"{kind:5} sai mask: thô {(np.abs(coarse - a) * edge).sum() / a[edge[:, 0]].sum():.2%}, đã làm sắc {(np.abs(fine - a) * edge).sum() / a[edge[:, 0]].sum():.2%}")
        for squeeze in (0.06, 0.12):
            f2, a2 = figure(squeeze, tint)
            truth = over(f2, a2, bg)
            x, y = pull_in(squeeze, 90)
            results = {"liquify": sample(image, x, y), "layers": layers(net, image, a, squeeze), "layers-coarse": layers(net, image, coarse, squeeze), "layers-refined": layers(net, image, fine, squeeze)}
            yy, xx = np.mgrid[0:N, 0:N]
            zone = (np.abs(yy - WAIST_Y) < 70) & (np.abs(xx - CX) < 170) & (a2 < 0.01)
            line = [f"{kind:5} bóp {squeeze:.0%}"]
            for name, r in results.items():
                e = np.abs(r - truth).mean(-1) * 255
                line.append(f"{name} {e[zone].mean():5.2f} / P99 {np.percentile(e[zone], 99):5.1f}")
            print(" | ".join(line))
            if squeeze == 0.12:
                rows.append(np.concatenate([image, truth, *results.values()], 1)[130:400])
    if p.sheet:
        Image.fromarray((np.clip(np.concatenate(rows), 0, 1) * 255).astype(np.uint8)).save(p.sheet)


main()
