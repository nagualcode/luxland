"""From what was heard to what is written down.

A strand gets a few straight lines in decibels (its fading, at four strengths of the hand, all
bending at the same moments), a level for twelve strengths, and the moment it comes in. All of it is
fitted the way the instrument will play it, so that what is left over at the start, which goes to
the knock, is what the instrument would really miss."""
import numpy as np
from scipy.optimize import nnls
from listen import waves, follow, db
from knock import knock

SOFT_TO_HARD = np.array([8, 16, 24, 32, 40, 48, 56, 62, 68, 74, 80, 85, 90, 94, 98, 102, 106, 110, 113, 116, 119, 122, 125, 127])
LEVEL_AT = np.array([6, 18, 30, 42, 54, 66, 78, 88, 98, 108, 118, 127])
SHAPE_AT = np.array([32, 64, 96, 127])
NODES = 12
SILENT = -140.0
FADE_IN = 0.0015
SPAN = 0.17         # how far the knock may reach
RAD = 6.0           # a radian of drift weighs as much as this many dB


def fade(t, y, drift=None, tol=0.5):
    """The bends of one strand, the same at all strengths, and the values there.
    y: [strength, time] dB. With `drift` ([strength, time], radians) the bends follow that too, and
    its rows come after those of the fading."""
    w = np.clip((y + 92) / 26, 0, 1) ** 1.5
    # What is under the noise says nothing; what comes back out of it neither.
    for j in range(len(y)):
        low = np.where(y[j] < -92)[0]
        # One window without it is an accident; three are the end.
        gone = [i for i in low if (y[j, i:i + 3] < -92).all()]
        w[j, low] = 0
        if gone:
            w[j, gone[0]:] = 0
    # A strength at which the strand is hardly there borrows from the next one up.
    trust = w.sum(1)
    src = list(range(len(y)))
    for j in range(len(y) - 2, -1, -1):
        if trust[j] < 0.35 * trust[j + 1] or y[j].max() < -72:
            src[j] = src[j + 1]
    y, w = y[src], w[src]
    top = y.max(1, keepdims=True)
    rel, ww = np.maximum(y - top, -110), w.copy()
    rows = len(y) * (1 if drift is None else 2)
    if ww.max() <= 0:
        return np.array([0.0]), np.zeros((rows, 1))
    end = int(np.where(ww.max(0) > 0)[0][-1])
    if end < 2:
        return np.array([0.0]), np.zeros((rows, 1))
    t, rel, ww = t[:end + 1], rel[:, :end + 1], ww[:, :end + 1]
    if drift is not None:
        # A phase matters as much as the strand is loud just then.
        loud = 10 ** (np.maximum(rel, -40) / 40)
        rel = np.vstack([rel, RAD * drift[src][:, :end + 1]])
        ww = np.vstack([ww, ww * loud])
    dt = np.gradient(t) ** 0.35                              # late, sparse windows count for more than their number
    care = 1 + 0.6 * (t < 0.5)
    nodes = [0, end]

    def solve(nodes):
        b = np.array([np.interp(t, t[nodes], q) for q in np.eye(len(nodes))])
        out, err = [], []
        for r, q in zip(rel, ww):
            m = b * np.sqrt(q * dt)
            a = m @ m.T
            pull = 1e-4 * np.trace(a) / len(a) + 1e-12       # where nothing was heard, stay near the data
            z = np.linalg.solve(a + pull * np.eye(len(a)), m @ (r * np.sqrt(q * dt)) + pull * r[nodes])
            out.append(z)
            err.append(np.abs(b.T @ z - r) * q * care)
        return np.array(out), np.array(err).max(0)

    def bad(e):
        return (e ** 2 * dt).sum() + 10 * e.max() ** 2

    codes = 21 * np.log2((t + 0.004) / 0.004)
    # Where the bends are: straight lines through the data itself, split where they miss most.
    while len(nodes) < NODES:
        free = np.array([min(abs(codes[i] - codes[n]) for n in nodes) >= 1.2 for i in range(len(t))])
        miss = np.array([np.abs(np.interp(t, t[nodes], r[nodes]) - r) * q for r, q in zip(rel, ww)])
        worst = np.where(free, (miss * care).max(0), 0)
        i = int(np.argmax(worst))
        if worst[i] < tol:
            break
        nodes = sorted(nodes + [i])
    # Then the best values for those bends, and each may move a little.
    z, e = solve(nodes)
    for _ in range(4):
        moved = False
        for j in range(1, len(nodes) - 1):
            for step in (-2, -1, 1, 2):
                c = nodes[j] + step
                if c <= nodes[j - 1] or c >= nodes[j + 1] or min(codes[c] - codes[nodes[j - 1]], codes[nodes[j + 1]] - codes[c]) < 1.2:
                    continue
                trial = nodes[:j] + [c] + nodes[j + 1:]
                z2, e2 = solve(trial)
                if bad(e2) < bad(e) - 1e-9:
                    nodes, z, e, moved = trial, z2, e2, True
        if not moved:
            break
    n = len(y)
    z[n:] /= RAD
    z[:n] -= z[:n].max(1, keepdims=True)
    return t[nodes], z


