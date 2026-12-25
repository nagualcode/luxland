"""Makes everybody equally loud: K-weighted loudness of one phrase, as ITU-R BS.1770 has it.

    python3 level.py <luxland-render> tones     what TRIM in src/dsp/engine.rs should become
    python3 level.py <luxland-render> presets   writes the volume into every file in factory/
                                                (then build again: the files are built in)
"""
import glob
import os
import re
import subprocess
import sys
import tempfile
import numpy as np
from scipy.signal import lfilter

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
FS = 48000
AIM = -20.0         # LUFS, for the phrase the plug-in is judged by


def wav(path):
    """32-bit float, two channels, as luxland-render writes it."""
    b = open(path, "rb").read()
    i = b.index(b"data")
    return np.frombuffer(b[i + 8:], "<f4").reshape(-1, 2).astype(float)


def loudness(x):
    # The two filters of BS.1770 at 48 kHz.
    y = lfilter([1.53512485958697, -2.69169618940638, 1.19839281085285], [1, -1.69065929318241, 0.73248077421585], x, axis=0)
    y = lfilter([1, -2, 1], [1, -1.99004745483398, 0.99007225036621], y, axis=0)
    n, h = int(0.4 * FS), int(0.1 * FS)
    p = np.array([(y[i:i + n] ** 2).mean(0).sum() for i in range(0, len(y) - n, h)]) + 1e-20
    l = -0.691 + 10 * np.log10(p)
    keep = l > -70
    keep &= l > -0.691 + 10 * np.log10(p[keep].mean()) - 10
    return -0.691 + 10 * np.log10(p[keep].mean())


def measure(render, preset, phrase="chords"):
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([render, "play", d + "/x.wav", preset, phrase, str(FS)], check=True)
        x = wav(d + "/x.wav")
    return loudness(x), np.abs(x).max()


if __name__ == "__main__":
    render, what = sys.argv[1], sys.argv[2]
    engine = open(os.path.join(ROOT, "src/dsp/engine.rs")).read()
    trim = [float(v) for v in re.search(r"const TRIM: \[f32; TONES\] = \[(.*?)\];", engine, re.S).group(1).split(",") if v.strip()]
    params = open(os.path.join(ROOT, "src/params.rs")).read()
    names = re.findall(r'"([^"]+)"', re.search(r"NAMES: \[&str; TONES\] = \[(.*?)\];", params, re.S).group(1))
    opens, _ = measure(render, "default")
    print(f"as it opens: {opens:.2f} LUFS")
    if what == "tones":
        off = []
        for n in names:
            vol = 0.0
            f = glob.glob(os.path.join(glob.escape(ROOT), "factory", "Residents", glob.escape(n) + ".preset"))[0]
            m = re.search(r"^volume = (\S+)$", open(f).read(), re.M)
            vol = float(m.group(1)) if m else 0.0
            l, peak = measure(render, n)
            off.append(l - vol - AIM)
            print(f"{n:16s} {l - vol:7.2f} LUFS  peak {peak:.2f}")
        print("TRIM:", ", ".join(f"{t - o:.1f}" for t, o in zip(trim, off)))
        print("off by at most", f"{max(abs(o) for o in off):.2f} dB")
    else:
        for f in sorted(glob.glob(os.path.join(glob.escape(ROOT), "factory", "*", "*.preset"))):
            text = open(f).read()
            name = re.search(r'^name = "(.*)"$', text, re.M).group(1)
            m = re.search(r"^volume = (\S+)\n", text, re.M)
            now = float(m.group(1)) if m else 0.0
            l, peak = measure(render, name)
            new = round(float(np.clip(now + AIM - l, -18, 12)), 1)
            text = re.sub(r"^volume = .*\n", "", text, flags=re.M)
            if abs(new) > 0.25:
                # Before `stretch`, the only key that comes after it.
                text = text.replace("stretch = ", f"volume = {new}\nstretch = ") if "\nstretch = " in text else text.rstrip("\n") + f"\nvolume = {new}\n"
                if text.count("[params]\n\n"):
                    text = text.replace("[params]\n\n", "[params]\n")
            open(f, "w").write(text)
            print(f"{name:24s} {l:7.2f} LUFS, peak {peak:.2f}: volume {now:+.1f} -> {new:+.1f}")
