//! Tempo and key, ported from `math_engine.py` (`estimate_tempo`, `key_chroma`,
//! `estimate_key`). The constants and steps match the Python engine so the
//! plug-in, the web app and the server give the same reading for the same audio;
//! `examples/analyze.rs` prints this port's reading of a WAV for comparison.
//!
//! Nothing here runs on the audio thread: it allocates and does FFTs.

use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

pub const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
// Krumhansl-Kessler key profiles.
const MAJOR: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

// Key (see math_engine.py for the reasoning behind each value).
const KEY_UP_LO: f64 = 180.0;
const KEY_UP_HI: f64 = 4186.0;
const KEY_BASS_LO: f64 = 27.5;
const KEY_PEAK_FLOOR: f64 = 0.05;
const KEY_HARM_TOL: f64 = 0.025;
const KEY_HARM_RATIO: f64 = 0.36;
const KEY_BASS_WEIGHT: f64 = 0.5;
const KEY_HOLD_TOL: f64 = 0.01;
const BASS_HARMS: &[f64] = &[3.0, 5.0, 6.0];
const UP_OVER_BASS: &[f64] = &[3.0, 5.0, 6.0, 7.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0];
const UP_SELF: &[f64] = &[3.0, 5.0, 6.0, 7.0];
// For chords, the 7th harmonic (about a minor 7th above the root, within 2%) is not
// treated as an overtone, or every m7 and 7 chord over an 808 would lose its 7th.
const CHORD_OVER_BASS: &[f64] = &[3.0, 5.0, 6.0, 9.0, 10.0, 12.0, 15.0];
const CHORD_SELF: &[f64] = &[3.0, 5.0, 6.0];
/// The engine's analysis frame hop, in ms (`analyze_samples(hop_ms=50)`).
const HOP_MS: f64 = 50.0;

// Tempo.
const TEMPO_LO: f64 = 65.0;
const TEMPO_HI: f64 = 180.0;
const TEMPO_STEP: f64 = 0.05;
const TEMPO_CENTER: f64 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub tonic: usize,
    pub minor: bool,
    pub confidence: f64,
    pub runner_up: (usize, bool),
    /// The runner-up's score, on the same scale as `confidence`.
    pub runner_up_confidence: f64,
}

impl Key {
    pub fn label(&self) -> String {
        label(self.tonic, self.minor)
    }
}

pub fn label(tonic: usize, minor: bool) -> String {
    format!("{} {}", NOTES[tonic], if minor { "minor" } else { "major" })
}

type Peak = (f64, f64); // (frequency Hz, magnitude)

/// Holds FFT plans and windows between runs, so a live analyzer re-plans nothing.
pub struct Analyzer {
    planner: FftPlanner<f64>,
    ffts: HashMap<usize, Arc<dyn Fft<f64>>>,
    windows: HashMap<usize, Vec<f64>>,
    buf: Vec<Complex<f64>>,
    scratch: Vec<Complex<f64>>,
}

/// numpy's `np.hanning(n)`.
fn hanning(n: usize) -> Vec<f64> {
    if n == 1 {
        return vec![1.0];
    }
    (0..n).map(|k| 0.5 - 0.5 * (2.0 * PI * k as f64 / (n - 1) as f64).cos()).collect()
}

/// Round half to even at 4 decimals, like numpy's `.round(4)`.
fn round4(v: f64) -> f64 {
    (v * 1e4).round_ties_even() / 1e4
}

impl Default for Analyzer {
    fn default() -> Self {
        Self {
            planner: FftPlanner::new(),
            ffts: HashMap::new(),
            windows: HashMap::new(),
            buf: vec![],
            scratch: vec![],
        }
    }
}

impl Analyzer {
    pub fn new() -> Self {
        Self::default()
    }

