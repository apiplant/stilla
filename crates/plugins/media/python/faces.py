# Face grouping for the Photos kind: run InsightFace (ArcFace embeddings) over
# a library and greedily cluster the faces. Writes one JSON object on stdout:
#
#   {"clusters": [{"photos": [item id, ...], "centroid": [f32, ...]}],
#    "faces": [{"item": id, "cluster": 0, "bbox": [x, y, w, h]}]}
#
# Bounding boxes are fractions of the picture (0..1) so the UI can draw them
# over a scaled-down copy. Any failure prints {"clusters": [], "faces": [],
# "error": "..."} and the Rust side keeps the clusters it had.
import json
import sys

import numpy as np


def main():
    with open(sys.argv[1]) as f:
        entries = json.load(f)

    try:
        import cv2
        from insightface.app import FaceAnalysis

        app = FaceAnalysis(name="buffalo_l")
        app.prepare(ctx_id=-1, det_size=(640, 640))
    except Exception as e:  # no model, no numpy, no disk: not fatal
        print(json.dumps({"clusters": [], "faces": [], "error": str(e)}))
        return

    clusters = []  # {"photos": set, "embs": [..], "centroid": np}
    faces = []

    def add(emb, pid, bbox, h, w):
        best, best_idx = 0.0, None
        for i, c in enumerate(clusters):
            sim = float(np.dot(c["centroid"], emb))
            if sim > best:
                best, best_idx = sim, i
        if best_idx is not None and best >= 0.45:
            c = clusters[best_idx]
            c["photos"].add(pid)
            c["embs"].append(emb)
            cen = np.mean(c["embs"], axis=0)
            n = np.linalg.norm(cen)
            c["centroid"] = cen / n if n > 0 else cen
            idx = best_idx
        else:
            clusters.append({"photos": {pid}, "embs": [emb], "centroid": emb})
            idx = len(clusters) - 1
        if bbox is None:
            faces.append({"item": pid, "cluster": idx})
        else:
            x1, y1, x2, y2 = [float(v) for v in bbox]
            faces.append(
                {
                    "item": pid,
                    "cluster": idx,
                    "bbox": [
                        max(0.0, x1 / w),
                        max(0.0, y1 / h),
                        max(0.0, min(1.0, (x2 - x1) / w)),
                        max(0.0, min(1.0, (y2 - y1) / h)),
                    ],
                }
            )

    for e in entries:
        pid = e["id"]
        try:
            img = cv2.imread(e["path"])
        except Exception:
            img = None
        if img is None:
            continue
        h, w = img.shape[:2]
        if not h or not w:
            continue
        try:
            found = app.get(img)
        except Exception:
            continue
        for fc in found:
            emb = np.asarray(fc.embedding, dtype=np.float32)
            n = np.linalg.norm(emb)
            if n <= 0:
                continue
            add(emb / n, pid, getattr(fc, "bbox", None), h, w)

    out = {
        "clusters": [
            {
                "photos": sorted(c["photos"]),
                "centroid": [float(x) for x in c["centroid"]],
            }
            for c in clusters
            if c["photos"]
        ],
        "faces": faces,
    }
    print(json.dumps(out))


if __name__ == "__main__":
    main()
