//! Prints this port's tempo and key for WAV files, to compare with the Python
//! engine (`python math_engine.py <file>`):
//!
//!     cargo run --release --example analyze -- song.wav [more.wav ...]
//!
//! With --chords first, it also lists the chord every 2 seconds.

use seeing_sounds_plugin::analysis::Analyzer;

fn main() {
    let mut a = Analyzer::new();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chords = args.first().is_some_and(|a| a == "--chords");
    for path in args.into_iter().skip(chords as usize) {
        let mut r = match hound::WavReader::open(&path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        let spec = r.spec();
        let ch = spec.channels as usize;
        let raw: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => r.samples::<f32>().map(|s| s.unwrap_or(0.0)).collect(),
            hound::SampleFormat::Int => {
                let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
                r.samples::<i32>().map(|s| s.unwrap_or(0) as f32 / scale).collect()
            }
        };
        let mono: Vec<f32> = raw.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
        let sr = spec.sample_rate as f64;
        let bpm = a.tempo(&mono, sr);
        let key = a.key(&mono, sr).map(|k| k.label()).unwrap_or_else(|| "none".into());
        println!("{path}\t{bpm:.2} BPM\t{key}");
        if chords {
            let step = (2.0 * sr) as usize;
            let list: Vec<String> = mono
                .chunks(step)
                .enumerate()
                .filter(|(_, c)| c.len() == step)
                .map(|(i, c)| format!("{}:{:02} {}", i * 2 / 60, i * 2 % 60, a.chord(c, sr).map(|c| c.label()).unwrap_or("-".into())))
                .collect();
            println!("  {}", list.join("  "));
        }
    }
}