    /// |rfft(seg * hanning(n))| for a segment already copied into `seg` (length n).
    fn magnitude(&mut self, seg: &[f64]) -> Vec<f64> {
        let n = seg.len();
        let fft = self.ffts.entry(n).or_insert_with(|| self.planner.plan_fft_forward(n)).clone();
        let w = self.windows.entry(n).or_insert_with(|| hanning(n));
        self.buf.clear();
        self.buf.extend(seg.iter().zip(w.iter()).map(|(x, w)| Complex::new(x * w, 0.0)));
        self.scratch.resize(fft.get_inplace_scratch_len(), Complex::default());
        fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        self.buf[..n / 2 + 1].iter().map(|c| c.norm()).collect()
    }

    /// `_spectrum`: a length-L window centred on sample `center`, zero-padded at the edges.
    fn spectrum(&mut self, x: &[f32], center: isize, l: usize) -> Vec<f64> {
        let a = center - (l / 2) as isize;
        let mut seg = vec![0.0f64; l];
        let lo = a.max(0);
        let hi = (a + l as isize).min(x.len() as isize);
        if hi > lo {
            for i in lo..hi {
                seg[(i - a) as usize] = x[i as usize] as f64;
            }
        }
        self.magnitude(&seg)
    }

    /// Track chroma for key detection: the sum of `key_chroma`'s per-frame rows.
    pub fn key_chroma(&mut self, x: &[f32], sr: f64) -> [f64; 12] {
        let hop = ((sr * HOP_MS / 1000.0) as usize).max(1);
        let win = hop * 2;
        let nframes = if x.len() >= win { (x.len() - win) / hop + 1 } else { 0 };
        let lu = 1usize << (sr * 0.3).log2().ceil() as u32;
        let lb = 4 * lu;
        let su = ((lu / 2) / hop).max(1);
        let sb = 4 * su;
        let (mut ups, mut bss): (Vec<[f64; 12]>, Vec<[f64; 12]>) = (vec![], vec![]);
        let mut bpk: Vec<Peak> = vec![];
        let mut prev: Vec<Peak> = vec![];
        for i in (0..nframes).step_by(su) {
            let c = (i * hop + win / 2) as isize;
            if i % sb == 0 {
                let m = self.spectrum(x, c, lb);
                bpk = fundamentals(peaks(&m, sr / lb as f64, KEY_BASS_LO, KEY_UP_LO), &[], &[], BASS_HARMS);
                bss.push(pitch_classes(&bpk));
            } else {
                bss.push([0.0; 12]);
            }
            let base: Vec<Peak> = bpk.iter().map(|&(f, g)| (f, g * lu as f64 / lb as f64)).collect();
            let m = self.spectrum(x, c, lu);
            let pk = fundamentals(peaks(&m, sr / lu as f64, KEY_UP_LO, KEY_UP_HI), &base, UP_OVER_BASS, UP_SELF);
            ups.push(pitch_classes(&sustained(&pk, &prev)));
            prev = pk;
        }
        let total = |v: &[[f64; 12]]| v.iter().flat_map(|r| r.iter()).sum::<f64>();
        let (tu, tb) = (total(&ups), total(&bss));
        let mut ch = [0.0; 12];
        for i in 0..nframes {
            let (u, b) = (&ups[i / su], &bss[i / su]);
            for p in 0..12 {
                ch[p] += u[p] / (tu + 1e-12) + KEY_BASS_WEIGHT * b[p] / (tb + 1e-12);
            }
        }
        ch
    }

