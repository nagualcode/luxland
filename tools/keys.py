"""Second round: every key by itself.

`atlas.py` finds out, on one key of every zone, which partials there are and which of them fade
together. Here every key of the zone is played again and gets a recipe of its own with those partials:
its own tuning, its own beats, its own knock.

    python3 keys.py <folder with source.py> <folder of atlas.py> <output folder> [processes] [tone:key ...]

Some keys do not take after their neighbours. With `--fresh` the keys named are heard from nothing, as
in the first round, and whichever recipe leaves less unexplained is kept.
"""
import glob
import os
import sys
import time
import numpy as np

sys.path.insert(0, sys.argv[1])
from source import note, NAMES
from listen import Heard, db, envelopes, follow, gains
from recipe import Recipe

LONG = (127, 96, 64, 32)


def seconds(key):
    return 12.0 if key < 40 else 10.0 if key < 55 else 8.0 if key < 72 else 6.0


class Key(Heard):
    """What `Heard` knows of a key, without finding the partials again."""

    def __init__(self, zone, tone, key):
        d = zone
        self.f0, self.key, self.long, self.seconds = 440 * 2 ** ((key - 69) / 12), key, LONG, seconds(key)
        self.x = {}
        for v in LONG:
            total = (self.seconds if v >= 90 else min(self.seconds, 7.0)) + 0.6
            self.x[v], self.rate = note(tone, key, v, total, total)
        rate, x = self.rate, self.x[LONG[0]]
        self.window = max(0.012, 1.6 / self.f0)
        self.frames = np.unique(np.round(np.concatenate([
            np.arange(max(0.008, 0.55 * self.window), 0.2, self.window / 2),
            np.arange(0.2, 0.6, max(0.02, self.window / 2)),
            np.arange(0.6, min(2.4, self.seconds), 0.05),
            np.arange(2.4, self.seconds, 0.1)]), 5))
        cents = d["pitch"][key - int(d["lo"])]
        f = d["f"] * 2 ** ((key - int(d["key"])) / 12 + cents[d["label"]] / 1200)
        there = f < 0.495 * rate
        label, k, self.loose = d["label"][there], d["env"].shape[1], {int(q) for q in d["loose"]}
        f = f[there]
        # Phases and levels first, with the fading of the neighbour ...
        early = self.frames[self.frames <= 2.6]
        e = np.array([follow(early, d["frames"], q) for q in d["env"][0]])
        g = gains(x, rate, f, label, e, early, 0.05, 1.0)
        # ... then the tuning: a strand that is a little off seems to turn.
        e = envelopes([x], rate, f, g, label, k, early, self.window, set(range(k)))[0]
        w = (early > 0.1) & (early < 2.2)
        for q in range(k):
            i = np.where(label == q)[0]
            if q in self.loose or not len(i):
                continue
            z = e[q][w]
            size = np.abs(z)
            if size.max() < 1e-4:
                continue
            a = np.unwrap(np.angle(z))
            m = size > size.max() * 0.06
            if m.sum() < 8:
                continue
            slope, _ = np.polyfit(early[w][m], a[m], 1, w=size[m])
            off = np.polyval(np.polyfit(early[w][m], a[m], 1, w=size[m]), early[w][m]) - a[m]
            lead = i[np.argmax(np.abs(g[i]))]
            c = slope / (2 * np.pi * f[lead])                # share of its pitch
            if abs(slope) < 2 * np.pi * 0.25 and np.average(np.abs(off), weights=size[m]) < 0.25:
                f[i] *= 1 + c
        early = self.frames[self.frames <= 2.3]
        e = np.array([follow(early, d["frames"], q) for q in d["env"][0]])
        g = gains(x, rate, f, label, e, early, 0.05, 1.0)
        for last in (False, False, True):
            self._settle(f, g, label, k, early, 2, 2.0)
            e = envelopes([self.x[v] for v in LONG], rate, self.f, self.g, self.label, self.k, self.frames, self.window, self.loose)
            if last or not self._prune(e):
                break
            f, g, label, k = self.f, self.g, self.label, self.k
        self.env = {v: e[i] for i, v in enumerate(LONG)}


