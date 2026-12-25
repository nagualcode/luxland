"""Listens to every zone of every tone and writes down what it heard, one file per zone.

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
from recipe import Recipe

LONG = (127, 96, 64, 32)


def seconds(key):
    return 14.0 if key < 36 else 12.0 if key < 48 else 10.0 if key < 60 else 8.0 if key < 72 else 6.0


def one(job):
    tone, lo, hi, folder = job
    path = os.path.join(folder, f"{tone:02d}-{lo:03d}.npz")
    if os.path.exists(path):
        return path + " (kept)"
    t = time.time()
    key = (lo + hi) // 2
    try:
        h = Heard(note, tone, key, LONG, seconds(key))
        q = Recipe(h, note, tone)
        keys = np.arange(lo, hi + 1)
        pitch = np.array([np.zeros(h.k) if k == key else h.pitches(note, tone, int(k)) for k in keys])
        rel = h.release(note, tone)
        start, sure = h.start(note, tone, keys, pitch, 0.00035 if h.rate < 30000 else 0.000375)
    except Exception as e:
        return f"{path} FAILED {type(e).__name__}: {e}"
    r, x, rate = h.left(127), h.x[127], h.rate
    share = lambda r, x, a, b: float(db(np.linalg.norm(r[int(a * rate):int(b * rate)]) / np.linalg.norm(x[int(a * rate):int(b * rate)])))
    score = [share(r, x, a, b) for a, b in ((0.03, 0.1), (0.1, 0.4), (0.4, 1.5), (1.5, 4))]
    hit = [share(q.after[v], q.x[v] * q.norm[v], 0, 0.04) for v in (4, 14, 23)]
    bends = np.zeros((h.k, 12))
    shape = np.zeros((h.k, 8, 12))
    for k, (at, z) in enumerate(q.nodes):
        bends[k, :len(at)] = at
        shape[k, :len(z), :len(at)] = z
    np.savez_compressed(path, tone=tone, lo=lo, hi=hi, key=key, rate=rate, f=h.f, g=h.g, label=h.label, loose=np.array(sorted(h.loose), int),
                        level=q.level, bends=np.array([len(n[0]) for n in q.nodes]), time=bends, shape=shape, on=q.on, settled=q.settled,
                        atoms=q.atoms, gain=q.gain, pitch=pitch, release=rel, start=start, sure=sure, score=score, hit=hit,
                        frames=h.frames, env=np.array([h.env[v] for v in LONG]))
    return f"{path} key {key} P {len(h.f)} K {h.k} loose {len(h.loose)} score {' '.join(f'{s:.0f}' for s in score)} hit {' '.join(f'{s:.0f}' for s in hit)} start {start * 1000:.2f} ms ({sure:.2f})  {time.time() - t:.0f} s"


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
