"""Đo việc tìm ảnh gốc từ ảnh khách gửi: lấy K ứng viên bằng embedding, căn khớp, rồi chấm điểm giống.

Chạy sau prepare.py: python measure.py <thư mục làm việc> <mobilenetv3_large_embed.onnx> [--step 4] [--k 16] [--out rows.json]

Mỗi truy vấn được chấm với mọi ứng viên, nên trường hợp "ảnh không có trong thư viện" tính lại được sau bằng cách bỏ
ảnh đúng ra (report.py), các tấm gần giống vẫn còn.
"""
import argparse
import json
import sys
import time
from multiprocessing import Pool

import cv2
import numpy as np
from PIL import Image, ImageDraw

MEAN = np.array([0.485, 0.456, 0.406], np.float32)
STD = np.array([0.229, 0.224, 0.225], np.float32)
QUERY_EDGE = 720
COARSE = 160  # cạnh dài ảnh thư viện ở bước dò thô (px)

# ── Giả lập ảnh khách gửi ─────────────────────────────────────────────────────────────────────────────────────


def fit(img, edge):
    s = edge / max(img.shape[:2])
    return img if s >= 1 else cv2.resize(img, None, fx=s, fy=s, interpolation=cv2.INTER_AREA)


def jpeg(img, quality):
    return cv2.imdecode(cv2.imencode(".jpg", img, [cv2.IMWRITE_JPEG_QUALITY, quality])[1], cv2.IMREAD_COLOR)


def crop(img, keep, rng):
    h, w = img.shape[:2]
    ch, cw = int(h * keep), int(w * keep)
    y, x = rng.integers(0, h - ch + 1), rng.integers(0, w - cw + 1)
    return img[y : y + ch, x : x + cw]


def screenshot(img, rng, zoom):
    """Ảnh chụp màn hình điện thoại 1080×2340: nền đen hoặc trắng, thanh trạng thái, nút bấm, chữ."""
    W, H = 1080, 2340
    dark = rng.random() < 0.6
    bg, ink = ((0, 0, 0), (235, 235, 235)) if dark else ((255, 255, 255), (40, 40, 40))
    if zoom:  # phóng to cho ảnh tràn chiều ngang, mất hai bên
        s = zoom * max(W / img.shape[1], 1500 / img.shape[0])
    else:
        s = min(W / img.shape[1], 1900 / img.shape[0])
    p = cv2.resize(img, None, fx=s, fy=s, interpolation=cv2.INTER_AREA if s < 1 else cv2.INTER_CUBIC)
    if p.shape[1] > W:
        x = rng.integers(0, p.shape[1] - W + 1)
        p = p[:, x : x + W]
    if p.shape[0] > 1900:
        y = rng.integers(0, p.shape[0] - 1900 + 1)
        p = p[y : y + 1900]
    page = np.full((H, W, 3), bg, np.uint8)
    y, x = 180 + (1900 - p.shape[0]) // 2, (W - p.shape[1]) // 2
    page[y : y + p.shape[0], x : x + p.shape[1]] = p
    im = Image.fromarray(page)
    d = ImageDraw.Draw(im)
    d.text((60, 40), "09:41", fill=ink, font_size=44)
    d.rectangle((930, 45, 1010, 80), outline=ink, width=4)
    d.text((140, 115), "Studio Cuoi", fill=ink, font_size=46)
    for i in range(4):
        d.ellipse((110 + i * 250, 2180, 180 + i * 250, 2250), outline=ink, width=6)
    return jpeg(np.array(im), 80)


def straighten(img, rng):
    """Xoay 2–4° rồi cắt phần lệch."""
    a = rng.uniform(2, 4) * rng.choice([-1, 1])
    h, w = img.shape[:2]
    r = cv2.warpAffine(img, cv2.getRotationMatrix2D((w / 2, h / 2), a, 1), (w, h), flags=cv2.INTER_CUBIC)
    m = int(np.ceil(np.sin(np.radians(abs(a))) * max(h, w) / 2)) + 2
    return r[m : h - m, m : w - m]