    /// Upper and bass pitch-class strengths over a short clip (about 2 s), for
    /// chords: one bass window across the clip's middle, and upper windows a
    /// quarter-window apart, with the key code's overtone and sustain filters.
    pub fn chord_chroma(&mut self, x: &[f32], sr: f64) -> ([f64; 12], [f64; 12]) {
        let lu = 1usize << (sr * 0.3).log2().ceil() as u32;
        let lb = 4 * lu;
        let bpk = {
            let m = self.spectrum(x, (x.len() / 2) as isize, lb);
            fundamentals(peaks(&m, sr / lb as f64, KEY_BASS_LO, KEY_UP_LO), &[], &[], BASS_HARMS)
        };
        let base: Vec<Peak> = bpk.iter().map(|&(f, g)| (f, g * lu as f64 / lb as f64)).collect();
        let mut up = [0.0; 12];
        let mut prev: Vec<Peak> = vec![];
        let mut c = lu / 2;
        while c + lu / 2 <= x.len() {
            let m = self.spectrum(x, c as isize, lu);
            let pk = fundamentals(peaks(&m, sr / lu as f64, KEY_UP_LO, KEY_UP_HI), &base, CHORD_OVER_BASS, CHORD_SELF);
            for (a, b) in up.iter_mut().zip(pitch_classes(&sustained(&pk, &prev))) {
                *a += b;
            }
            prev = pk;
            c += lu / 4;
        }
        (up, pitch_classes(&bpk))
    }

    /// Loudness in `n` log-spaced bands from 40 Hz to 16 kHz over the last 4096
    /// samples of `x`, each 0..1 (a 54 dB range, tilted +4.5 dB per octave above
    /// 1 kHz and down below it, so a mix looks level). For the visualizer.
    pub fn bands(&mut self, x: &[f32], sr: f64, n: usize) -> Vec<f32> {
        const N: usize = 4096;
        let mut seg = vec![0.0f64; N];
        let take = x.len().min(N);
        for (d, v) in seg[N - take..].iter_mut().zip(&x[x.len() - take..]) {
            *d = *v as f64;
        }
        let m = self.magnitude(&seg);
        let df = sr / N as f64;
        let (lo, hi) = (40.0f64, 16000.0f64.min(sr / 2.0 - df));
        (0..n)
            .map(|b| {
                let f0 = lo * (hi / lo).powf(b as f64 / n as f64);
                let f1 = lo * (hi / lo).powf((b + 1) as f64 / n as f64);
                let (k0, k1) = ((f0 / df).floor() as usize, ((f1 / df).ceil() as usize).max((f0 / df).floor() as usize + 1));
                let peak = m[k0.min(m.len() - 1)..k1.min(m.len())].iter().cloned().fold(0.0, f64::max);
                // A full-scale sine under a Hann window peaks at N/4.
                let db = 20.0 * (peak / (N as f64 / 4.0) + 1e-12).log10() + 4.5 * ((f0 * f1).sqrt() / 1000.0).log2();
                ((db + 62.0) / 54.0).clamp(0.0, 1.0) as f32
            })
            .collect()
    }

    pub fn chord(&mut self, x: &[f32], sr: f64) -> Option<Chord> {
        let (up, bass) = self.chord_chroma(x, sr);
        estimate_chord(&up, &bass)
    }

    pub fn key(&mut self, x: &[f32], sr: f64) -> Option<Key> {
        estimate_key(&self.key_chroma(x, sr))
    }

    /// `onset_envelope`: spectral flux of log magnitude on a ~10 ms hop, minus a
    /// one-second moving average, half-wave rectified. Returns (envelope, hop seconds).
    pub fn onset_envelope(&mut self, x: &[f32], sr: f64) -> (Vec<f64>, f64) {
        let th = 1usize << (sr * 0.01).log2().round() as u32;
        let mut env = vec![];
        let mut prev: Option<Vec<f64>> = None;
        let mut s = 0;
        let mut seg = vec![0.0f64; 2 * th];
        while s + 2 * th <= x.len() {
            for (d, v) in seg.iter_mut().zip(&x[s..s + 2 * th]) {
                *d = *v as f64;
            }
            let m: Vec<f64> = self.magnitude(&seg).into_iter().map(|v| (100.0 * v).ln_1p()).collect();
            env.push(match &prev {
                None => 0.0,
                Some(p) => m.iter().zip(p).map(|(a, b)| (a - b).max(0.0)).sum(),
            });
            prev = Some(m);
            s += th;
        }
        let hs = th as f64 / sr;
        let n = env.len();
        let r = ((0.5 / hs).round() as usize).max(1);
        let mut cs = vec![0.0; n + 1];
        for i in 0..n {
            cs[i + 1] = cs[i] + env[i];
        }
        let out = (0..n)
            .map(|i| {
                let lo = i.saturating_sub(r);
                let hi = (i + r + 1).min(n);
                (env[i] - (cs[hi] - cs[lo]) / (hi - lo) as f64).max(0.0)
            })
            .collect();
        (out, hs)
    }

