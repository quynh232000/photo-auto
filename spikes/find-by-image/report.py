"""Tổng hợp kết quả của measure.py.

Chạy: python report.py <thư mục làm việc> <ranks.json> <rows.json>

- "Có trong thư viện": ảnh đúng nằm trong thư viện như bình thường.
- "Không có": bỏ ảnh đúng khỏi danh sách ứng viên; các tấm gần giống vẫn còn, nên đây là trường hợp dễ nhầm nhất.
- Ngưỡng chọn trên nửa đầu buổi chụp (theo giờ), đo trên nửa sau.
"""
import json
import sys

import numpy as np

sys.stdout.reconfigure(encoding="utf-8")
work, ranks, rows = sys.argv[1:4]
R = json.load(open(f"{work}/{ranks}"))
D = json.load(open(f"{work}/{rows}"))
kinds = D["kinds"]
n_lib = len(np.load(f"{work}/lib.npz")["emb"])
emb = np.load(f"{work}/lib.npz")["emb"]
sim = emb @ emb.T - 2 * np.eye(n_lib)
print(f"Thư viện {n_lib} ảnh; có tấm gần giống (cosine ≥ 0,95): {(sim.max(1) >= 0.95).sum()}, ≥ 0,90: {(sim.max(1) >= 0.9).sum()}")

print("\n## Hạng của ảnh đúng theo embedding")
print("| Kiểu | số | hạng 1 | ≤ 8 | ≤ 16 | ≤ 32 | ≤ 64 | tệ nhất |\n|---|---|---|---|---|---|---|---|")
for k, name in enumerate(kinds):
    r = np.array([x["rank"] for x in R["rows"] if x["kind"] == k])
    print(f"| {name} | {len(r)} | " + " | ".join(f"{(r < c).mean():.1%}" for c in (1, 8, 16, 32, 64)) + f" | {r.max() + 1} |")


def best(row, method, drop):
    """(ứng viên tốt nhất, điểm, p10, cách biệt với tấm thứ hai); `drop` bỏ ảnh đúng khỏi danh sách."""
    s = [(a, b, j) for (a, b, _), j in zip(row[method], row["cand"]) if not (drop and j == row["photo"])]
    s.sort(reverse=True)
    return s[0][2], s[0][0], s[0][1], s[0][0] - s[1][0]


half = n_lib / 2
for m in ("sift", "ecc"):
    print(f"\n## {m}: đúng ở hạng 1 sau căn khớp")
    print("| Kiểu | số | đúng | điểm ảnh đúng: p1 / trung vị | điểm tấm sai cao nhất: trung vị / p99 / max |\n|---|---|---|---|---|")
    for k, name in enumerate(kinds):
        x = [r for r in D["rows"] if r["kind"] == k]
        ok = [best(r, m, False)[0] == r["photo"] for r in x]
        pos = [r[m][r["cand"].index(r["photo"])][0] for r in x if r["photo"] in r["cand"]]
        neg = [best(r, m, True)[1] for r in x]
        print(f"| {name} | {len(x)} | {sum(ok)}/{len(x)} | {np.percentile(pos, 1):.2f} / {np.median(pos):.2f} |"
              f" {np.median(neg):.2f} / {np.percentile(neg, 99):.2f} / {max(neg):.2f} |")
    usable = [r for r in D["rows"] if kinds[r["kind"]] != "chụp lại màn hình bằng máy khác"]
    print("\nNhóm 'chắc chắn' (điểm ≥ T và hơn tấm thứ hai ≥ G); ngưỡng chọn ở nửa đầu, đo ở nửa sau, không kể ảnh chụp lại màn hình:")
    for use_p10 in (False, True):
        def rate(part, T, G, P):
            good = bad = ghost = 0
            for r in part:
                j, s, p, g = best(r, m, False)
                if s >= T and g >= G and p >= P:
                    good, bad = good + (j == r["photo"]), bad + (j != r["photo"])
                j, s, p, g = best(r, m, True)
                ghost += s >= T and g >= G and p >= P
            return good / len(part), bad / len(part), ghost / len(part)

        tune, test = [r for r in usable if r["photo"] < half], [r for r in usable if r["photo"] >= half]
        grid = [(rate(tune, T, G, P), T, G, P) for T in np.arange(0.5, 0.97, 0.03) for G in (0, 0.05, 0.1, 0.15, 0.2)
                for P in ((0, 0.3, 0.5, 0.6, 0.7, 0.8) if use_p10 else (-9,))]
        clean = [g for g in grid if g[0][1] + g[0][2] <= 0.0]
        pool = clean or grid
        (a, b, c), T, G, P = max(pool, key=lambda g: (g[0][0] - 50 * (g[0][1] + g[0][2]), g[2], g[1]))
        x = rate(test, T, G, P)
        print(f"- {'có' if use_p10 else 'không'} xét ô kém nhất: T={T:.2f} G={G} P={P}: chọn: đúng {a:.1%}, nhầm {b:.1%}, nhận bừa khi không có {c:.1%}"
              f" → đo: đúng {x[0]:.1%}, nhầm {x[1]:.1%}, nhận bừa {x[2]:.1%} ({len(test)} truy vấn)")
print("\nThời gian trung vị mỗi truy vấn (4 tiến trình cùng chạy, s):",
      {k: round(float(np.median([r[k] for r in D["rows"]])), 2) for k in ("embed_s", "sift_s", "ecc_s")})
