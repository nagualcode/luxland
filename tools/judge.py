"""The judge: the instrument against what it was measured from, note by note.

    python3 judge.py <folder with source.py> <luxland-render> [--tones 0,6] [--keys 40,60,80] [--vels 40,90,120] [--hold 2] [--total 2.4] [--table]

Both are played at the rate of the source, so they can be subtracted sample by sample.
    wave   what is left after subtracting, dB, 0-40 ms and 40-500 ms (0 = nothing in common)
    colour mean difference of the spectrum in third octaves, dB, 30-300 ms and 0.4-1.6 s, over the bands
           that are within 36 dB of the loudest once weighted as the ear does (A)
    fade   mean difference of the loudness in 25 ms windows, dB, down to -45 dB
    hit    mean difference of the first 40 ms, in 5 ms windows and octaves, dB, over what is within 40 dB of
           the loudest, weighted the same way
"""
import argparse
import subprocess
import sys
import tempfile
import numpy as np


def db(a):
    return 20 * np.log10(np.abs(a) + 1e-9)


CENTRES = 1000 * 2 ** (np.arange(-16, 14) / 3)


def ear(f):
    """A-weighting, dB."""
    q = f ** 2
    return 2 + 20 * np.log10(12194 ** 2 * q ** 2 / ((q + 20.6 ** 2) * np.sqrt((q + 107.7 ** 2) * (q + 737.9 ** 2)) * (q + 12194 ** 2)))


def thirds(x, rate, a, b):
    s = x[int(a * rate):int(b * rate)]
    p = np.abs(np.fft.rfft(s * np.hanning(len(s)))) ** 2
    f = np.fft.rfftfreq(len(s), 1 / rate)
    return np.array([10 * np.log10(p[(f >= q * 2 ** (-1 / 6)) & (f < q * 2 ** (1 / 6))].sum() + 1e-12) for q in CENTRES if q < rate * 0.46])


OCTAVES = np.array([60, 125, 250, 500, 1000, 2000, 4000, 8000])


def onset(x, rate, w=0.005, n=8):
    out = []
    for i in range(n):
        s = x[int(i * w * rate):int((i + 2) * w * rate)]
        p = np.abs(np.fft.rfft(s * np.hanning(len(s)), 1024)) ** 2
        f = np.fft.rfftfreq(1024, 1 / rate)
        out.append([10 * np.log10(p[(f >= q) & (f < 2 * q)].sum() + 1e-12) for q in OCTAVES if 2 * q <= rate / 2])
    return np.array(out)


def compare(x, y, rate):
    m = min(len(x), len(y))
    x, y = x[:m], y[:m]
    a, b, c = int(0.04 * rate), int(0.5 * rate), int(0.0)
    r = x - y
    out = {"wave0": db(np.linalg.norm(r[c:a]) / np.linalg.norm(x[c:a])), "wave1": db(np.linalg.norm(r[a:b]) / np.linalg.norm(x[a:b]))}
    for name, t0, t1 in (("colour0", 0.03, 0.3), ("colour1", 0.4, 1.6)):
        p, q = thirds(x, rate, t0, t1), thirds(y, rate, t0, t1)
        heard = p + ear(CENTRES[:len(p)])
        ok = heard > heard.max() - 36
        out[name] = np.abs(p - q)[ok].mean()
        out[name + "max"] = np.abs(p - q)[ok].max()
    w = int(0.025 * rate)
    e = [np.sqrt(np.convolve(z ** 2, np.ones(w) / w, "valid")[::w]) for z in (x, y)]
    ok = db(e[0]) > db(e[0].max()) - 45
    out["fade"] = np.abs(db(e[0]) - db(e[1]))[ok].mean()
    p, q = onset(x, rate), onset(y, rate)
    heard = p + ear(1.4 * OCTAVES[:p.shape[1]])
    ok = heard > heard.max() - 40
    out["hit"] = np.abs(p - q)[ok].mean()
    return out


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("source")
    ap.add_argument("render")
    ap.add_argument("--tones", default=",".join(map(str, range(16))))
    ap.add_argument("--keys", default="28,36,43,50,57,60,64,69,76,83,90,97,104")
    ap.add_argument("--vels", default="35,70,100,124")
    ap.add_argument("--hold", type=float, default=2.0)
    ap.add_argument("--total", type=float, default=2.4)
    ap.add_argument("--table", action="store_true")
    o = ap.parse_args()
    sys.path.insert(0, o.source)
    from source import note, NAMES, RATE
    jobs = [(t, k, v) for t in map(int, o.tones.split(",")) for k in map(int, o.keys.split(",")) for v in map(int, o.vels.split(","))]
    with tempfile.TemporaryDirectory() as d:
        open(d + "/jobs", "w").write("\n".join(f"{t} {k} {v} {o.hold} {o.total} {RATE[t]}" for t, k, v in jobs))
        subprocess.run([o.render, "notes", d + "/jobs", d + "/out"], check=True)
        y = np.fromfile(d + "/out", np.float32).astype(float)
    at, rows = 0, []
    for t, k, v in jobs:
        n = int(o.total * RATE[t] + 1e-3)
        x, rate = note(t, k, v, o.hold, o.total)
        r = compare(x, y[at:at + n], rate)
        at += n
        rows.append((t, k, v, r))
        if o.table:
            print(f"{NAMES[t]:9s} {k:3d} v{v:3d} " + " ".join(f"{n_} {q:5.1f}" for n_, q in r.items()))
    print(f"{'':9s} {'wave 0-40':>10s} {'40-500':>7s} {'colour':>7s} {'(worst)':>8s} {'later':>6s} {'(worst)':>8s} {'fade':>5s} {'hit':>5s}")
    for t in sorted({r[0] for r in rows}):
        q = [r[3] for r in rows if r[0] == t]
        g = lambda n_, f=np.median: f([z[n_] for z in q])
        print(f"{NAMES[t]:9s} {g('wave0'):10.1f} {g('wave1'):7.1f} {g('colour0'):7.2f} {g('colour0max', np.max):8.1f} {g('colour1'):6.2f} {g('colour1max', np.max):8.1f} {g('fade'):5.2f} {g('hit'):5.2f}")