def unexplained(score, hit):
    """What a recipe leaves over, as a share of the power."""
    s = np.nan_to_num(np.append(score[:3], np.mean(hit)), nan=0.0, posinf=0.0, neginf=-60.0)
    return float((10 ** (np.maximum(s, -45) / 10) * (0.5, 1, 1, 0.5)).sum())


def one(job):
    path, tone, key, folder, fresh = job
    out = os.path.join(folder, f"{tone:02d}-{key:03d}.npz")
    if os.path.exists(out) and not fresh:
        return out + " (kept)"
    t = time.time()
    try:
        h = Heard(note, tone, key, LONG, seconds(key)) if fresh else Key(np.load(path), tone, key)
        q = Recipe(h, note, tone)
        rel = h.release(note, tone)
    except Exception as e:
        return f"{out} FAILED {type(e).__name__}: {e}"
    r, x, rate = h.left(127), h.x[127], h.rate
    share = lambda r, x, a, b: float(db(np.linalg.norm(r[int(a * rate):int(b * rate)]) / np.linalg.norm(x[int(a * rate):int(b * rate)])))
    score = [share(r, x, a, b) for a, b in ((0.03, 0.1), (0.1, 0.4), (0.4, 1.5), (1.5, 4))]
    hit = [share(q.after[v], q.x[v] * q.norm[v], 0, 0.04) for v in (4, 14, 23)]
    said = f"score {' '.join(f'{s:.0f}' for s in score)} hit {' '.join(f'{s:.0f}' for s in hit)}"
    if fresh and os.path.exists(out):
        d = np.load(out)
        was, now = unexplained(d["score"], d["hit"]), unexplained(score, hit)
        said += f"  was {' '.join(f'{s:.0f}' for s in d['score'])}, {db(np.sqrt(now / was)):+.1f} dB"
        if now >= was:
            return f"{out} no better: {said}  {time.time() - t:.0f} s"
    bends, shape = np.zeros((h.k, 12)), np.zeros((h.k, 8, 12))
    for k, (at, z) in enumerate(q.nodes):
        bends[k, :len(at)] = at
        shape[k, :len(z), :len(at)] = z
    np.savez_compressed(out, tone=tone, lo=key, hi=key, key=key, rate=rate, f=h.f, g=h.g, label=h.label, loose=np.array(sorted(h.loose), int),
                        level=q.level, bends=np.array([len(n[0]) for n in q.nodes]), time=bends, shape=shape, on=q.on, settled=q.settled,
                        atoms=q.atoms, gain=q.gain, pitch=np.zeros((1, h.k)), release=rel, start=0.0004, score=score, hit=hit)
    return f"{out} P {len(h.f)} K {h.k} loose {len(h.loose)} {said}  {time.time() - t:.0f} s"


if __name__ == "__main__":
    from multiprocessing import Pool
    fresh = "--fresh" in sys.argv
    args = [a for a in sys.argv if a != "--fresh"]
    zones, folder = args[2], args[3]
    procs = int(args[4]) if len(args) > 4 else 1
    only = [tuple(map(int, a.split(":"))) for a in args[5:]]
    os.makedirs(folder, exist_ok=True)
    jobs = []
    for p in sorted(glob.glob(os.path.join(zones, "*.npz"))):
        d = np.load(p)
        jobs += [(p, int(d["tone"]), k, folder, fresh) for k in range(int(d["lo"]), int(d["hi"]) + 1) if not only or (int(d["tone"]), k) in only]
    # In the order they were asked for, or from the middle outwards.
    jobs.sort(key=lambda j: only.index(j[1:3]) if only else abs(j[2] - 60))
    print(len(jobs), "keys", flush=True)
    with Pool(procs, maxtasksperchild=40) as pool:
        for s in pool.imap_unordered(one, jobs, chunksize=1):
            print(s, flush=True)
