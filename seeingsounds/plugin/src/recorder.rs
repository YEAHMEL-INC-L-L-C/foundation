//! Records a take of what the host plays, for song feedback: mono, about
//! 22-24 kHz, 16-bit. That keeps a 4-minute song near 11 MB; Gemini listens to
//! audio at a lower resolution than that anyway, and the math engine reads the
//! same tempo, key and sections from it.

/// Longest take, matching the server's feedback limit (15 minutes).
pub const MAX_SECONDS: f64 = 900.0;
const TARGET_RATE: f64 = 22050.0;
const TAPS: usize = 63;

/// A recorded take.
#[derive(Clone, Debug)]
pub struct Take {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
}

impl Take {
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / self.sample_rate as f64
    }

    /// The take as a WAV file (PCM, 16-bit, mono).
    pub fn wav(&self) -> Vec<u8> {
        let data = (self.samples.len() * 2) as u32;
        let mut f = Vec::with_capacity(44 + data as usize);
        f.extend(b"RIFF");
        f.extend((36 + data).to_le_bytes());
        f.extend(b"WAVEfmt ");
        f.extend(16u32.to_le_bytes());
        f.extend(1u16.to_le_bytes()); // PCM
        f.extend(1u16.to_le_bytes()); // mono
        f.extend(self.sample_rate.to_le_bytes());
        f.extend((self.sample_rate * 2).to_le_bytes());
        f.extend(2u16.to_le_bytes());
        f.extend(16u16.to_le_bytes());
        f.extend(b"data");
        f.extend(data.to_le_bytes());
        for s in &self.samples {
            f.extend(s.to_le_bytes());
        }
        f
    }
}

/// Integer-factor downsampler with a windowed-sinc low-pass in front.
pub struct Decimator {
    factor: usize,
    taps: Vec<f32>,
    hist: Vec<f32>,
    pos: usize,
    count: usize,
}

impl Decimator {
    pub fn new(sr: f64) -> Self {
        let factor = ((sr / TARGET_RATE).round() as usize).max(1);
        // Cut a little below the new Nyquist frequency.
        let fc = 0.45 / factor as f64;
        let mid = (TAPS - 1) as f64 / 2.0;
        let mut taps: Vec<f32> = (0..TAPS)
            .map(|i| {
                let x = i as f64 - mid;
                let sinc = if x == 0.0 { 2.0 * fc } else { (2.0 * std::f64::consts::PI * fc * x).sin() / (std::f64::consts::PI * x) };
                let w = 0.54 - 0.46 * (2.0 * std::f64::consts::PI * i as f64 / (TAPS - 1) as f64).cos();
                (sinc * w) as f32
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Self { factor, taps, hist: vec![0.0; TAPS], pos: 0, count: 0 }
    }

    pub fn out_rate(&self, sr: f64) -> u32 {
        (sr / self.factor as f64).round() as u32
    }

    /// Feeds one sample; returns an output sample every `factor` inputs.
    pub fn push(&mut self, x: f32) -> Option<f32> {
        self.hist[self.pos] = x;
        self.pos = (self.pos + 1) % TAPS;
        self.count += 1;
        if self.count < self.factor {
            return None;
        }
        self.count = 0;
        let mut acc = 0.0;
        for (k, t) in self.taps.iter().enumerate() {
            acc += t * self.hist[(self.pos + k) % TAPS];
        }
        Some(acc)
    }
}

/// Collects samples while armed and the host plays; the take ends when
/// playback stops (or at `MAX_SECONDS`).
pub struct Recorder {
    sr: f64,
    dec: Decimator,
    buf: Vec<i16>,
    active: bool,
}

impl Recorder {
    pub fn new(sr: f64) -> Self {
        Self { sr, dec: Decimator::new(sr), buf: vec![], active: false }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn seconds(&self) -> f64 {
        self.buf.len() as f64 / self.dec.out_rate(self.sr) as f64
    }

    /// Feeds samples heard while `armed && playing`. Returns the finished take
    /// when recording stops: playback stopped, or the take reached its limit.
    pub fn feed(&mut self, samples: &[f32], armed: bool, playing: bool) -> Option<Take> {
        if armed && playing {
            if !self.active {
                self.active = true;
                self.buf.clear();
                self.dec = Decimator::new(self.sr);
            }
            let limit = (MAX_SECONDS * self.dec.out_rate(self.sr) as f64) as usize;
            for &x in samples {
                if let Some(y) = self.dec.push(x) {
                    self.buf.push((y.clamp(-1.0, 1.0) * 32767.0).round() as i16);
                }
            }
            if self.buf.len() >= limit {
                self.buf.truncate(limit);
                return self.finish();
            }
            None
        } else if self.active {
            self.finish()
        } else {
            None
        }
    }

    fn finish(&mut self) -> Option<Take> {
        self.active = false;
        let samples = std::mem::take(&mut self.buf);
        (!samples.is_empty()).then(|| Take { samples, sample_rate: self.dec.out_rate(self.sr) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_while_armed_and_playing_and_stops_with_playback() {
        let mut r = Recorder::new(48000.0);
        let one_sec = vec![0.25f32; 48000];
        assert!(r.feed(&one_sec, true, false).is_none()); // armed, not playing
        assert!(!r.active());
        assert!(r.feed(&one_sec, true, true).is_none());
        assert!(r.feed(&one_sec, true, true).is_none());
        assert!((r.seconds() - 2.0).abs() < 0.01);
        let take = r.feed(&[], true, false).expect("take ends when playback stops");
        assert_eq!(take.sample_rate, 24000);
        assert!((take.seconds() - 2.0).abs() < 0.01);
        // DC passes the low-pass unchanged once the filter has filled.
        assert!((take.samples[1000] as f32 / 32767.0 - 0.25).abs() < 0.01);
    }

    #[test]
    fn low_pass_removes_what_would_alias() {
        let sr = 44100.0;
        let mut d = Decimator::new(sr);
        // 15 kHz is above the new 11 kHz Nyquist: it must nearly vanish.
        let out: Vec<f32> = (0..44100)
            .filter_map(|i| d.push((2.0 * std::f64::consts::PI * 15000.0 * i as f64 / sr).sin() as f32))
            .collect();
        let rms = (out[200..].iter().map(|v| v * v).sum::<f32>() / (out.len() - 200) as f32).sqrt();
        assert!(rms < 0.02, "{rms}");
    }

    #[test]
    fn wav_header_is_valid() {
        let t = Take { samples: vec![0, 1000, -1000], sample_rate: 22050 };
        let w = t.wav();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes([w[24], w[25], w[26], w[27]]), 22050);
        assert_eq!(u32::from_le_bytes([w[40], w[41], w[42], w[43]]), 6);
        assert_eq!(w.len(), 50);
    }
}
