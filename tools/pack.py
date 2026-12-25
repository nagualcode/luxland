"""Writes assets/atlas.bin from what `keys.py` heard.

    python3 pack.py <folder with the .npz files> <out.bin> [--partial]

Layout (little endian; the reader is src/dsp/atlas.rs):
    "LUXLAND1", tones, 12 and the strengths of the levels, 4 and the strengths of the fadings
    per tone:   kHz, zones
    per zone:   lowest, highest and heard key (one zone a key, but it need not be), strands, partials,
                grains, start (0.01 ms)
      strand:   partials, on (2 ms * (2^(c / 40) - 1)), release (2 * 2^(c / 26.7) dB/s), bends (+128: loose),
                12 levels (14 - 0.45 c dB, 255 silent), when it bends (4 ms * (2^(c / 21) - 1)),
                4 x bends fadings (-0.45 c dB), if loose 4 x bends phases (i16, 0.005 rad),
                cents per key (i16, hundredths)
      partial:  frequency (u24, 20 kHz / 2^24), gain (-0.3 dB), phase (1/256 turn), by strand
      grain:    frequency (u16, 0.25 Hz), at (0.35 ms), rise and fall (0.1 ms * 2^(c / 24)),
                gain (30 - 0.4 c dB), phase, strand
"""
import glob
import os
import struct
import sys
import numpy as np
from recipe import LEVEL_AT, SHAPE_AT


def db(a):
    return 20 * np.log10(np.abs(a) + 1e-12)


def code(x, lo=0, hi=255):
    return int(np.clip(round(float(x)), lo, hi))


def time_code(t):
    return code(21 * np.log2(1 + t / 0.004))


def time_of(c):
    return 0.004 * (2 ** (c / 21) - 1)


def turn(z):
    return int(round(np.angle(z) / (2 * np.pi) * 256)) % 256


def audible(f, level):
    """Masking, roughly: which of these sines would be missed. level: [moment, partial] dB."""
    bark = 13 * np.arctan(0.00076 * f) + 3.5 * np.arctan((f / 7500) ** 2)
    keep = np.zeros(len(f), bool)
    for l in level:
        z = bark[:, None] - bark[None, :]                    # i over j
        spread = np.where(z >= 0, 11 * z, -27 * z)
        cover = l[None, :] - 24 - spread
        np.fill_diagonal(cover, -999)
        keep |= (l > cover.max(1) - 9) & (l > l.max() - 68)
    return keep


def zone(path):
    d = np.load(path)
    lo, hi, key = int(d["lo"]), int(d["hi"]), int(d["key"])
    f, g, label, lev = d["f"], d["g"], d["label"], d["level"]
    loose = {int(k) for k in d["loose"]}
    at = [d["time"][k, :n] for k, n in enumerate(d["bends"])]
    z = [d["shape"][k, :, :n] for k, n in enumerate(d["bends"])]

    def env(k, u, j):
        return np.interp(u, at[k], z[k][j])

    moments = np.array([[lev[l, -1] + env(l, u, 3) + db(abs(a)) for l, a in zip(label, g)] for u in (0.03, 0.15, 0.6)] + [[lev[l, 5] + env(l, u, 1) + db(abs(a)) for l, a in zip(label, g)] for u in (0.03, 0.3)])
    keep = audible(f, moments)
    order = np.argsort(-moments[0])
    if keep.sum() > 216:
        rank = np.empty(len(f), int)
        rank[order] = np.arange(len(f))
        keep &= rank < np.sort(rank[keep])[216]
    f, g, label = f[keep], g[keep], label[keep]
    atoms, gain = d["atoms"], d["gain"]
    size = np.array([db(abs(q)) + lev[int(a[4]), -1] for a, q in zip(atoms, gain)])
    hit = size > size.max() - 62
    atoms, gain = atoms[hit], gain[hit]
    use = sorted(set(label) | {int(a[4]) for a in atoms})
    new = {k: i for i, k in enumerate(use)}
    out = bytearray(struct.pack("<7B", lo, hi, key, len(use), len(f), len(atoms), code(d["start"] / 1e-5)))
    pitch = d["pitch"]
    for k in use:
        codes = [time_code(u) for u in at[k]]
        for i in range(1, len(codes)):
            codes[i] = max(codes[i], codes[i - 1] + 1)
        there = [time_of(c) for c in codes]                  # values where the coded times really are
        out += struct.pack("<4B", int((label == k).sum()), code(40 * np.log2(1 + max(d["on"][k], 0) / 0.002)), code(26.7 * np.log2(max(d["release"][k], 2) / 2)), len(codes) + (128 if k in loose else 0))
        out += bytes(255 if v < -100 else code((14 - v) / 0.45, 0, 254) for v in lev[k])
        out += bytes(codes)
        for j in range(len(SHAPE_AT)):
            out += bytes(code(-v / 0.45) for v in np.interp(there, at[k], z[k][j]))
        if k in loose:
            for j in range(len(SHAPE_AT), 2 * len(SHAPE_AT)):
                out += b"".join(struct.pack("<h", int(np.clip(round(v / 0.005), -32767, 32767))) for v in np.interp(there, at[k], z[k][j]))
        out += b"".join(struct.pack("<h", int(round(100 * float(np.clip(c, -14.9, 14.9))))) for c in pitch[:, k])
    for k in use:
        for i in np.where(label == k)[0]:
            out += int(round(f[i] / 20000 * 2 ** 24)).to_bytes(3, "little")
            out += struct.pack("<2B", code(-db(abs(g[i])) / 0.3), turn(g[i]))
    for a, q in zip(atoms, gain):
        out += struct.pack("<H6B", code(a[0] / 0.25, 0, 65535), code(a[1] / 0.00035), code(24 * np.log2(max(a[2], 1e-4) / 1e-4)), code(24 * np.log2(max(a[3], 1e-4) / 1e-4)), code((30 - db(abs(q))) / 0.4), turn(q * np.exp(2j * np.pi * a[0] * (code(a[1] / 0.00035) * 0.00035 - a[1]))), new[int(a[4])])
    return bytes(out), dict(lo=lo, hi=hi, partials=len(f), strands=len(use), grains=len(atoms), rate=int(d["rate"]))