def unwound(e):
    """Phase of one strand at every strength: [strength, time], no jumps in time, and from one strength
    to the next no further apart than it has to be. e: complex, softest first."""
    a = np.unwrap(np.angle(e), axis=1)
    size = np.abs(e)
    for j in range(len(e) - 2, -1, -1):
        w = np.minimum(size[j] / (size[j].max() + 1e-30), size[j + 1] / (size[j + 1].max() + 1e-30))
        turns = ((a[j + 1] - a[j]) * w).sum() / (w.sum() + 1e-30) / (2 * np.pi)
        a[j] += 2 * np.pi * np.round(turns)
    return a


def rising(xs, ys, at, strands_floor=-88):
    """dB at the strengths `at`: never quieter for a harder hand, carried below the noise by its own slope."""
    good = ys > strands_floor
    if good.sum() < 3:
        good = ys > ys.max() - 12
    good[:np.where(good)[0][0]] = False
    idx = np.where(good)[0]
    merged = []
    for i in idx:
        merged.append([ys[i], 1.0, [i]])
        while len(merged) > 1 and merged[-2][0] > merged[-1][0]:
            q, p = merged.pop(), merged.pop()
            merged.append([(p[0] * p[1] + q[0] * q[1]) / (p[1] + q[1]), p[1] + q[1], p[2] + q[2]])
    z = np.zeros(len(xs))
    for v, _, where in merged:
        z[where] = v
    x, y = xs[idx], z[idx]
    slope = float(np.clip(np.polyfit(x[:5], y[:5], 1)[0], 0.12, 1.4)) if len(x) >= 4 else 0.5
    return np.array([y[0] - slope * (x[0] - v) if v < x[0] else np.interp(v, x, y) for v in at])


