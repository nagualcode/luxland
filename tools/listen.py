"""Listening: from a held note, recorded at several strengths, to the partials
that make it, how each one fades, and which of them fade together (strands).

Only the sound is used. A source is any function
    note(tone, key, velocity, hold_seconds, total_seconds) -> (samples in full-scale units, rate)
"""
import numpy as np
from scipy.linalg import solveh_banded, solve_triangular
from scipy.ndimage import median_filter
from scipy.optimize import nnls


TWIN = 0.9          # Hz: two strings closer than this are one line whose phase may wander


def db(a):
    return 20 * np.log10(np.abs(a) + 1e-12)


def spectrum(x, rate, t0, t1, pad=4):
    s = x[int(t0 * rate):int(t1 * rate)]
    n = len(s)
    w = np.blackman(n)
    m = int(2 ** np.ceil(np.log2(n * pad)))
    return np.fft.rfft(s * w, m) / (w.sum() / 2), rate / m


class Band:
    """Narrow views of a recording, moved to zero frequency."""

    def __init__(self, x, rate):
        self.rate = rate
        self.m = int(2 ** np.ceil(np.log2(len(x) * 1.02 + rate * 0.2)))
        self.spec = np.fft.fft(x, self.m)
        self.df = rate / self.m
        self.length = self.m / rate

    def view(self, centre, half, n):
        k0 = int(round(centre / self.df))
        kb = max(3, min(int(np.ceil(half / self.df)), n // 2 - 1))
        nu = np.arange(-kb, kb + 1)
        w = np.clip((1 - np.abs(nu) / kb) / 0.35, 0, 1)
        w = 0.5 - 0.5 * np.cos(np.pi * w)
        y = np.zeros(n, complex)
        idx = k0 + nu
        ok = (idx > 0) & (idx < self.m // 2)
        y[nu[ok] % n] = self.spec[idx[ok]] * w[ok]
        z = np.fft.ifft(y) * n * 2 / self.m
        t = np.arange(n) * self.length / n
        return t, z * np.exp(2j * np.pi * (k0 * self.df - centre) * t)


def split(z, t, offsets, slow):
    """z(t) = sum a_m(t) exp(j 2 pi d_m t) with every a_m slower than `slow` Hz."""
    n, m, dt = len(z), len(offsets), t[1] - t[0]
    if m == 1:
        return (z * np.exp(-2j * np.pi * offsets[0] * t))[None, :]
    e = np.exp(2j * np.pi * np.outer(t, offsets))
    lam = 1 / (2 * np.sin(np.pi * min(slow * dt, 0.45))) ** 4
    u = max(3 * m - 1, 2 * m)
    a = np.zeros((u + 1, n * m), complex)
    b = (np.conj(e) * z[:, None]).ravel()
    for i in range(m):
        for j in range(i, m):
            a[u - (j - i), np.arange(n) * m + j] += np.conj(e[:, i]) * e[:, j]
    d0, d1, d2 = np.zeros(n), np.zeros(n), np.zeros(n)
    d0[:-2] += 1
    d0[1:-1] += 4
    d0[2:] += 1
    d1[1:-1] += -2
    d1[2:] += -2
    d2[2:] += 1
    for i in range(m):
        a[u, np.arange(n) * m + i] += lam * d0 + 1e-6
        a[u - m, np.arange(1, n) * m + i] += lam * d1[1:]
        a[u - 2 * m, np.arange(2, n) * m + i] += lam * d2[2:]
    return solveh_banded(a, b, lower=False, check_finite=False).reshape(n, m).T


def lines(z, t, t0, t1, half, rel=-27, most=3):
    """The lines in a narrow band once its slow envelope is taken out."""
    dt = t[1] - t[0]
    m = (t >= t0) & (t < t1)
    a = np.abs(z)
    span = min(0.45, 0.35 * (t1 - t0))
    size = max(3, int(span / dt) | 1)
    w = np.hanning(size + 2)[1:-1]
    one = np.convolve(np.ones_like(a), w, "same")
    slow = np.convolve(a, w, "same") / np.maximum(one, 1e-9)
    u = (z / np.maximum(slow, 1e-12))[m]
    n = len(u)
    big = int(2 ** np.ceil(np.log2(n * 8)))
    s = np.abs(np.fft.fft(u * np.blackman(n), big)) / np.blackman(n).sum()
    f = np.fft.fftfreq(big, dt)
    o = np.argsort(f)
    s, f = s[o], f[o]
    k = np.where((s[1:-1] > s[:-2]) & (s[1:-1] >= s[2:]))[0] + 1
    k = k[np.abs(f[k]) < half * 0.9]
    if len(k) == 0:
        return []
    k = k[np.argsort(-s[k])]
    top, width, out = db(s[k[0]]), 1 / (n * dt), []
    for i in k:
        level = db(s[i]) - top
        if level < rel:
            break
        a_, b_, c_ = db(s[i - 1:i + 2])
        g = f[i] + 0.5 * (a_ - c_) / (a_ - 2 * b_ + c_) * (f[1] - f[0])
        if any(abs(g - q) < 2.2 * width for q, _ in out):
            continue
        # Equal shoulders on both sides of a stronger line are that line moving.
        if any(abs(db(np.interp(2 * q - g, f, s)) - db(s[i])) < 2 and l > level + 6 and abs(g - q) < 6 * width for q, l in out):
            continue
        out.append((g, level))
        if len(out) >= most:
            break
    return out


def partials(x, rate, f0, t0, length, rel, known=(), top=None, most=240, mask=44, twins=None):
    """Frequencies worth keeping, the strongest first. `known`: [(f, level)] already kept.
    A line that has another one within a beat a second is noted in `twins`."""
    s, df = spectrum(x, rate, t0, t0 + length)
    mag = db(s)
    f = np.arange(len(s)) * df
    band = Band(x, rate)
    k = np.where((mag[1:-1] > mag[:-2]) & (mag[1:-1] >= mag[2:]))[0] + 1
    top = mag[k].max() if top is None else top
    k = k[(mag[k] > top + rel) & (f[k] > 24) & (f[k] < rate * 0.497)]
    k = k[np.argsort(-mag[k])]
    b = max(48, int(0.5 * f0 / df))
    m = len(mag) // b
    floor = np.interp(np.arange(len(mag)), (np.arange(m) + 0.5) * b, [np.percentile(mag[i * b:(i + 1) * b], 25) for i in range(m)])
    half = min(max(14.0, 2.5 / length), 0.42 * f0)
    near = max(14.0, 6 / length)

    def hidden(fk, lv, there):
        """Far below a neighbour within about a critical band: nobody will hear it."""
        return any(l - lv > mask + 60 * abs(np.log2(fk / g)) and abs(np.log2(fk / g)) < 0.3 for g, l in there)

    n = int(2 ** np.ceil(np.log2(band.length * half * 4.4)))
    old = [(g, l) for g, l in known]
    new = []
    for i in k:
        fk, lv = f[i], mag[i]
        if lv < floor[i] + 11:
            continue
        if hidden(fk, lv, old + new):
            continue
        close = [(abs(g - fk), l) for g, l in old + new if abs(g - fk) < near]
        if any(d < max(0.8, 1.1 / length) or lv < l - 27 for d, l in close) or any(d < 3.0 and lv < l - 16 for d, l in close):
            continue
        t, z = band.view(fk, half, n)
        for d, l in lines(z, t, t0, t0 + length, half):
            g, lg = fk + d, lv + l
            beside = [q for q, e in old + new if abs(q - g) < TWIN and lg > e - 24]
            if beside and twins is not None and length > 2:
                twins.append(beside[0])
            if hidden(g, lg, old + new) or any(abs(q - g) < max(1.5 / length, TWIN) or (abs(q - g) < near and lg < e - 27) for q, e in old + new):
                continue
            new.append((g, lg))
        if len(old) + len(new) >= most:
            break
    return new


def tracks(x, rate, f0, f):
    """The slow complex amplitude of every partial."""
    band = Band(x, rate)
    k = len(f)
    gap = min(18.0, 0.55 * f0)
    groups = [[0]]
    for i in range(1, k):
        if f[i] - f[i - 1] < gap:
            groups[-1].append(i)
        else:
            groups.append([i])
    n = int(2 ** np.ceil(np.log2(band.length * 110)))
    t = np.arange(n) * band.length / n
    a = np.zeros((k, n), complex)
    for g in groups:
        below = f[g[0]] - f[g[0] - 1] if g[0] else 1e9
        above = f[g[-1] + 1] - f[g[-1]] if g[-1] + 1 < k else 1e9
        half = min(25.0, 0.48 * f0, 0.75 * min(below, above))
        if len(g) == 1:
            a[g[0]] = band.view(f[g[0]], half, n)[1]
            continue
        c = (f[g[0]] + f[g[-1]]) / 2
        z = band.view(c, min((f[g[-1]] - f[g[0]]) / 2 + half, 50.0), n)[1]
        d = np.array([f[i] - c for i in g])
        a[g] = split(z, t, d, np.clip(0.45 * np.min(np.diff(d)), 0.4, 12.0))
    return t, a


def group(d, w, level, tol=0.9, most=14):
    """Partials whose fading differs by less than `tol` dB at all strengths share a strand."""
    label = -np.ones(len(d), int)
    centre, weight, top = [], [], level.max()
    for i in np.argsort(-level):
        best = None
        for k, (c, v) in enumerate(zip(centre, weight)):
            ww = np.minimum(w[i], v)
            s = ww.sum()
            if s < 1.2:
                dist = 6.0
            else:
                e = d[i] - c
                dist = np.sqrt((ww * (e - (ww * e).sum() / s) ** 2).sum() / s)
            if best is None or dist < best[0]:
                best = (dist, k)
        room = tol * (1 + max(0, (top - level[i] - 12) / 14))
        if best is None or (best[0] > room and len(centre) < most and level[i] > top - 46):
            centre.append(d[i].copy())
            weight.append(w[i].copy())
            label[i] = len(centre) - 1
        else:
            label[i] = best[1]
    return label


def turns(f, t):
    """exp(2 pi i f t) for evenly spaced t, as a product: turns[p, a * n + b] = far[p, a] * near[p, b]."""
    n = max(1, int(np.sqrt(len(t))))
    step = t[1] - t[0] if len(t) > 1 else 0.0
    far = np.exp(2j * np.pi * np.outer(f, t[0] + step * n * np.arange(-(-len(t) // n))))
    near = np.exp(2j * np.pi * np.outer(f, step * np.arange(n)))
    return far, near


def waves(f, g, label, k, t):
    """Every strand with its envelope held at one: complex, the sound is the real part."""
    s = np.zeros((k, len(t)), complex)
    far, near = turns(f, t)
    far *= g[:, None]
    for q in range(k):
        i = np.where(label == q)[0]
        if len(i):
            s[q] = (far[i].T @ near[i]).ravel()[:len(t)]
    return s


def follow(t, frames, e):
    """An envelope between its windows."""
    return np.interp(t, frames, e.real) + 1j * np.interp(t, frames, e.imag)


def envelopes(xs, rate, f, g, label, k, frames, length, loose=(), ridge=0.03, small=1e-3, grow=True, steady=0.5):
    """How loud each strand is, window by window: the best fit to the waveform, never below zero.

    xs: recordings of the same key at several strengths. Returns [recording, strand, window], complex.
    The `loose` strands (two strings too close in pitch to be told apart) may also drift in phase;
    all others are real. Windows grow with time, and are read backwards: close strands are told apart
    by the long late windows, and the short early ones, which cannot, lean on what those said (`ridge`).
    Strands that shout to cancel each other are discouraged (`small`). With `steady`, all windows are
    then solved again together, and a strand may not flicker."""
    loose = np.array(sorted(loose), int)
    nl = len(loose)
    kk = k + nl                                             # strands, then the quarter-turned loose ones
    e = np.zeros((len(xs), kk, len(frames)))
    seen = np.zeros(len(xs), bool)
    ms, ys, there = np.zeros((len(frames), kk, kk)), np.zeros((len(xs), len(frames), kk)), np.zeros((len(xs), len(frames)), bool)
    free = np.concatenate([loose, k + np.arange(nl)])       # may be negative
    for j in range(len(frames) - 1, -1, -1):
        tc = frames[j]
        n = int((min(max(length, 0.35 * tc), max(length, 0.12)) if grow else length) * rate) | 1
        a = int(round(tc * rate)) - n // 2
        i0, i1 = max(0, a), a + n
        w = np.hanning(n + 2)[1:-1][i0 - a:]
        sw = waves(f, g, label, k, np.arange(i0, i1) / rate)
        sw = np.vstack([sw.real, -sw[loose].imag]) * w
        m = sw @ sw.T
        ms[j] = m
        d = np.diag(m).copy() + 1e-18
        m = m + np.diag((ridge + small) * d)
        q = 1 / np.sqrt(np.diag(m))
        c = np.linalg.cholesky(m * q[:, None] * q[None, :] + 1e-10 * np.eye(kk)).T
        both = np.hstack([c, -c[:, free]])
        for v, x in enumerate(xs):
            if i1 > len(x):
                continue
            y = sw @ (x[i0:i1] * w)
            ys[v, j], there[v, j] = y, True
            if seen[v]:
                y = y + ridge * d * e[v, :, j + 1]
            z = nnls(both, solve_triangular(c.T, y * q, lower=True), maxiter=400)[0]
            z[free] -= z[kk:]
            e[v, :, j] = z[:kk] * q
            seen[v] = True
    out = np.zeros((len(xs), k, len(frames)), complex)
    for v in range(len(xs)):
        got = np.where(there[v])[0]
        if len(got) == 0:
            continue
        if steady and len(got) > 5:
            e[v][:, got] = calm(ms[got], ys[v, got], e[v][:, got], np.asarray(frames)[got], steady, small, k, loose)
        e[v, :, got[-1] + 1:] = e[v, :, got[-1]:got[-1] + 1]          # past the end: as it was last heard
        out[v] = e[v, :k]
        out[v, loose] += 1j * e[v, k:]
    return out


def calm(ms, ys, e, t, steady, small, strands, loose):
    """All windows at once: the same fit, but each strand bends as little as it can.
    ms [window, k, k], ys [window, k], e [k, window] a first answer."""
    n, k = len(t), e.shape[0]
    size = np.abs(e[:strands]).copy()
    size[loose] = np.hypot(e[loose], e[strands:])
    # A smooth guess of each fading; what is asked for below is how far from it to be.
    guess = np.empty((strands, n))
    for q in range(strands):
        l = 20 * np.log10(size[q] + 1e-12)
        near = median_filter(l, size=9, mode="nearest")
        ok = l > np.maximum(near, l.max() - 90) - 12
        if ok.sum() < 3:
            guess[q] = max(size[q].max(), 1e-7)
            continue
        l = np.interp(np.arange(n), np.where(ok)[0], l[ok])
        l = median_filter(l, size=5, mode="nearest")
        l = np.convolve(np.pad(l, 1, mode="edge"), [0.25, 0.5, 0.25], "valid")
        guess[q] = 10 ** (l / 20)
    s = np.vstack([guess, guess[loose]]).T                  # window, k
    u = 2 * k
    band = np.zeros((u + 1, n * k))
    diag = np.einsum("jkk->jk", ms) * s * s + 1e-20
    for a in range(k):
        for b in range(a, k):
            band[u - (b - a), np.arange(n) * k + b] += ms[:, a, b] * s[:, a] * s[:, b]
    band[u] += (small * diag).ravel()
    p = (t[2:] - t[1:-1]) / (t[2:] - t[:-2])
    one = -np.ones(n - 2)
    w = steady * diag[1:-1]
    for (i, ci), (j, cj) in (((0, p), (0, p)), ((1, one), (1, one)), ((2, 1 - p), (2, 1 - p)), ((0, p), (1, one)), ((1, one), (2, 1 - p)), ((0, p), (2, 1 - p))):
        col = ((np.arange(n - 2) + j)[:, None] * k + np.arange(k)[None, :]).ravel()
        np.add.at(band[u - (j - i) * k], col, (w * (ci * cj)[:, None]).ravel())
    rhs = (ys * s).ravel()
    bound = np.ones(k, bool)
    bound[loose] = False
    bound[strands:] = False
    bound = np.tile(bound, n)
    hold = np.zeros(n * k, bool)
    for _ in range(6):
        m = band.copy()
        m[u, hold] += 1e6 * diag.ravel()[hold]
        x = solveh_banded(m, rhs, lower=False, check_finite=False)
        bad = (x < -1e-9) & bound & ~hold
        if not bad.any():
            break
        hold |= bad
    x = np.where(bound, np.maximum(x, 0), x)
    return (x.reshape(n, k) * s).T


def gains(x, rate, f, label, e, frames, t0, t1, ridge=3e-5):
    """The complex gain of each partial, given the envelope of its strand."""
    i = np.arange(int(t0 * rate), min(int(t1 * rate), len(x)))
    t = i / rate
    et = np.array([follow(t, frames, q) for q in e])
    far, near = turns(f, t)
    b = (far[:, :, None] * near[:, None, :]).reshape(len(f), -1)[:, :len(t)] * et[label]
    level = np.sqrt(np.convolve(x[i] ** 2, np.ones(401) / 401, "same")) + 3e-6
    m = np.vstack([b.real, -b.imag]) / level
    a = m @ m.T
    a += ridge * np.trace(a) / len(a) * np.eye(len(a))
    c = np.linalg.solve(a, m @ (x[i] / level))
    return c[:len(f)] + 1j * c[len(f):]


class Heard:
    """One key of one tone, understood. `long`: strengths, the hardest first."""

    def __init__(self, note, tone, key, long, seconds, most_partials=220, most_strands=14):
        self.f0 = f0 = 440 * 2 ** ((key - 69) / 12)
        self.key, self.long, self.seconds = key, long, seconds
        self.x = {}
        for v in long:
            long_enough = seconds if v >= 90 else min(seconds, 7.0)
            self.x[v], self.rate = note(tone, key, v, long_enough + 0.6, long_enough + 0.6)
        rate, x = self.rate, self.x[long[0]]
        look = min(5.0, seconds)
        self.window = max(0.012, 1.6 / f0)
        self.frames = np.unique(np.round(np.concatenate([
            np.arange(max(0.008, 0.55 * self.window), 0.2, self.window / 2),
            np.arange(0.2, 0.6, max(0.02, self.window / 2)),
            np.arange(0.6, min(2.4, seconds), 0.05),
            np.arange(2.4, seconds, 0.1)]), 5))
        self.loose, self.twins = set(), []
        self.reg = sorted(partials(x, rate, f0, 0.06, look, -66, most=most_partials, twins=self.twins))
        # What only lives for a moment does not show in a long look: look again, closer, at what is left.
        self._fit(most_strands, rounds=2, upto=min(1.2, look))
        for t0, length, rel in ((0.04, 0.7, -58), (0.025, 0.2, -46)):
            if length < 7 / f0:
                continue
            tt = np.arange(int((t0 + length + 0.3) * rate)) / rate
            left = x[:len(tt)] - self.model(tt, self.e)
            head = db(spectrum(x, rate, t0, t0 + length)[0]).max()
            a = np.array([np.abs(follow(t0 + length / 2, self.frames, self.e[l])) * abs(g) for l, g in zip(self.label, self.g)])
            more = partials(left, rate, f0, t0, length, rel, known=[(f, db(q)) for f, q in zip(self.f, a)], top=head, most=most_partials, mask=37)
            if more:
                self.reg = sorted(self.reg + more)
                self._fit(most_strands, rounds=2, upto=min(1.2, look))
        self._fit(most_strands, rounds=3, upto=min(2.0, look))
        for _ in range(7):
            if not self._neighbours():
                break
        for last in (False, False, False, False, True):
            self._settle(self.f, self.g, self.label, self.k, self.frames[self.frames <= min(2.3, look)], 2, min(2.0, look))
            e = envelopes([self.x[v] for v in long], rate, self.f, self.g, self.label, self.k, self.frames, self.window, self.loose)
            # Whatever changes here has to be fitted again.
            if last or not (self._prune(e) or self._late(e[0])):
                break
        self.env = {v: e[i] for i, v in enumerate(long)}

    def model(self, tt, e):
        s = waves(self.f, self.g, self.label, self.k, tt)
        return sum((follow(tt, self.frames, e[k]) * s[k]).real for k in range(self.k))

    def _fit(self, most, rounds, upto):
        rate, f0, x = self.rate, self.f0, self.x[self.long[0]]
        f = np.array([q[0] for q in self.reg])
        cut = int(min(self.seconds, 5.2) * rate)
        t, a = tracks(x[:cut], rate, f0, f)
        a2 = tracks(self.x[self.long[len(self.long) // 2]][:cut], rate, f0, f)[1]
        m = (t > 0.1) & (t < min(2.5, self.seconds))
        for i in range(len(f)):
            q = a[i][m]
            d = np.angle((q[1:] * np.conj(q[:-1])).sum()) / (2 * np.pi * (t[1] - t[0]))
            if abs(d) < 0.3:
                f[i] += d
                turn = np.exp(-2j * np.pi * d * t)
                a[i] *= turn
                a2[i] *= turn
        o = np.argsort(f)
        f, a, a2 = f[o], a[o], a2[o]
        ts = np.array([0.05, 0.07, 0.1, 0.15, 0.22, 0.3, 0.45, 0.7, 1, 1.5, 2.2, 3.2, 4.5])
        ts = ts[ts < self.seconds - 0.1]
        d = np.array([[db(np.interp(u, t, np.abs(q))) for u in ts] for q in a])
        d2 = np.array([[db(np.interp(u, t, np.abs(q))) for u in ts] for q in a2])
        w, w2 = (np.clip((q + 92) / 12, 0, 1) for q in (d, d2))
        label = group(np.hstack([d, d2]), np.hstack([w, w2]), d[:, 2], most=most)
        g = np.array([np.interp(0.1, t, q.real) + 1j * np.interp(0.1, t, q.imag) for q in a])
        frames = self.frames[self.frames <= max(upto + 0.3, min(1.5, self.seconds))]
        k = label.max() + 1
        self.loose = set()
        # Where two strings nearly agree, their line gets a strand of its own, and may drift.
        pairs = {int(np.argmin(np.abs(f - q))) for q in self.twins if np.abs(f - q).min() < TWIN}
        for i in sorted(pairs, key=lambda i: -d[i, 2]):
            if d[i, 2] < d[:, 2].max() - 40 or label[i] in self.loose:
                continue
            if (label == label[i]).sum() > 1:
                if k >= 17:
                    break
                label[i], k = k, k + 1
            self.loose.add(int(label[i]))
        self._settle(f, g, label, k, frames, rounds, upto)

    def _prune(self, e):
        """A strand that is there in one window and gone in the next is no strand."""
        gone = []
        for q in range(self.k):
            best = 0
            for a in db(e[:, q]):
                there = a > max(a.max() - 16, -84)
                run = 0
                for w in there:
                    run = run + 1 if w else 0
                    best = max(best, run)
            if best < 5:
                gone.append(q)
        if not gone or len(gone) == self.k:
            return False
        stay = ~np.isin(self.label, gone)
        new = np.cumsum(~np.isin(np.arange(self.k), gone)) - 1
        self.f, self.g, self.label = self.f[stay], self.g[stay], new[self.label[stay]]
        self.loose = {int(new[q]) for q in self.loose if q not in gone}
        self.k -= len(gone)
        return True

    def _late(self, e, most=18):
        """Two strings that beat slower than once in a few seconds look like one until it dies away and
        comes back. Where a line is badly missed late in the note, it becomes a loose strand."""
        rate, x = self.rate, self.x[self.long[0]]
        n = min(len(x), int((min(self.seconds, 6.0) + 0.05) * rate))
        tt = np.arange(n) / rate
        r = Band(x[:n] - self.model(tt, e), rate)
        o = Band(x[:n], rate)
        size = np.sqrt(np.convolve(x[:n] ** 2, np.ones(int(0.2 * rate)) / int(0.2 * rate), "same") * 2) + 1e-6
        found = []
        for q in range(self.k):
            if q in self.loose:
                continue
            i = np.where(self.label == q)[0]
            i = i[np.argsort(-np.abs(self.g[i]))][:4]
            for j in i:
                t, zr = r.view(self.f[j], 2.5, 256)
                zo = o.view(self.f[j], 2.5, 256)[1]
                w = (t > 0.5) & (t < tt[-1] - 0.3)
                loud = np.abs(zo) > np.interp(t, tt, size) * 10 ** (-32 / 20)
                bad = w & loud & (np.abs(zr) > 0.35 * np.abs(zo))
                if bad.sum() * (t[1] - t[0]) > 0.35:
                    found.append((float((np.abs(zr[bad]) / np.interp(t[bad], tt, size)).sum()), int(j)))
        found.sort(reverse=True)
        done = False
        for _, j in found:
            q = int(self.label[j])
            if q in self.loose:
                continue
            if (self.label == q).sum() > 1:
                if self.k >= most:
                    continue
                self.label[j] = q = self.k
                self.k += 1
            self.loose.add(q)
            done = True
        return done

    def _settle(self, f, g, label, k, frames, rounds, upto):
        """Envelopes and gains in turns, until they agree."""
        rate, x = self.rate, self.x[self.long[0]]
        for i in range(rounds):
            e = envelopes([x], rate, f, g, label, k, frames, self.window, self.loose, steady=0.5 if i or rounds == 1 else 0.0)[0]
            g = gains(x, rate, f, label, e, frames, 0.05, min(upto, self.seconds))
        # One way of sharing the level: the loudest partial of a strand has a gain of one.
        for q in range(k):
            m = label == q
            if not m.any():
                continue
            peak = np.abs(g[m]).max() + 1e-15
            g[m] /= peak
            e[q] *= peak
        self.reg = [(q, l) for q, l in zip(f, db(np.abs(g) * np.abs(e[label][:, min(3, e.shape[1] - 1)])))]
        self.f, self.g, self.label, self.k = f, g, label, k
        self.e = np.hstack([e, np.repeat(e[:, -1:], len(self.frames) - len(frames), 1)])

    def _neighbours(self, near=-21.0, most=18):
        """Two strings a fraction of a beat apart look like one line at first. Where a loud part of the
        note is still badly explained: if the trouble sits on a line already known, that line becomes a
        loose strand of its own; if it sits beside one, it gets a strand too."""
        rate, x = self.rate, self.x[self.long[0]]
        upto = min(1.6, self.seconds - 0.2)
        tt = np.arange(int((upto + 0.1) * rate)) / rate
        left = x[:len(tt)] - self.model(tt, self.e)
        found = []
        looks = ((0.03, max(0.33, 9 / self.f0)), (0.08, min(1.2, upto)))
        both = [(spectrum(left, rate, a, b, 8), spectrum(x, rate, a, b, 8)) for a, b in looks]
        for (r, df), (o, _) in both:
            r, o = db(r), db(o)
            i = np.where((r[1:-1] > r[:-2]) & (r[1:-1] >= r[2:]))[0] + 1
            i = i[np.argsort(-r[i])][:24]
            w = max(2, int(3.0 / df))
            for j in i:
                around = o[max(0, j - w):j + w + 1].max()
                if r[j] > around + near and r[j] > o.max() - 32:
                    a, b, c = r[j - 1:j + 2]
                    found.append((r[j], (j + 0.5 * (a - c) / (a - 2 * b + c)) * df))
        found.sort(reverse=True)
        kept = (self.f, self.g, self.label, self.k, self.e, self.reg, set(self.loose))
        before = np.linalg.norm(left[int(0.03 * rate):int(0.6 * rate)])
        frames = self.frames[self.frames <= max(upto + 0.3, min(1.5, self.seconds))]
        for _, fr in found[:6]:
            i = int(np.argmin(np.abs(self.f - fr)))
            gap = abs(self.f[i] - fr)
            f, g, label, k, e = self.f.copy(), self.g.copy(), self.label.copy(), self.k, self.e[:, :len(frames)].copy()
            if gap < 1.0:
                q = label[i]
                if q in self.loose:
                    continue
                if (label == q).sum() > 1:
                    if k >= most:
                        continue
                    e = np.vstack([e, e[q][None]])
                    label[i], q, k = k, k, k + 1
                self.loose.add(int(q))
            else:
                if k >= most:
                    continue
                f, g, label = np.append(f, fr), np.append(g, 0), np.append(label, k)
                e = np.vstack([e, np.abs(e).max(0)[None]])
                k += 1
                g = gains(x, rate, f, label, e, frames, 0.05, upto)
            self._settle(f, g, label, k, frames, 3, upto)
            now = np.linalg.norm((x[:len(tt)] - self.model(tt, self.e))[int(0.03 * rate):int(0.6 * rate)])
            if now < 0.93 * before:
                return True
            self.f, self.g, self.label, self.k, self.e, self.reg = kept[:6]
            self.loose = set(kept[6])
        return False

    def release(self, note, tone, strength=95, hold=0.6):
        """How fast each strand dies when the key comes up, dB per second."""
        x, rate = note(tone, self.key, strength, hold, hold + 1.3)
        w = max(0.010, 1.3 / self.f0)
        frames = np.arange(hold - 0.05, hold + 1.2, 0.006)
        e = db(envelopes([x], rate, self.f, self.g, self.label, self.k, frames, w, self.loose, grow=False, steady=0.0)[0])
        out, sure = np.zeros(self.k), np.zeros(self.k)
        for q in range(self.k):
            before = frames < hold - w / 2 - 0.004
            start = np.median(e[q][before]) if before.any() else e[q][0]
            deep = min(34.0, start + 84)
            if deep < 14:
                continue
            after = frames > hold
            a = np.where(after & (e[q] < start - 5))[0]
            b = np.where(after & (e[q] < start - deep))[0]
            if len(a) and len(b) and b[0] > a[0]:
                out[q] = (e[q][a[0]] - e[q][b[0]]) / (frames[b[0]] - frames[a[0]])
            elif len(b):
                out[q] = 1500.0
            else:
                out[q] = max(2.0, (start - e[q][-1]) / (frames[-1] - hold))
            sure[q] = 10 ** (start / 20)
        # A strand too quiet to be sure of does as the loud ones do.
        usual = np.exp((np.log(np.maximum(out, 2)) * sure).sum() / max(sure.sum(), 1e-12))
        return np.where(sure > sure.max() * 0.004, np.clip(out, 2, 1500), usual)

    def pitches(self, note, tone, key):
        """Where every strand sits, in cents, when the same recipe is played on another key."""
        x, rate = note(tone, key, self.long[0], 5.6, 5.6)
        look = 5.0
        near = partials(x, rate, 440 * 2 ** ((key - 69) / 12), 0.06, look, -60, mask=60)
        s, df = spectrum(self.x[self.long[0]], self.rate, 0.06, 0.06 + look)
        mag = db(s)
        level = np.array([mag[max(0, int((f - 0.5) / df)):int((f + 0.5) / df) + 2].max() for f in self.f])
        there = np.array(near)
        out, weight = np.zeros(self.k), np.zeros(self.k)
        for q in range(self.k):
            i = np.where(self.label == q)[0]
            i = i[np.argsort(-level[i])][:6]
            cand = []
            for p in i:
                aim = self.f[p] * 2 ** ((key - self.key) / 12)
                if aim > rate * 0.49:
                    continue
                c = 1200 * np.log2(there[:, 0] / aim)
                d = there[:, 1] - level[p]
                ok = (np.abs(c) < 14) & (np.abs(d) < 7)
                tol = 1200 * np.log2(1 + 0.3 / aim) + 0.05
                cand += [(cc, 10 ** (level[p] / 40) * np.exp(-(dd / 3.5) ** 2 - (cc / 9) ** 2), tol) for cc, dd in zip(c[ok], d[ok])]
            if not cand:
                continue
            c, w, tol = map(np.array, zip(*cand))
            score = [(w * np.exp(-((c - u) / tol) ** 2)).sum() for u in c]
            best = c[int(np.argmax(score))]
            m = np.abs(c - best) < 2 * tol
            out[q] = (c[m] * w[m] / tol[m]).sum() / (w[m] / tol[m]).sum()
            weight[q] = max(score)
        # A strand that was not found moves with its neighbour in pitch.
        if (weight > 0).any():
            low = np.array([self.f[self.label == q].min() for q in range(self.k)])
            for q in np.where(weight == 0)[0]:
                j = np.where(weight > 0)[0]
                out[q] = out[j[np.argmin(np.abs(np.log(low[j] / low[q])))]]
        return out

    def start(self, note, tone, keys, cents, usual):
        """When the recipe begins. On another key every partial has moved by as many turns as its new
        pitch makes before that moment, so the phases on the other keys tell."""
        e, best = self.env[self.long[0]], []
        level = np.abs(self.g) * np.abs(e[self.label, min(6, e.shape[1] - 1)])
        for key, c in zip(keys, cents):
            if key == self.key:
                continue
            x, rate = note(tone, key, self.long[0], 1.2, 1.2)
            f = self.f * 2 ** ((key - self.key) / 12 + c[self.label] / 1200)
            ok = np.where(f < rate * 0.49)[0]
            g = gains(x, rate, f[ok], self.label[ok], e, self.frames, 0.05, 0.8)
            near = (np.abs(db(np.abs(g) / np.abs(self.g[ok]))) < 1.0) & (level[ok] > level.max() * 2e-3) & (f[ok] > 4 * self.f0)
            if near.sum() < 4:
                continue
            i = ok[near]
            best.append((np.angle(g[near] / self.g[i]), f[i] - self.f[i], np.sqrt(level[i])))
        if not best:
            return usual, 0.0
        turn, moved, w = (np.concatenate(q) for q in zip(*best))
        at = np.arange(-0.0002, 0.0024, 0.000005)
        fit = np.array([(w * np.cos(turn + 2 * np.pi * moved * u)).sum() for u in at]) / w.sum()
        j = int(np.argmax(fit))
        return (float(max(at[j], 0)), float(fit[j])) if fit[j] > 0.8 else (usual, float(fit[j]))

    def left(self, v):
        x = self.x[v][:int((self.frames[-1] + 0.05) * self.rate)]
        return x - self.model(np.arange(len(x)) / self.rate, self.env[v])


if __name__ == "__main__":
    import sys, time
    sys.path.insert(0, sys.argv[1])
    from source import note, NAMES
    for a in sys.argv[2:]:
        p, n = map(int, a.split(":"))
        t = time.time()
        h = Heard(note, p, n, (127, 100, 72, 44, 20), 5.0)
        print(NAMES[p], n, "partials", len(h.f), "strands", h.k, f"{time.time() - t:.1f} s")
        for v in h.long:
            r, x, R = h.left(v), h.x[v], h.rate
            print(f"  v{v:3d} left over (dB):", " ".join(f"{a_ * 1000:.0f}-{b_ * 1000:.0f}:{db(np.linalg.norm(r[int(a_ * R):int(b_ * R)]) / np.linalg.norm(x[int(a_ * R):int(b_ * R)])):.0f}" for a_, b_ in ((0, .01), (.01, .02), (.02, .03), (.03, .05), (.05, .1), (.1, .3), (.3, 1), (1, 3))))
