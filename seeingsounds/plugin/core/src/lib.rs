//! The Seeing Sounds math shared by both plug-ins (the analyzer and the
//! sampler): tempo, key, chords and the onset envelope, ported from
//! `math_engine.py`. No audio-thread code lives here.

pub mod analysis;

/// Test signals, for this crate's tests and the plug-ins' tests.
#[doc(hidden)]
pub mod testing {
    use std::f64::consts::PI;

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
}
