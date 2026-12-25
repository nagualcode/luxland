"""The first moments of a note: what the strands do not explain.

It is written down as short grains (a sine that rises quickly and dies), each
one tied to the strand whose answer to the velocity it shares, so the hammer
gets brighter with the hand the way the rest of the note does."""
import numpy as np
from scipy.fft import rfft

# rise and fall of a grain, seconds
SHAPES = [(a, d) for d in (0.0012, 0.0025, 0.005, 0.010, 0.020, 0.042) for a in (0.00015, d * 0.6)]


def shape(t, rise, fall):
    """Normalised to a peak of one."""
    u = np.maximum(t, 0)
    a = 1 / fall
    b = 1 / fall + 1 / rise
    tp = np.log(b / a) / (b - a)
    top = np.exp(-a * tp) - np.exp(-b * tp)
    return np.where(t >= 0, (np.exp(-a * u) - np.exp(-b * u)) / top, 0)


def knock(left, t, rate, loud, last, most):
    """left: [strength, time], what is to be explained; loud: [strength, strand], in the same units.
    Returns grains [f, at, rise, fall, strand], their complex gains, and what is still left."""
    k = Grains(left, t, rate, loud, last, most)
    return np.array(k.atoms), k.gain, k.after


class Grains:
    def __init__(self, left, t, rate, lw, last, most):
        self.t = t
        n = len(t)
        u, s, vt = np.linalg.svd(left, full_matrices=False)
        r = max(2, min(6, int((s > s[0] * 0.015).sum())))
        y = s[:r, None] * vt[:r]
        dirs = u[:, :r].T @ lw                      # r, k
        size = np.linalg.norm(dirs, axis=0)
        ok = np.linalg.norm(lw, axis=0) > np.linalg.norm(lw, axis=0).max() * 2e-3
        unit = dirs / np.maximum(size, 1e-12)
        fit = size / np.maximum(np.linalg.norm(lw, axis=0), 1e-12)   # share of the strand's profile inside the kept directions
        big = int(2 ** np.ceil(np.log2(n)))
        f = np.fft.rfftfreq(big, 1 / rate)
        # High sounds are heard better than their energy says.
        care32 = np.sqrt((1 + (f / 900) ** 2) / (1 + (f / 5000) ** 2)).astype(np.float32)
        self.atoms, rest, bank = [], y.copy(), []
        for rise, fall in SHAPES:
            for t0 in np.arange(0, last, max(0.0009, fall / 4)):
                w = shape(t - t0, rise, fall)
                w[w < 1e-4] = 0
                bank.append((t0, rise, fall, w, np.sqrt((w ** 2).sum() / 2)))
        ws = np.array([b[3] / b[4] for b in bank], np.float32)
        mix = (unit * fit * ok).astype(np.float32)
        while len(self.atoms) < most:
            top = []
            rr = rest.astype(np.float32)
            for i in range(0, len(bank), 24):
                z = rfft(rr[None, :, :] * ws[i:i + 24, None, :], big, axis=2)    # b, r, f
                c = np.abs(np.einsum("brf,rk->bkf", z, mix, optimize=True)) * care32
                c[:, :, :2] = 0
                m = c.reshape(len(c), -1)
                j = m.argmax(1)
                top += [(m[a, q], i + a, q // len(f), q % len(f)) for a, q in enumerate(j)]
            top.sort(reverse=True)
            chosen = []
            for e, b, q, j in top:
                if e < top[0][0] * 0.55 or len(chosen) >= 5:
                    break
                t0, rise, fall = bank[b][:3]
                if any(abs(f[j] - f[j2]) < 0.6 / min(fall, bank[b2][2]) and abs(t0 - bank[b2][0]) < max(fall, bank[b2][2]) * 1.5 for _, b2, _, j2 in chosen):
                    continue
                chosen.append((e, b, q, j))
            for e, b, q, j in chosen[:most - len(self.atoms)]:
                t0, rise, fall = bank[b][:3]
                self.atoms.append([f[j], t0, rise, fall, q])
            self._solve(y, dirs)
            rest = y - self._draw(dirs)
        # A last look: every grain nudged to where it does best.
        for _ in range(2):
            for i in range(len(self.atoms)):
                self._nudge(i, y, dirs)
            self._solve(y, dirs)
        self.after = left - (lw[:, [a[4] for a in self.atoms]] @ (self.gain[:, None] * self._waves()).real)

    def _wave(self, a):
        f, t0, rise, fall, q = a
        return shape(self.t - t0, rise, fall) * np.exp(2j * np.pi * f * (self.t - t0))

    def _waves(self):
        return np.array([self._wave(a) for a in self.atoms])

    def _solve(self, y, dirs):
        w = self._waves()
        d = dirs[:, [a[4] for a in self.atoms]]                 # r, a
        c = np.vstack([w.real, -w.imag])
        dd = np.tile(d.T @ d, (2, 2))
        g = (c @ c.T) * dd
        b = np.einsum("at,rt,ra->a", c, y, np.tile(d, (1, 2)), optimize=True)
        g += np.eye(len(g)) * (np.diag(g).mean() * 1e-4)
        z = np.linalg.solve(g, b)
        self.gain = z[:len(w)] + 1j * z[len(w):]

    def _draw(self, dirs):
        d = dirs[:, [a[4] for a in self.atoms]]
        return d @ (self.gain[:, None] * self._waves()).real

    def _nudge(self, i, y, dirs):
        a = self.atoms[i]
        d = dirs[:, a[4]]
        if not hasattr(self, "_all") or i == 0:
            self._all = self._draw(dirs)
        mine = np.outer(d, (self.gain[i] * self._wave(a)).real)
        p = d @ (y - self._all + mine) / (d @ d)

        def worth(b):
            w = self._wave(b)
            m = np.array([w.real, -w.imag])
            v = m @ p
            c = np.linalg.solve(m @ m.T + np.eye(2) * 1e-9, v)
            return c @ v, c

        best, c = worth(a)
        step = 0.25 / a[3] / 6.28
        for key, moves in ((0, (step, -step, step / 3, -step / 3)), (1, (0.0003, -0.0003, 0.0001, -0.0001)), (3, None), (2, None)):
            for mv in (moves or (1.18, 0.85, 1.06, 0.945)):
                b = list(a)
                b[key] = b[key] * mv if moves is None else max(0.0 if key == 1 else 20.0, b[key] + mv)
                if b[3] > 0.06 or b[2] < 0.0001:
                    continue
                e, c2 = worth(b)
                if e > best * 1.0005:
                    best, a, c = e, b, c2
        self.atoms[i] = a
        self.gain[i] = c[0] + 1j * c[1]
        self._all = self._all - mine + np.outer(d, (self.gain[i] * self._wave(a)).real)