    /// `estimate_tempo`: strength of the onset envelope at each tempo on a 0.05 BPM
    /// grid (plus its 2x and 4x subdivisions), peak picked with a gentle preference
    /// for ~100 BPM, then refined on the raw strengths. 0.0 when there's no beat.
    pub fn tempo(&mut self, x: &[f32], sr: f64) -> f64 {
        let (e, hs) = self.onset_envelope(x, sr);
        if e.len() < 8 || !e.iter().any(|&v| v > 0.0) {
            return 0.0;
        }
        let nb = ((TEMPO_HI - TEMPO_LO) / TEMPO_STEP).round() as usize + 1;
        let bpms: Vec<f64> = (0..nb).map(|k| TEMPO_LO + TEMPO_STEP * k as f64).collect();
        let sc: Vec<f64> = bpms
            .iter()
            .map(|&b| [1.0, 2.0, 4.0].iter().map(|m| strength(&e, b * m / 60.0 * hs)).sum())
            .collect();
        let pref = |b: f64| (-0.5 * (b / TEMPO_CENTER).log2().powi(2)).exp();
        let mut k = 0;
        for i in 1..nb {
            if sc[i] * pref(bpms[i]) > sc[k] * pref(bpms[k]) {
                k = i;
            }
        }
        let mut bpm = bpms[k];
        if k > 0 && k < nb - 1 {
            let (a, b, c) = (sc[k - 1], sc[k], sc[k + 1]);
            let den = a - 2.0 * b + c;
            if den != 0.0 {
                bpm += TEMPO_STEP * 0.5 * (a - c) / den;
            }
        }
        (bpm * 100.0).round() / 100.0
    }
}

/// |Σ e[n]·exp(-2πi·cycles·n)|, by a rotating phasor (renormalised now and then
/// so rounding doesn't drift its length).
fn strength(e: &[f64], cycles_per_frame: f64) -> f64 {
    let step = Complex::from_polar(1.0, -2.0 * PI * cycles_per_frame);
    let mut z = Complex::new(1.0, 0.0);
    let mut acc = Complex::new(0.0, 0.0);
    for (n, &v) in e.iter().enumerate() {
        acc += z * v;
        z *= step;
        if n % 256 == 255 {
            z /= z.norm();
        }
    }
    acc.norm()
}

/// `_peaks`: local maxima above 5% of the band's highest, with parabolic interpolation.
fn peaks(m: &[f64], df: f64, fmin: f64, fmax: f64) -> Vec<Peak> {
    let k0 = ((fmin / df).ceil() as usize).max(1);
    let k1 = ((fmax / df).floor() as usize).min(m.len().saturating_sub(2));
    if k1 < k0 {
        return vec![];
    }
    let thr = m[k0..=k1].iter().cloned().fold(f64::MIN, f64::max) * KEY_PEAK_FLOOR;
    let mut out = vec![];
    for k in k0..=k1 {
        let (a, b, c) = (m[k - 1], m[k], m[k + 1]);
        if b > a && b >= c && b > thr {
            let den = a - 2.0 * b + c;
            let d = if den != 0.0 { 0.5 * (a - c) / den } else { 0.0 };
            out.push(((k as f64 + d) * df, b));
        }
    }
    out
}

