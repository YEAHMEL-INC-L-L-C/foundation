//! Chopping a sample where its hits are, and tagging it with its key and
//! tempo, using the Seeing Sounds math engine (`seeing_sounds_core`).
//!
//! Onsets: the engine's onset envelope (spectral flux of log magnitude on a
//! ~10 ms hop, the one `estimate_tempo` reads), peak-picked with the rules
//! `math_engine.py` uses for its onset list: peaks at least 0.25 s apart, each
//! standing out from its surroundings by 0.75 standard deviations of the
//! envelope (scipy's `find_peaks` with `distance` and `prominence`). The gap
//! can be made shorter for busy loops. Each onset is then moved to the sample:
//! the first point where the sound rises past a fifth of the hit's peak above
//! the floor before it, pulled back to the zero crossing just before, so a
//! slice starts right before its transient and not in the middle of it.

use seeing_sounds_core::analysis::{Analyzer, NOTES};
use serde::{Deserialize, Serialize};

/// The engine's minimum gap between onsets.
pub const ENGINE_GAP_S: f32 = 0.25;
/// Gaps the window offers.
pub const GAPS_S: [f32; 3] = [0.25, 0.125, 0.06];

/// What the engine reads in a sample. Saved with the kit and in packs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tags {
    /// "D# minor", for samples of 2 s or more.
    pub key: Option<String>,
    /// How well the notes fit that key's profile (a correlation, -1 to 1).
    pub key_confidence: Option<f32>,
    /// For samples of 3 s or more with a beat.
    pub bpm: Option<f32>,
    /// For one-shots too short for a key: the strongest pitch class.
    pub note: Option<String>,
}

impl Tags {
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        if let Some(k) = &self.key {
            parts.push(match self.key_confidence {
                Some(c) => format!("{k} ({:.0}%)", c * 100.0),
                None => k.clone(),
            });
        } else if let Some(n) = &self.note {
            parts.push(format!("note {n}"));
        }
        if let Some(b) = self.bpm {
            parts.push(format!("{b:.1} BPM"));
        }
        parts.join(" · ")
    }
}

/// Key, tempo (or a one-shot's strongest note) for mono audio at `sr`.
/// Reads at most the first 90 seconds.
pub fn tag(mono: &[f32], sr: f64) -> Tags {
    let secs = mono.len() as f64 / sr;
    let x = &mono[..mono.len().min((90.0 * sr) as usize)];
    let mut a = Analyzer::new();
    let mut t = Tags::default();
    if secs >= 2.0 {
        if let Some(k) = a.key(x, sr) {
            t.key = Some(k.label());
            t.key_confidence = Some(k.confidence as f32);
        }
    } else {
        let ch = a.key_chroma(x, sr);
        let (i, mx) = ch.iter().enumerate().fold((0, 0.0), |b, (i, &v)| if v > b.1 { (i, v) } else { b });
        if mx > 0.0 {
            t.note = Some(NOTES[i].to_string());
        }
    }
    if secs >= 3.0 {
        let bpm = a.tempo(x, sr);
        if bpm > 0.0 {
            t.bpm = Some(bpm as f32);
        }
    }
    t
}

/// scipy.signal.find_peaks(e, distance=distance, prominence=prominence):
/// local maxima (the middle of flat tops), thinned so no two are closer than
/// `distance` (taller first), then kept if their prominence reaches `prominence`.
pub fn find_peaks(e: &[f64], distance: usize, prominence: f64) -> Vec<usize> {
    let n = e.len();
    let mut peaks = vec![];
    let mut i = 1;
    while i + 1 < n {
        if e[i - 1] < e[i] {
            let mut j = i;
            while j + 1 < n && e[j + 1] == e[i] {
                j += 1;
            }
            if j + 1 < n && e[j + 1] < e[i] {
                peaks.push((i + j) / 2);
                i = j;
            }
        }
        i += 1;
    }
    if distance > 1 {
        let mut order: Vec<usize> = (0..peaks.len()).collect();
        order.sort_by(|&a, &b| e[peaks[b]].total_cmp(&e[peaks[a]]).then(b.cmp(&a)));
        let mut keep = vec![true; peaks.len()];
        for &k in &order {
            if !keep[k] {
                continue;
            }
            let mut j = k;
            while j > 0 && peaks[k] - peaks[j - 1] < distance {
                j -= 1;
                keep[j] = false;
            }
            let mut j = k + 1;
            while j < peaks.len() && peaks[j] - peaks[k] < distance {
                keep[j] = false;
                j += 1;
            }
        }
        peaks = peaks.into_iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p).collect();
    }
    peaks
        .into_iter()
        .filter(|&p| {
            let h = e[p];
            let mut lmin = h;
            let mut j = p;
            while j > 0 && e[j - 1] <= h {
                j -= 1;
                lmin = lmin.min(e[j]);
            }
            let mut rmin = h;
            let mut j = p;
            while j + 1 < n && e[j + 1] <= h {
                j += 1;
                rmin = rmin.min(e[j]);
            }
            h - lmin.max(rmin) >= prominence
        })
        .collect()
}

