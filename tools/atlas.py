"""First round: listens to one key of every zone of every tone, and writes down which partials there
are, which of them fade together, and how far each strand is out of tune on the other keys. One file
per zone; `keys.py` goes on from there.

    python3 atlas.py <folder with source.py> <zones.json> <output folder> [processes] [tone ...]
"""
import json
import os
import sys
import time
import numpy as np

sys.path.insert(0, sys.argv[1])
from source import note, NAMES
from listen import Heard, db

LONG = (127, 96, 64, 32)


def seconds(key):
    return 14.0 if key < 36 else 12.0 if key < 48 else 10.0 if key < 60 else 8.0 if key < 72 else 6.0


def share(r, x, rate, a, b):
    return float(db(np.linalg.norm(r[int(a * rate):int(b * rate)]) / (np.linalg.norm(x[int(a * rate):int(b * rate)]) + 1e-9)))


def one(job):
    tone, lo, hi, folder = job
    path = os.path.join(folder, f"{tone:02d}-{lo:03d}.npz")
    if os.path.exists(path):
        return path + " (kept)"
    t, best = time.time(), None
    # The middle key first; if it is not understood, one of the others may be.
    for key in sorted(range(lo, hi + 1), key=lambda k: abs(k - (lo + hi) // 2)):
        try:
            h = Heard(note, tone, key, LONG, seconds(key))
        except Exception as e:
            print(f"{path} key {key}: {type(e).__name__}: {e}", flush=True)
            continue
        r, x, rate = h.left(127), h.x[127], h.rate
        score = [share(r, x, rate, a, b) for a, b in ((0.03, 0.1), (0.1, 0.4), (0.4, 1.5), (1.5, 4))]
        if best is None or max(score[:2]) < max(best[1][:2]):
            best = (h, score)
        if max(score[:2]) < -12:
            break
    if best is None:
        return f"{path} FAILED"
    h, score = best
    keys = np.arange(lo, hi + 1)
    pitch = np.array([np.zeros(h.k) if k == h.key else h.pitches(note, tone, int(k)) for k in keys])
    np.savez_compressed(path, tone=tone, lo=lo, hi=hi, key=h.key, rate=h.rate, f=h.f, g=h.g, label=h.label, loose=np.array(sorted(h.loose), int),
                        pitch=pitch, score=score, frames=h.frames, env=np.array([h.env[v] for v in LONG]))
    return f"{path} key {h.key} P {len(h.f)} K {h.k} loose {len(h.loose)} score {' '.join(f'{s:.0f}' for s in score)}  {time.time() - t:.0f} s"


if __name__ == "__main__":
    from multiprocessing import Pool
    zones, folder = json.load(open(sys.argv[2])), sys.argv[3]
    procs = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    only = [int(a) for a in sys.argv[5:]]
    os.makedirs(folder, exist_ok=True)
    jobs = []
    for t, name in enumerate(NAMES):
        z = zones[name] + [109]
        jobs += [(t, a, b - 1, folder) for a, b in zip(z, z[1:]) if not only or t in only]
    # The middle of the keyboard first: that is where mistakes are heard.
    jobs.sort(key=lambda j: abs((j[1] + j[2]) / 2 - 60))
    print(len(jobs), "zones", flush=True)
    with Pool(procs, maxtasksperchild=12) as pool:
        for s in pool.imap_unordered(one, jobs, chunksize=1):
            print(s, flush=True)