def phone_photo(img, rng):
    """Chụp lại màn hình máy tính bằng điện thoại: méo phối cảnh nhẹ, mờ, sáng lệch, nhiễu."""
    img = fit(img, 1100)
    h, w = img.shape[:2]
    pad = int(0.08 * max(h, w))
    dst = np.float32([[pad, pad], [w + pad, pad], [w + pad, h + pad], [pad, h + pad]])
    dst += rng.uniform(-0.035, 0.035, (4, 2)).astype(np.float32) * max(h, w)
    M = cv2.getPerspectiveTransform(np.float32([[0, 0], [w, 0], [w, h], [0, h]]), dst)
    out = cv2.warpPerspective(img, M, (w + 2 * pad, h + 2 * pad), borderValue=(28, 26, 25)).astype(np.float32)
    out = cv2.GaussianBlur(out, (0, 0), 1.1)
    ramp = np.linspace(rng.uniform(0.75, 1), rng.uniform(0.9, 1.15), out.shape[1])[None, :, None]
    out = out * ramp + rng.normal(0, 4, out.shape)
    return jpeg(np.clip(out, 0, 255).astype(np.uint8), 75)


def logo(img, rng):
    im = Image.fromarray(fit(img, 1280))
    d = ImageDraw.Draw(im)
    w, h = im.size
    d.text((w * 0.3, h * 0.45), "STUDIO PROOF", fill=(255, 255, 255), font_size=int(w * 0.07))
    d.text((w * 0.05, h * 0.92), "0123 - chon tam nay nha", fill=(235, 30, 30), font_size=int(w * 0.04))
    return jpeg(np.array(im), 70)


# (tên, dùng ảnh dựng lại từ RAW?, hàm)
KINDS = [
    ("nén 1280, màu máy", False, lambda a, r: jpeg(fit(a, 1280), 60)),
    ("đổi màu, nén 1280", True, lambda a, r: jpeg(fit(a, 1280), 60)),
    ("đổi màu, nén 720", True, lambda a, r: jpeg(fit(a, 720), 40)),
    ("cắt còn 80%", True, lambda a, r: jpeg(fit(crop(a, 0.8, r), 960), 60)),
    ("cắt còn 60%", True, lambda a, r: jpeg(fit(crop(a, 0.6, r), 960), 60)),
    ("chụp màn hình", True, lambda a, r: screenshot(a, r, 0)),
    ("chụp màn hình, phóng to", True, lambda a, r: screenshot(a, r, r.uniform(1, 1.3))),
    ("đen trắng", True, lambda a, r: jpeg(cv2.cvtColor(cv2.cvtColor(fit(a, 1280), 6), 8), 60)),
    ("xoay 2–4° rồi cắt", True, lambda a, r: jpeg(fit(straighten(a, r), 1280), 60)),
    ("chèn chữ", True, logo),
    ("chụp lại màn hình bằng máy khác", True, phone_photo),
]

# ── Tìm ───────────────────────────────────────────────────────────────────────────────────────────────────────


def longest_run(ok, gap):
    """Đoạn `True` dài nhất, cho phép đứt quãng tối đa `gap` phần tử."""
    idx = np.flatnonzero(ok)
    if len(idx) == 0:
        return 0, len(ok)
    parts = np.split(idx, np.flatnonzero(np.diff(idx) > gap) + 1)
    best = max(parts, key=lambda p: p[-1] - p[0])
    return best[0], best[-1] + 1


def trim(img):
    """Cắt nền phẳng quanh ảnh (ảnh chụp màn hình). Nền = màu chiếm đa số ở bốn mép; không có thì giữ nguyên."""
    g = fit(img, 800).astype(np.int16)
    k = img.shape[0] / g.shape[0]
    edge = np.concatenate([g[:6].reshape(-1, 3), g[-6:].reshape(-1, 3)])
    bg = np.median(edge, 0)
    if (np.abs(edge - bg).max(1) <= 6).mean() < 0.7:
        return img
    diff = np.abs(g - bg).max(2) > 8
    y0, y1 = longest_run(diff.mean(1) > 0.4, 6)
    x0, x1 = longest_run(diff[y0:y1].mean(0) > 0.4, 6)
    if (y1 - y0) < 0.1 * g.shape[0] or (x1 - x0) < 0.2 * g.shape[1]:
        return img
    return img[int(y0 * k) : int(y1 * k), int(x0 * k) : int(x1 * k)]


def embed(session, img):
    """Embedding chuẩn hoá L2, cùng tiền xử lý với crates/pa-ai/src/embedding.rs."""
    h, w = img.shape[:2]
    s = 224 / min(h, w)
    nw, nh = max(round(w * s), 224), max(round(h * s), 224)
    p = np.asarray(Image.fromarray(img).resize((nw, nh), Image.BICUBIC), np.float32) / 255
    y, x = (nh - 224) // 2, (nw - 224) // 2
    t = ((p[y : y + 224, x : x + 224] - MEAN) / STD).transpose(2, 0, 1)[None]
    v = session.run(["embedding"], {session.get_inputs()[0].name: t})[0][0]
    return v / np.linalg.norm(v)