fn is_overtone(f: f64, mg: f64, base: &[Peak], harms: &[f64]) -> bool {
    base.iter().any(|&(g, gm)| mg <= KEY_HARM_RATIO * gm && harms.iter().any(|h| (f / (h * g) - 1.0).abs() < KEY_HARM_TOL))
}

fn fundamentals(pk: Vec<Peak>, base: &[Peak], base_harms: &[f64], self_harms: &[f64]) -> Vec<Peak> {
    let mut kept: Vec<Peak> = vec![];
    for (f, mg) in pk {
        if is_overtone(f, mg, base, base_harms) || is_overtone(f, mg, &kept, self_harms) {
            continue;
        }
        kept.push((f, mg));
    }
    kept
}

/// Peaks that were also there in the previous window: notes hold, noise moves.
fn sustained(pk: &[Peak], prev: &[Peak]) -> Vec<Peak> {
    if prev.is_empty() {
        return vec![];
    }
    pk.iter()
        .filter(|&&(f, _)| prev.iter().map(|&(p, _)| (p / f - 1.0).abs()).fold(f64::MAX, f64::min) < KEY_HOLD_TOL)
        .cloned()
        .collect()
}

fn pitch_classes(pk: &[Peak]) -> [f64; 12] {
    let mut fc = [0.0; 12];
    for &(f, mg) in pk {
        let midi = (69.0 + 12.0 * (f / 440.0).log2()).round_ties_even() as i64;
        fc[midi.rem_euclid(12) as usize] += mg;
    }
    fc
}

fn pearson(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let ma = a.iter().sum::<f64>() / 12.0;
    let mb = b.iter().sum::<f64>() / 12.0;
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        let (da, db) = (a[i] - ma, b[i] - mb);
        sab += da * db;
        saa += da * da;
        sbb += db * db;
    }
    sab / (saa * sbb).sqrt()
}

/// `estimate_key`: best Krumhansl-Kessler match for a track chroma.
pub fn estimate_key(ch: &[f64; 12]) -> Option<Key> {
    let mx = ch.iter().cloned().fold(0.0, f64::max);
    if mx <= 0.0 {
        return None;
    }
    let mut chn = [0.0; 12];
    for i in 0..12 {
        chn[i] = round4(ch[i] / (mx + 1e-12));
    }
    let mut scores = vec![];
    for (minor, prof) in [(false, &MAJOR), (true, &MINOR)] {
        for tonic in 0..12 {
            let mut rot = [0.0; 12];
            for i in 0..12 {
                rot[i] = prof[(i + 12 - tonic) % 12];
            }
            scores.push((tonic, minor, pearson(&chn, &rot)));
        }
    }
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|&i, &j| scores[j].2.partial_cmp(&scores[i].2).unwrap_or(std::cmp::Ordering::Equal).then(i.cmp(&j)));
    let (b, s) = (scores[order[0]], scores[order[1]]);
    Some(Key { tonic: b.0, minor: b.1, confidence: round4(b.2), runner_up: (s.0, s.1), runner_up_confidence: round4(s.2) })
}

/// Chord qualities: suffix and intervals above the root.
pub const QUALITIES: [(&str, &[usize]); 7] = [
    ("", &[0, 4, 7]),
    ("m", &[0, 3, 7]),
    ("dim", &[0, 3, 6]),
    ("sus4", &[0, 5, 7]),
    ("7", &[0, 4, 7, 10]),
    ("maj7", &[0, 4, 7, 11]),
    ("m7", &[0, 3, 7, 10]),
];
/// Weakest match that still counts as a chord.
const CHORD_MIN_SCORE: f64 = 0.6;
/// Anything but a plain major or minor triad (7ths, dim, sus4) must beat it by
/// this factor: one stray note (a vocal, an 808 overtone) shouldn't recolor the chord.
const COLOR_PENALTY: f64 = 0.94;
/// Bonus when the bass plays the chord's root.
const ROOT_IN_BASS_BONUS: f64 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub root: usize,
    pub quality: usize,
}

