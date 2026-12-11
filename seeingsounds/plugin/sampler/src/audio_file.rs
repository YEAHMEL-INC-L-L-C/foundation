//! Reading samples. WAV only for now (16, 24 and 32-bit integer, 32-bit float,
//! 8-bit; mono or stereo; any rate), which covers what DAWs and sample packs
//! bounce. Longer than ten minutes is refused rather than filling memory.

use crate::engine::SampleData;
use std::io::{Read, Seek};
use std::path::Path;

pub const MAX_SECONDS: f64 = 600.0;

/// File types the sampler opens.
pub const EXTENSIONS: [&str; 2] = ["wav", "wave"];

pub fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn load(path: &Path) -> Result<SampleData, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !is_audio(path) {
        return Err(format!("{name}: only WAV files for now"));
    }
    let f = std::fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
    decode(std::io::BufReader::new(f), name)
}

pub fn decode<R: Read + Seek>(reader: R, name: String) -> Result<SampleData, String> {
    let r = hound::WavReader::new(reader).map_err(|e| format!("{name}: {e}"))?;
    let spec = r.spec();
    let ch = spec.channels.max(1) as usize;
    if spec.sample_rate == 0 {
        return Err(format!("{name}: no sample rate"));
    }
    let frames = r.duration() as usize;
    if frames as f64 / spec.sample_rate as f64 > MAX_SECONDS {
        return Err(format!("{name}: longer than {} minutes", MAX_SECONDS / 60.0));
    }
    if frames == 0 {
        return Err(format!("{name}: no audio in the file"));
    }
    // Keep the first two channels; anything past stereo is dropped.
    let keep = ch.min(2);
    let mut out = vec![Vec::with_capacity(frames); keep];
    let mut push = |i: usize, v: f32| {
        if i % ch < keep {
            out[i % ch].push(v);
        }
    };
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for (i, s) in r.into_samples::<f32>().enumerate() {
                push(i, s.map_err(|e| format!("{name}: {e}"))?);
            }
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1i64 << (spec.bits_per_sample.clamp(8, 32) - 1)) as f32;
            for (i, s) in r.into_samples::<i32>().enumerate() {
                push(i, s.map_err(|e| format!("{name}: {e}"))? as f32 * scale);
            }
        }
    }
    let n = out.iter().map(|c| c.len()).min().unwrap_or(0);
    for c in &mut out {
        c.truncate(n);
        for v in c.iter_mut() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
    }
    Ok(SampleData::new(name, spec.sample_rate as f64, out))
}

/// Writes 32-bit float WAV (for tests and examples).
pub fn write_wav(path: &Path, rate: u32, channels: &[Vec<f32>]) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: channels.len() as u16,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    let n = channels.first().map_or(0, |c| c.len());
    for i in 0..n {
        for c in channels {
            w.write_sample(c[i]).map_err(|e| e.to_string())?;
        }
    }
    w.finalize().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn wav_bytes(spec: hound::WavSpec, samples: &[i32]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        let mut w = hound::WavWriter::new(&mut buf, spec).unwrap();
        for &s in samples {
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        buf.into_inner()
    }

    #[test]
    fn reads_24_bit_stereo() {
        let spec = hound::WavSpec { channels: 2, sample_rate: 44100, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let half = 1 << 22;
        let bytes = wav_bytes(spec, &[half, -half, 0, half]);
        let s = decode(Cursor::new(bytes), "x.wav".into()).unwrap();
        assert_eq!(s.rate, 44100.0);
        assert_eq!(s.channels.len(), 2);
        assert_eq!(s.channels[0], vec![0.5, 0.0]);
        assert_eq!(s.channels[1], vec![-0.5, 0.5]);
    }

    #[test]
    fn keeps_two_of_many_channels() {
        let spec = hound::WavSpec { channels: 4, sample_rate: 48000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let bytes = wav_bytes(spec, &[16384, 0, 1, 1, 0, 16384, 1, 1]);
        let s = decode(Cursor::new(bytes), "x.wav".into()).unwrap();
        assert_eq!(s.channels.len(), 2);
        assert_eq!(s.channels[0], vec![0.5, 0.0]);
    }

    #[test]
    fn refuses_what_it_cant_read() {
        assert!(decode(Cursor::new(b"not a wav".to_vec()), "x.wav".into()).is_err());
        assert!(load(Path::new("song.mp3")).err().unwrap().contains("only WAV"));
        assert!(is_audio(Path::new("Kick.WAV")));
    }
}