def local_norm(g, sigma):
    """Chuẩn hoá tương phản cục bộ: bỏ khác biệt về sáng, màu và đường cong."""
    g = g.astype(np.float32)
    m = cv2.GaussianBlur(g, (0, 0), sigma)
    v = cv2.GaussianBlur(g * g, (0, 0), sigma) - m * m
    return (g - m) / np.sqrt(np.maximum(v, 0) + 9)


def similarity(q, lib, M):
    """So ảnh thư viện (kéo về khung của `q` bằng ma trận `M` 2×3) với `q`.

    Trả `(ncc, p10, che phủ)`: tương quan toàn ảnh, bách phân vị 10 của tương quan từng ô 8×8, phần khung có ảnh.
    """
    h, w = q.shape
    warped = cv2.warpAffine(lib, M, (w, h), flags=cv2.INTER_AREA)
    mask = cv2.warpAffine(np.ones(lib.shape, np.uint8), M, (w, h), flags=cv2.INTER_NEAREST)
    mask = cv2.erode(mask, np.ones((9, 9), np.uint8), borderValue=1)
    cover = float(mask.mean())
    if cover < 0.5:
        return 0.0, 0.0, cover
    a, b = local_norm(cv2.GaussianBlur(q, (0, 0), 1), 5), local_norm(cv2.GaussianBlur(warped, (0, 0), 1), 5)
    a, b = a * mask, b * mask

    def cells(x):
        return cv2.resize(x, (8, 8), interpolation=cv2.INTER_AREA).ravel()

    ab, aa, bb = cells(a * b), cells(a * a), cells(b * b)
    ncc = ab.sum() / max(np.sqrt(aa.sum() * bb.sum()), 1e-6)
    textured = (aa > 0.08) & (bb > 0.08)
    per = ab[textured] / np.sqrt(aa[textured] * bb[textured])
    return float(ncc), float(np.percentile(per, 10)) if len(per) >= 8 else 0.0, cover


def align_sift(q, feat, lib, feat_lib):
    """Căn khớp bằng SIFT + RANSAC (dời, xoay, co giãn). Trả ma trận thư viện → truy vấn."""
    (kq, dq), (kl, dl) = feat, feat_lib
    if dq is None or dl is None or len(dq) < 8 or len(dl) < 8:
        return None
    pairs = cv2.BFMatcher().knnMatch(dq, dl, k=2)
    good = [m for m, n in pairs if m.distance < 0.8 * n.distance]
    if len(good) < 6:
        return None
    src = np.float32([kl[m.trainIdx] for m in good])
    dst = np.float32([kq[m.queryIdx] for m in good])
    M, _ = cv2.estimateAffinePartial2D(src, dst, method=cv2.RANSAC, ransacReprojThreshold=3)
    return M


def coarse(q, lib):
    """Dò thô: thử nhiều cỡ của `q` trên ảnh thư viện cạnh dài COARSE, chỉ dời và co giãn. Trả `(điểm, ma trận)`."""
    sl = COARSE / max(lib.shape)
    pad = 10
    small = local_norm(cv2.resize(lib, None, fx=sl, fy=sl, interpolation=cv2.INTER_AREA), 4)
    small = cv2.copyMakeBorder(small, pad, pad, pad, pad, cv2.BORDER_CONSTANT)
    best = (-1.0, None)
    limit = min((small.shape[0]) / q.shape[0], (small.shape[1]) / q.shape[1])
    s = limit
    while s > limit * 0.38:
        t = local_norm(cv2.resize(q, None, fx=s, fy=s, interpolation=cv2.INTER_AREA), 4)
        t = t[: small.shape[0], : small.shape[1]]
        _, v, _, (x, y) = cv2.minMaxLoc(cv2.matchTemplate(small, t, cv2.TM_CCOEFF_NORMED))
        if v > best[0]:
            k = sl / s  # px thư viện → px truy vấn
            best = (v, np.float32([[k, 0, (pad - x) / s], [0, k, (pad - y) / s]]))
        s *= 0.965
    return best


def refine(q, lib, M):
    """Tinh chỉnh ma trận affine bằng ECC ở nửa cỡ; hỏng thì giữ ma trận thô."""
    half = np.float32([[0.5, 0], [0, 0.5]])
    a = local_norm(cv2.resize(q, None, fx=0.5, fy=0.5, interpolation=cv2.INTER_AREA), 6)
    b = local_norm(cv2.GaussianBlur(lib, (0, 0), 1), 10)
    inv = cv2.invertAffineTransform(np.float32(np.hstack([half @ M[:, :2], half @ M[:, 2:]])))
    try:
        stop = (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_COUNT, 40, 1e-4)
        _, inv = cv2.findTransformECC(a, b, inv.astype(np.float32), cv2.MOTION_AFFINE, stop, None, 5)
    except cv2.error:
        return M
    M2 = cv2.invertAffineTransform(inv)
    return np.float32(np.hstack([2 * M2[:, :2], 2 * M2[:, 2:]]))