def main(folder, target, partial):
    files = sorted(glob.glob(os.path.join(folder, "*.npz")))
    tones = {}
    for p in files:
        tones.setdefault(int(os.path.basename(p)[:2]), []).append(p)
    out = bytearray(b"LUXLAND1") + bytes([16, len(LEVEL_AT), *LEVEL_AT, len(SHAPE_AT), *SHAPE_AT])
    total = dict(partials=0, zones=0, strands=0, grains=0)
    for t in range(16):
        zones = [zone(p) for p in tones.get(t, [])]
        if partial and not zones:
            zones = [zone(p) for p in next(iter(tones.values()))]
        zones.sort(key=lambda z: z[1]["lo"])
        # The first zone reaches down to 21, the last up to 108, and no key falls between two.
        blobs = []
        for i, (b, info) in enumerate(zones):
            lo = 21 if i == 0 else zones[i - 1][1]["hi2"] + 1
            hi = zones[i + 1][1]["lo"] - 1 if i + 1 < len(zones) else 108
            info["hi2"] = hi
            if (lo, hi) != (info["lo"], info["hi"]):
                if not partial:
                    raise SystemExit(f"tone {t}: keys {info['lo']}-{info['hi']} should be {lo}-{hi}")
                b = stretch(b, lo, hi)
            blobs.append(b)
            for k in ("partials", "strands", "grains"):
                total[k] += info[k]
        total["zones"] += len(zones)
        out += bytes([zones[0][1]["rate"] // 1000, len(zones)]) + b"".join(blobs)
    os.makedirs(os.path.dirname(target) or ".", exist_ok=True)
    open(target, "wb").write(out)
    print(f"{target}: {len(out) / 1024:.0f} KB, {total}")


def stretch(b, lo, hi):
    """Only for trying out an unfinished atlas: one zone made to cover its missing neighbours."""
    b = bytearray(b)
    lo0, hi0, key, ns = b[:4]
    out, i = bytearray([lo, hi, min(max(key, lo), hi)]) + b[3:7], 7
    for _ in range(ns):
        m = b[i + 3] & 127
        n = 4 + 12 + m + 4 * m + (8 * m if b[i + 3] & 128 else 0)
        out += b[i:i + n]
        i += n
        c = struct.unpack(f"<{hi0 - lo0 + 1}h", b[i:i + 2 * (hi0 - lo0 + 1)])
        i += 2 * (hi0 - lo0 + 1)
        out += b"".join(struct.pack("<h", c[min(max(k, lo0), hi0) - lo0]) for k in range(lo, hi + 1))
    return bytes(out + b[i:])


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], "--partial" in sys.argv)