class Recipe:
    def __init__(self, heard, note, tone, grains=56):
        h = self.h = heard
        rate, k = h.rate, h.k
        self.long = max(0.6, 0.2 + 2 * h.window)
        x = np.array([note(tone, h.key, int(v), 1.2, self.long)[0] for v in SOFT_TO_HARD])
        self.x, n = x, x.shape[1]
        self.t = np.arange(n) / rate
        self.full = waves(h.f, h.g, h.label, k, self.t)
        self.norm = 1 / np.maximum(np.sqrt((x[:, :int(SPAN * rate)] ** 2).mean(1)), 1e-5)
        self._when()
        self._fades()
        self._levels()
        self._entrances()
        m = int(SPAN * rate)
        left = (x[:, :m] - self.play()[:, :m]) * self.norm[:, None]
        self.before = left
        self.atoms, self.gain, self.after = knock(left, self.t[:m], rate, self.amp * self.norm[:, None], self.settled + 0.012, grains)

    def _when(self):
        """The first window after which little is left that the strands do not explain."""
        h, rate = self.h, self.h.rate
        w = max(int(0.006 * rate), int(0.7 / h.f0 * rate))
        c = np.ones(w) / w
        share = np.zeros(len(h.frames))
        for v in h.long[:3]:
            m = min(len(h.x[v]), int(0.5 * rate))
            x = h.x[v][:m]
            r = x - h.model(np.arange(m) / rate, h.env[v])
            r, s = np.convolve(r ** 2, c, "same"), np.convolve(x ** 2, c, "same")
            share += np.interp(h.frames, np.arange(m) / rate, r / (s + 1e-3 * s.max())) / 3
        early = h.frames < max(0.085, 1.3 * h.window)
        floor = max(0.03, 2.5 * np.median(share[(h.frames > 0.08) & (h.frames < 0.2)]))
        bad = np.where((share > floor) & early)[0]
        self.start = min(bad[-1] + 1, np.where(early)[0][-1]) if len(bad) else 0
        self.settled = float(h.frames[self.start])

    def _fades(self):
        h, j = self.h, self.start
        t = np.concatenate([[0.0], h.frames[j:]])
        self.nodes = []
        for q in range(h.k):
            e = np.array([h.env[v][q, j:] for v in h.long[::-1]])
            e = np.hstack([e[:, :1], e])
            if q in h.loose:                                 # the phase it settles at belongs to its partials
                turn = np.exp(1j * np.angle(e[-1, 0]))
                e /= turn
                h.g[h.label == q] *= turn
                self.full[q] *= turn
                for v in h.env.values():
                    v[q] /= turn
            self.nodes.append(fade(t, db(e), unwound(e) if q in h.loose else None))

    def envelope(self, q, v, t=None):
        """What the instrument will make of it, without the level: complex."""
        t = self.t if t is None else t
        at, z = self.nodes[q]
        v = float(np.clip(v, SHAPE_AT[0], SHAPE_AT[-1]))
        s = int(np.clip(np.searchsorted(SHAPE_AT, v, "right"), 1, len(SHAPE_AT) - 1))
        u = (v - SHAPE_AT[s - 1]) / (SHAPE_AT[s] - SHAPE_AT[s - 1])
        line = z[s - 1] * (1 - u) + z[s] * u
        y = np.interp(t, at, line)
        if len(at) > 1:                                      # past the last bend it goes on as it went
            y = np.where(t > at[-1], line[-1] + min((line[-1] - line[-2]) / (at[-1] - at[-2]), -0.5) * (t - at[-1]), y)
        a = 10 ** (y / 20)
        n = len(SHAPE_AT)
        return a * np.exp(1j * np.interp(t, at, z[n + s - 1] * (1 - u) + z[n + s] * u)) if q in self.h.loose else a.astype(complex)

    def _levels(self):
        """One number per strand and strength, from half a second of sound."""
        h, rate, k = self.h, self.h.rate, self.h.k
        a = int(self.settled * rate)
        raw = np.zeros((len(SOFT_TO_HARD), k))
        last = np.zeros(k)
        for i in range(len(SOFT_TO_HARD) - 1, -1, -1):
            v = SOFT_TO_HARD[i]
            m = np.array([(self.envelope(q, v) * self.full[q]).real[a:] for q in range(k)])
            y = self.x[i, a:]
            g = m @ m.T
            d = np.diag(g) + 1e-18
            r = 0.0 if i == len(SOFT_TO_HARD) - 1 else 0.004
            prior = last * (np.linalg.norm(y) / (np.linalg.norm(last @ m) + 1e-12) if r else 0)
            g = g + np.diag((r + 1e-5) * d)
            c = np.linalg.cholesky(g + 1e-10 * np.trace(g) / k * np.eye(k))
            raw[i] = last = nnls(c.T, np.linalg.solve(c, m @ y + r * d * prior))[0]
        self.raw = db(raw)
        self.level = np.array([rising(SOFT_TO_HARD.astype(float), self.raw[:, q], LEVEL_AT) for q in range(k)])
        self.amp = 10 ** (np.array([np.interp(SOFT_TO_HARD, LEVEL_AT, l) for l in self.level]).T / 20)      # v, k

    def _parts(self, i, n=None):
        """Every strand at one strength, before its entrance."""
        t = self.t[:n]
        return np.array([self.amp[i, q] * (self.envelope(q, SOFT_TO_HARD[i], t) * self.full[q, :n]).real for q in range(self.h.k)])

    def _gate(self, on, t):
        u = np.clip((t - on) / FADE_IN + (1 if on <= 0 else 0), 0, 1)
        return u * u * (3 - 2 * u)

    def _entrances(self):
        """Each strand comes in where that leaves least to explain."""
        h, rate, k = self.h, self.h.rate, self.h.k
        end = int(0.09 * rate)
        t = self.t[:end]
        part = np.array([self._parts(i, end) * self.norm[i] for i in range(len(SOFT_TO_HARD))])       # v, k, t
        target = self.x[:, :end] * self.norm[:, None]
        times = np.arange(0, self.settled + 0.002, 0.0005)
        gates = np.array([self._gate(u, t) for u in times])
        self.on = np.zeros(k)
        now = part.copy()
        for _ in range(3):
            for q in np.argsort(-np.abs(part).max((0, 2))):
                rest = target - now.sum(1) + now[:, q]
                # |rest - p g|^2 for every gate g at once
                cost = (part[:, q] ** 2).sum(0) @ (gates ** 2).T - 2 * (rest * part[:, q]).sum(0) @ gates.T
                j = int(np.argmin(cost))
                self.on[q] = times[j]
                now[:, q] = part[:, q] * gates[j]

    def play(self):
        """All strengths, strands only, as the instrument will."""
        g = np.array([self._gate(o, self.t) for o in self.on])
        return np.array([(self._parts(i) * g).sum(0) for i in range(len(SOFT_TO_HARD))])


if __name__ == "__main__":
    import sys, time
    from listen import Heard
    sys.path.insert(0, sys.argv[1])
    from source import note, NAMES
    for a in sys.argv[2:]:
        p, n = map(int, a.split(":")[:2])
        t = time.time()
        h = Heard(note, p, n, (127, 96, 64, 32), 6.0)
        t1 = time.time()
        r = Recipe(h, note, p)
        R = h.rate
        print(NAMES[p], n, f"strands {h.k}, settled at {r.settled * 1000:.1f} ms, in at", " ".join(f"{o * 1000:.1f}" for o in r.on), f"bends {' '.join(str(len(q[0])) for q in r.nodes)}, {t1 - t:.1f} + {time.time() - t1:.1f} s", flush=True)
        for lab, z in (("strands only", r.before), ("with grains ", r.after)):
            for v in (4, 14, 23):
                x = r.x[v] * r.norm[v]
                print(f"   {lab} v{SOFT_TO_HARD[v]:3d}:", " ".join(f"{a_:.0f}-{b_:.0f}:{db(np.linalg.norm(z[v, int(a_ * R / 1000):int(b_ * R / 1000)]) / np.linalg.norm(x[int(a_ * R / 1000):int(b_ * R / 1000)])):.0f}" for a_, b_ in ((0, 5), (5, 10), (10, 20), (20, 40), (40, 80), (80, 160))))