STATE = {}


def init(work, model):
    import onnxruntime as ort

    cv2.setNumThreads(1)
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 1
    lib = np.load(f"{work}/lib.npz")
    STATE.update(
        work=work,
        session=ort.InferenceSession(model, opts, providers=["CPUExecutionProvider"]),
        emb=lib["emb"],
        size=lib["size"],
        previews=lib["previews"],
        gray=np.load(f"{work}/gray.npy", mmap_mode="r"),
        sift=cv2.SIFT_create(800),
        feats={},
    )


def lib_gray(j):
    h, w = STATE["size"][j]
    return np.ascontiguousarray(STATE["gray"][j, :h, :w])


def features(g):
    k, d = STATE["sift"].detectAndCompute(g, None)
    return np.float32([p.pt for p in k]), d


def run(job):
    i, kind, k = job
    name, alt, make = KINDS[kind]
    rng = np.random.default_rng(i * 100 + kind)
    path = f"{STATE['work']}/alt/{i}.jpg" if alt else str(STATE["previews"][i])
    sent = make(cv2.imread(path)[:, :, ::-1].copy(), rng)
    t0 = time.perf_counter()
    cut = trim(sent)
    cos = STATE["emb"] @ embed(STATE["session"], cut)
    if cut.shape != sent.shape:
        cos = np.maximum(cos, STATE["emb"] @ embed(STATE["session"], sent))
    order = np.argsort(-cos)
    rank = int(np.flatnonzero(order == i)[0])
    cand = order[:k]
    q = cv2.cvtColor(fit(cut, QUERY_EDGE), cv2.COLOR_RGB2GRAY)
    t_embed = time.perf_counter() - t0
    row = {"photo": i, "kind": kind, "rank": rank, "cand": cand.tolist(), "embed_s": t_embed}
    if k == 0:  # chỉ đo hạng của embedding
        return row

    t0 = time.perf_counter()
    feat = features(q)
    out = []
    for j in cand:
        j = int(j)
        g = lib_gray(j)
        if j not in STATE["feats"]:
            t1 = time.perf_counter()
            STATE["feats"][j] = features(g)
            t0 += time.perf_counter() - t1  # đặc trưng thư viện tính trước được, không tính vào truy vấn
        M = align_sift(q, feat, g, STATE["feats"][j])
        out.append(similarity(q, g, M) if M is not None else (0.0, 0.0, 0.0))
    row["sift"], row["sift_s"] = out, time.perf_counter() - t0

    t0 = time.perf_counter()
    grays = [lib_gray(int(j)) for j in cand]
    rough = [coarse(q, g) for g in grays]
    top = np.argsort([-r[0] for r in rough])[:4]  # chỉ tinh chỉnh 4 tấm khớp thô tốt nhất
    out = [(0.0, 0.0, 0.0)] * len(grays)
    for n in top:
        if rough[n][1] is not None:
            out[n] = similarity(q, grays[n], refine(q, grays[n], rough[n][1]))
    row["ecc"], row["ecc_s"] = out, time.perf_counter() - t0
    row["coarse"] = [float(r[0]) for r in rough]
    return row


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser()
    p.add_argument("work")
    p.add_argument("model")
    p.add_argument("--step", type=int, default=4, help="lấy 1 trong mỗi N ảnh làm truy vấn")
    p.add_argument("--k", type=int, default=16, help="số ứng viên; 0 = chỉ đo hạng của embedding")
    p.add_argument("--procs", type=int, default=4)
    p.add_argument("--out", default="rows.json")
    a = p.parse_args()
    n = len(np.load(f"{a.work}/lib.npz")["emb"])
    jobs = [(i, kind, a.k) for i in range(0, n, a.step) for kind in range(len(KINDS))]
    t = time.perf_counter()
    with Pool(a.procs, init, (a.work, a.model)) as pool:
        rows = pool.map(run, jobs, chunksize=8)
    json.dump({"kinds": [k[0] for k in KINDS], "rows": rows}, open(f"{a.work}/{a.out}", "w"))
    print(f"{len(rows)} truy vấn, {time.perf_counter() - t:.0f} s")


if __name__ == "__main__":
    main()