/// Onsets as (sample position, strength), in time order.
pub fn onsets(mono: &[f32], sr: f64, min_gap_s: f32) -> Vec<(usize, f64)> {
    let (env, hs) = Analyzer::new().onset_envelope(mono, sr);
    if env.len() < 3 {
        return vec![];
    }
    let n = env.len() as f64;
    let mean = env.iter().sum::<f64>() / n;
    let std = (env.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
    if std <= 0.0 {
        return vec![];
    }
    let distance = ((min_gap_s as f64 / hs).round() as usize).max(1);
    let hop = (hs * sr).round() as usize;
    let mut out: Vec<(usize, f64)> = find_peaks(&env, distance, 0.75 * std)
        .into_iter()
        .map(|k| {
            // Frame k spans [k*hop, (k+2)*hop) and is compared with frame k-1.
            let lo = (k * hop).saturating_sub(hop / 2);
            let hi = ((k + 2) * hop).min(mono.len());
            (refine(mono, lo, hi, sr), env[k])
        })
        .collect();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// The start of the hit inside `lo..hi`: where a 1 ms look-ahead peak first
/// passes a fifth of the way from the floor before the hit to its peak, then
/// back to the zero crossing at or before it (within 1 ms).
fn refine(x: &[f32], lo: usize, hi: usize, sr: f64) -> usize {
    if hi <= lo + 2 {
        return lo;
    }
    let w = ((sr * 0.001) as usize).max(1);
    let look = |j: usize| x[j..(j + w).min(x.len())].iter().fold(0f32, |m, v| m.max(v.abs()));
    let env: Vec<f32> = (lo..hi).map(look).collect();
    let quarter = (env.len() / 4).max(1);
    let floor = env[..quarter].iter().cloned().fold(f32::MAX, f32::min);
    let peak = env.iter().cloned().fold(0f32, f32::max);
    if peak <= floor {
        return lo;
    }
    let thr = floor + 0.2 * (peak - floor);
    let k = lo + env.iter().position(|&v| v >= thr).unwrap_or(0);
    let mut j = k;
    while j > 0 && k - j < w {
        if x[j] == 0.0 || (x[j - 1] < 0.0) != (x[j] < 0.0) {
            return j;
        }
        j -= 1;
    }
    k
}

/// Up to `max` slices, as (start, end) frames, one per onset (the strongest
/// if there are more), each running to the next. If there's sound before the
/// first onset, the first slice starts at 0.
pub fn onset_slices(mono: &[f32], sr: f64, min_gap_s: f32, max: usize) -> Vec<(usize, usize)> {
    let len = mono.len();
    if len == 0 || max == 0 {
        return vec![];
    }
    let mut ons = onsets(mono, sr, min_gap_s);
    let first = ons.first().map_or(len, |o| o.0);
    let lead = first > (0.02 * sr) as usize && mono[..first].iter().any(|v| v.abs() > 0.05);
    let budget = if lead || ons.is_empty() { max - 1 } else { max };
    if ons.len() > budget {
        ons.sort_by(|a, b| b.1.total_cmp(&a.1));
        ons.truncate(budget);
        ons.sort_by_key(|o| o.0);
    }
    let mut starts: Vec<usize> = ons.into_iter().map(|o| o.0).collect();
    if lead || starts.is_empty() {
        starts.insert(0, 0);
    }
    starts.dedup();
    let mut out = Vec::with_capacity(starts.len());
    for (i, &s) in starts.iter().enumerate() {
        let e = starts.get(i + 1).copied().unwrap_or(len);
        if e > s {
            out.push((s, e));
        }
    }
    out
}

/// `n` equal slices of `frames`.
pub fn even_slices(frames: usize, n: usize) -> Vec<(usize, usize)> {
    let n = n.clamp(1, frames.max(1));
    (0..n).map(|i| (i * frames / n, (i + 1) * frames / n)).filter(|(a, b)| b > a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use seeing_sounds_core::testing::groove;

    /// Quiet noise with decaying noise bursts starting at `hits` (seconds).
    fn hits(at: &[f64], seconds: f64, sr: f64) -> Vec<f32> {
        let mut seed = 7u32;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
        };
        let n = (seconds * sr) as usize;
        let mut x: Vec<f32> = (0..n).map(|_| 0.002 * rnd()).collect();
        for &t in at {
            let s = (t * sr) as usize;
            for i in s..n.min(s + (0.2 * sr) as usize) {
                let d = (i - s) as f32 / sr as f32;
                x[i] += 0.8 * (-d * 25.0).exp() * rnd();
            }
        }
        x
    }

    #[test]
    fn finds_peaks_like_scipy() {
        // Plateaus count once (their middle), close peaks lose to taller ones,
        // and bumps that don't stand out are dropped.
        let e = [0.0, 1.0, 1.0, 1.0, 0.0, 3.0, 0.0, 0.2, 0.1, 0.25, 0.0, 2.0, 0.0];
        assert_eq!(find_peaks(&e, 1, 0.0), vec![2, 5, 7, 9, 11]);
        assert_eq!(find_peaks(&e, 1, 0.5), vec![2, 5, 11]);
        assert_eq!(find_peaks(&e, 4, 0.0), vec![5, 11]);
    }

    #[test]
    fn slices_start_right_before_each_hit() {
        let sr = 48000.0;
        let at = [0.31, 0.92, 1.57, 2.05, 2.8];
        let x = hits(&at, 3.2, sr);
        let s = onset_slices(&x, sr, ENGINE_GAP_S, 16);
        assert_eq!(s.len(), at.len(), "{s:?}");
        for ((start, _), t) in s.iter().zip(at) {
            let want = (t * sr) as i64;
            let d = *start as i64 - want;
            // At most 3 ms early, never more than half a millisecond late.
            assert!((-144..=24).contains(&d), "slice at {start}, hit at {want}");
        }
        // Slices run on to the next one, and the last to the end.
        assert_eq!(s.last().unwrap().1, x.len());
        assert_eq!(s[0].1, s[1].0);
    }

    #[test]
    fn keeps_the_strongest_when_there_are_too_many() {
        let sr = 48000.0;
        let at: Vec<f64> = (0..20).map(|i| 0.1 + i as f64 * 0.3).collect();
        let mut x = hits(&at, 6.4, sr);
        // Make hit 7 the loudest by far.
        let s7 = (at[7] * sr) as usize;
        for v in &mut x[s7..s7 + 4800] {
            *v *= 1.2;
        }
        let s = onset_slices(&x, sr, ENGINE_GAP_S, 16);
        assert_eq!(s.len(), 16);
        assert!(s.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(s.iter().any(|&(a, _)| (a as i64 - s7 as i64).abs() < 200));
    }

    #[test]
    fn a_shorter_gap_finds_sixteenths() {
        // Sixteenths at 140 BPM are 107 ms apart: the engine's 250 ms gap
        // keeps about every other one, the 60 ms gap all of them.
        let sr = 44100.0;
        let at: Vec<f64> = (0..16).map(|i| 0.05 + i as f64 * 60.0 / 140.0 / 4.0).collect();
        let x = hits(&at, 1.9, sr);
        let wide = onset_slices(&x, sr, ENGINE_GAP_S, 16).len();
        let fine = onset_slices(&x, sr, 0.06, 16).len();
        assert!(wide <= 9, "{wide}");
        assert_eq!(fine, 16);
    }

    #[test]
    fn leading_sound_gets_its_own_slice_and_silence_none() {
        let sr = 48000.0;
        assert!(onset_slices(&vec![0.0; 48000], sr, ENGINE_GAP_S, 16) == vec![(0, 48000)]);
        let mut x = hits(&[0.5, 1.0], 1.5, sr);
        for (i, v) in x[..20000].iter_mut().enumerate() {
            *v += 0.3 * (i as f32 * 0.05).sin();
        }
        let s = onset_slices(&x, sr, ENGINE_GAP_S, 16);
        assert_eq!(s[0].0, 0);
    }

    #[test]
    fn even_slices_cover_everything() {
        assert_eq!(even_slices(100, 4), vec![(0, 25), (25, 50), (50, 75), (75, 100)]);
        assert_eq!(even_slices(3, 16).len(), 3);
        assert_eq!(even_slices(0, 4), vec![]);
    }

    #[test]
    fn tags_key_and_tempo() {
        let sr = 44100.0;
        let t = tag(&groove(3, true, 140.0, 12.0, sr), sr);
        assert_eq!(t.key.as_deref(), Some("D# minor"));
        let bpm = t.bpm.unwrap();
        assert!([140.0f32, 70.0].iter().any(|b| (bpm - b).abs() < 0.2), "{bpm}");
        assert!(t.summary().starts_with("D# minor ("));
        // A one-second 808 on G: too short for a key, so its note.
        let hz = 440.0 * 2f64.powf((43.0 - 69.0) / 12.0);
        let x: Vec<f32> = (0..44100).map(|i| (0.8 * (2.0 * std::f64::consts::PI * hz * i as f64 / sr).sin()) as f32).collect();
        let t = tag(&x, sr);
        assert_eq!((t.key, t.note.as_deref(), t.bpm), (None, Some("G"), None));
    }
}