impl Chord {
    pub fn label(&self) -> String {
        format!("{}{}", NOTES[self.root], QUALITIES[self.quality].0)
    }
    /// Packed for an atomic: root * 8 + quality.
    pub fn pack(&self) -> i32 {
        (self.root * 8 + self.quality) as i32
    }
    pub fn unpack(v: i32) -> Option<Chord> {
        (v >= 0 && (v % 8) < QUALITIES.len() as i32 && v / 8 < 12)
            .then(|| Chord { root: (v / 8) as usize, quality: (v % 8) as usize })
    }
    /// Pitch classes of the chord, root first.
    pub fn pitch_classes(&self) -> Vec<usize> {
        QUALITIES[self.quality].1.iter().map(|i| (self.root + i) % 12).collect()
    }
}

/// Best chord template for upper and bass pitch-class strengths (cosine match,
/// plus a bonus when the bass holds the root), or None if nothing fits well.
pub fn estimate_chord(up: &[f64; 12], bass: &[f64; 12]) -> Option<Chord> {
    let (su, sb): (f64, f64) = (up.iter().sum(), bass.iter().sum());
    if su <= 0.0 {
        return None;
    }
    let mut v = [0.0; 12];
    for i in 0..12 {
        v[i] = up[i] / su + if sb > 0.0 { KEY_BASS_WEIGHT * bass[i] / sb } else { 0.0 };
    }
    let norm = v.iter().map(|a| a * a).sum::<f64>().sqrt();
    let bass_root = (sb > 0.0).then(|| (0..12).max_by(|&a, &b| bass[a].total_cmp(&bass[b])).unwrap());
    let mut best: Option<(f64, Chord)> = None;
    for root in 0..12 {
        for (q, (_, iv)) in QUALITIES.iter().enumerate() {
            let hit: f64 = iv.iter().map(|i| v[(root + i) % 12]).sum();
            let mut score = hit / (norm * (iv.len() as f64).sqrt());
            if q > 1 {
                score *= COLOR_PENALTY;
            }
            if bass_root == Some(root) {
                score += ROOT_IN_BASS_BONUS;
            }
            if best.map_or(true, |(b, _)| score > b) {
                best = Some((score, Chord { root, quality: q }));
            }
        }
    }
    best.filter(|(s, _)| *s >= CHORD_MIN_SCORE).map(|(_, c)| c)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A synthetic groove: kick on every beat, an 808 (sine with 3rd/5th
    /// overtones) on the tonic, and a sustained triad pad.
    pub fn groove(tonic: usize, minor: bool, bpm: f64, seconds: f64, sr: f64) -> Vec<f32> {
        let n = (seconds * sr) as usize;
        let beat = 60.0 / bpm;
        let hz = |midi: f64| 440.0 * 2f64.powf((midi - 69.0) / 12.0);
        let root = 36.0 + tonic as f64; // C2..B2
        let third = if minor { 3.0 } else { 4.0 };
        let chord = [root + 24.0, root + 24.0 + third, root + 31.0];
        let mut x = vec![0.0f32; n];
        for i in 0..n {
            let t = i as f64 / sr;
            let tb = t % beat;
            let kick = (-tb * 30.0).exp() * (2.0 * PI * (50.0 + 100.0 * (-tb * 40.0).exp()) * tb).sin();
            let f0 = hz(root);
            let b808 = (2.0 * PI * f0 * t).sin() + 0.2 * (2.0 * PI * 3.0 * f0 * t).sin() + 0.1 * (2.0 * PI * 5.0 * f0 * t).sin();
            let pad: f64 = chord.iter().map(|&m| (2.0 * PI * hz(m) * t).sin()).sum();
            x[i] = (0.5 * kick + 0.3 * b808 * (-tb * 3.0).exp() + 0.08 * pad) as f32;
        }
        x
    }

    #[test]
    fn reads_tempo_and_key_of_a_groove() {
        for &(tonic, minor, bpm) in &[(0, true, 140.0), (9, true, 88.0), (4, false, 126.0), (10, true, 133.0)] {
            let sr = 44100.0;
            let x = groove(tonic, minor, bpm, 16.0, sr);
            let mut a = Analyzer::new();
            let got = a.tempo(&x, sr);
            let ok = [bpm, bpm * 2.0, bpm / 2.0].iter().any(|b| (got - b).abs() < 0.1);
            assert!(ok, "tempo {got} for {bpm}");
            let key = a.key(&x, sr).expect("a key");
            assert_eq!(key.label(), label(tonic, minor), "key for {}", label(tonic, minor));
        }
    }

    #[test]
    fn silence_has_no_tempo_or_key() {
        let x = vec![0.0f32; 44100 * 8];
        let mut a = Analyzer::new();
        assert_eq!(a.tempo(&x, 44100.0), 0.0);
        assert!(a.key(&x, 44100.0).is_none());
    }

    #[test]
    fn hanning_matches_numpy() {
        let w = hanning(5);
        let want = [0.0, 0.5, 1.0, 0.5, 0.0];
        for (a, b) in w.iter().zip(want) {
            assert!((a - b).abs() < 1e-12);
        }
    }

    /// Two seconds of a held chord (MIDI notes) over an 808 on `bass`.
    fn held(notes: &[f64], bass: f64, sr: f64) -> Vec<f32> {
        let hz = |m: f64| 440.0 * 2f64.powf((m - 69.0) / 12.0);
        (0..(2.0 * sr) as usize)
            .map(|i| {
                let t = i as f64 / sr;
                let pad: f64 = notes.iter().map(|&m| (2.0 * PI * hz(m) * t).sin()).sum();
                let f0 = hz(bass);
                (0.1 * pad + 0.3 * ((2.0 * PI * f0 * t).sin() + 0.2 * (2.0 * PI * 3.0 * f0 * t).sin())) as f32
            })
            .collect()
    }

    #[test]
    fn reads_chords() {
        let sr = 48000.0;
        let mut a = Analyzer::new();
        let cases: [(&[f64], f64, &str); 5] = [
            (&[60.0, 64.0, 67.0], 36.0, "C"),
            (&[57.0, 60.0, 64.0], 45.0, "Am"),
            (&[55.0, 59.0, 62.0, 65.0], 43.0, "G7"),
            (&[62.0, 65.0, 69.0, 72.0], 38.0, "Dm7"),
            (&[63.0, 66.0, 70.0], 39.0, "D#m"),
        ];
        for (notes, bass, want) in cases {
            let c = a.chord(&held(notes, bass, sr), sr).map(|c| c.label());
            assert_eq!(c.as_deref(), Some(want));
        }
        assert!(a.chord(&vec![0.0; 96000], sr).is_none());
    }

    #[test]
    fn chord_packing_round_trips() {
        for root in 0..12 {
            for quality in 0..QUALITIES.len() {
                let c = Chord { root, quality };
                assert_eq!(Chord::unpack(c.pack()), Some(c));
            }
        }
        assert_eq!(Chord::unpack(-1), None);
    }

    #[test]
    fn bands_light_up_where_the_sound_is() {
        let sr = 48000.0;
        let x: Vec<f32> = (0..8192).map(|i| (0.5 * (2.0 * PI * 1000.0 * i as f64 / sr).sin()) as f32).collect();
        let b = Analyzer::new().bands(&x, sr, 32);
        let top = (0..32).max_by(|&i, &j| b[i].total_cmp(&b[j])).unwrap();
        // 1 kHz is band 17 of 32 between 40 Hz and 16 kHz.
        assert_eq!(top, ((1000.0f64 / 40.0).ln() / (400.0f64).ln() * 32.0) as usize);
        assert!(b[top] > 0.8 && b[2] < 0.2);
        assert!(Analyzer::new().bands(&[0.0; 4096], sr, 32).iter().all(|&v| v == 0.0));
    }
}
