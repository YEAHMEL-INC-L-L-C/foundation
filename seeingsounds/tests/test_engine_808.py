"""Key and tempo on synthetic 808-heavy grooves.

The tracks are generated here (no recordings): a distorted, gliding 808 on the
chord roots, loud 16th hats, a noise snare and quiet chords with a full
harmonic series. Before the long-window key analysis, the 808's overtones and
the hats pulled every one of these toward B major, and tempos could only land
on 1200/k BPM.
"""
import numpy as np
import pytest

import math_engine as me


def _hz(m):
    return 440.0 * 2 ** ((m - 69) / 12.0)


def groove(tonic, mode, bpm, style="trap", bars=8, sr=44100, seed=3):
    rng = np.random.default_rng(seed)
    prog = [[0, 3, 7], [5, 8, 0], [8, 0, 3], [7, 11, 2]] if mode == "minor" else [[0, 4, 7], [5, 9, 0], [7, 11, 2], [0, 4, 7]]
    beat = 60.0 / bpm
    bar = 4 * beat
    n = int(bar * bars * sr) + sr
    out = np.zeros(n)

    def add(t0, x):
        i = int(t0 * sr)
        j = min(n, i + len(x))
        out[i:j] += x[: j - i]

    hits = {"trap": (0, 1.5, 2.5), "boombap": (0, 1.75, 2.5)}[style]
    drive = {"trap": 2.0, "boombap": 1.0}[style]
    swing = 0.18 if style == "boombap" else 0.0
    steps = 8 if style == "boombap" else 16
    for b in range(bars):
        chord = prog[b % len(prog)]
        t = b * bar
        root = 24 + (tonic + chord[0]) % 12  # C1..B1
        for off in hits:
            L = int(beat * 1.6 * sr)
            lt = np.arange(L) / sr
            f = _hz(root) * (1 + 0.5 * np.exp(-lt * 40))  # pitch drop on the attack
            add(t + off * beat, np.tanh(drive * np.sin(2 * np.pi * np.cumsum(f) / sr)) * np.exp(-lt * 1.2))
            cl = int(0.01 * sr)
            add(t + off * beat, rng.uniform(-1, 1, cl) * np.linspace(0.6, 0, cl))
        for s in range(steps):
            L = int(0.04 * sr)
            add(t + s * bar / steps + swing * bar / steps * (s % 2), rng.uniform(-1, 1, L) * np.exp(-np.arange(L) / sr * 90) * 0.35)
        for sb in (1, 3):
            L = int(0.2 * sr)
            add(t + sb * beat, rng.uniform(-1, 1, L) * np.exp(-np.arange(L) / sr * 18) * 0.6)
        L = int(bar * sr)
        lt = np.arange(L) / sr
        x = np.zeros(L)
        for d in chord:
            m = 60 + (tonic + d) % 12
            for k in range(1, 7):
                x += np.sin(2 * np.pi * _hz(m) * k * lt) / k
        add(t, x * np.exp(-lt * 0.8) * np.minimum(1, lt / 0.01) * 0.04)
    out /= np.max(np.abs(out)) * 1.05
    return out.astype(np.float32), sr


@pytest.mark.parametrize(
    "tonic,mode,bpm,style",
    [
        (0, "minor", 140, "trap"),
        (10, "minor", 133, "trap"),
        (4, "major", 150, "trap"),
        (9, "minor", 88, "boombap"),
    ],
)
def test_808_groove_key_and_tempo(tonic, mode, bpm, style):
    x, sr = groove(tonic, mode, bpm, style)
    r = me.analyze_samples(x, sr, "groove.wav")
    assert r["detailed"]["key"]["label"] == f"{me.NOTES[tonic]} {mode}"
    measured = r["verified_math"]["bpm"]
    # Double or half time is the same groove; the reading must be precise either way.
    assert min(abs(measured - bpm), abs(measured - 2 * bpm), abs(measured - bpm / 2)) <= 0.1


def test_tempo_is_not_limited_to_the_frame_grid():
    # 50 ms frames could only report 1200/k BPM (133.33 or 120, never 126).
    x, sr = groove(1, "minor", 126, "trap")
    assert abs(me.estimate_tempo(x, sr) - 126) <= 0.1
