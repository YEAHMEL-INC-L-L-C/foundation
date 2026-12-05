//! The live analyzer: the audio thread hands mono samples over a lock-free ring
//! buffer, and a background thread keeps the last few seconds and re-reads tempo
//! and key about once a second. Results go out through atomics the GUI reads.

use crate::analysis::Analyzer;
use nih_plug::prelude::AtomicF32;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// How much audio each reading looks at.
pub const WINDOW_SECONDS: f64 = 12.0;
/// No reading until there's this much audio (tempo needs a few bars).
pub const MIN_SECONDS: f64 = 6.0;
/// How often a new reading is made.
pub const UPDATE_SECONDS: f64 = 1.0;

/// What the GUI shows. Written by the audio thread (transport, level) and the
/// analysis thread (tempo, key); read by the GUI.
#[derive(Default)]
pub struct Readings {
    pub bpm: AtomicF32,
    /// Tonic 0-11, +12 for minor; -1 for no key yet.
    pub key: AtomicI32,
    pub key_confidence: AtomicF32,
    pub runner_up: AtomicI32,
    /// Seconds of audio in the current window.
    pub heard_seconds: AtomicF32,
    pub host_bpm: AtomicF32,
    pub host_playing: AtomicBool,
    pub level: AtomicF32,
    /// Set by the audio thread to drop what's been heard (playback restarted).
    pub clear: AtomicBool,
    /// Samples the analysis thread couldn't keep up with (should stay 0).
    pub dropped: AtomicU32,
}

impl Readings {
    pub fn new() -> Self {
        let r = Self::default();
        r.key.store(-1, Ordering::Relaxed);
        r.runner_up.store(-1, Ordering::Relaxed);
        r
    }
}

pub struct LiveAnalyzer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LiveAnalyzer {
    /// Starts the analysis thread; returns it with the producer the audio thread writes to.
    pub fn start(sr: f64, readings: Arc<Readings>) -> (Self, Producer<f32>) {
        // Four seconds of slack in case the thread is busy with a reading.
        let (tx, rx) = RingBuffer::new((sr * 4.0) as usize);
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = std::thread::Builder::new()
            .name("seeing-sounds-analysis".into())
            .spawn(move || run(rx, sr, readings, s))
            .ok();
        (Self { stop, thread }, tx)
    }
}

impl Drop for LiveAnalyzer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(mut rx: Consumer<f32>, sr: f64, out: Arc<Readings>, stop: Arc<AtomicBool>) {
    let cap = (sr * WINDOW_SECONDS) as usize;
    // A circular window of the most recent `cap` samples.
    let mut ring = vec![0.0f32; cap];
    let (mut write, mut filled, mut since) = (0usize, 0usize, 0usize);
    let mut analyzer = Analyzer::new();
    let mut window = Vec::with_capacity(cap);
    while !stop.load(Ordering::Relaxed) {
        if out.clear.swap(false, Ordering::Relaxed) {
            filled = 0;
            since = 0;
            out.key.store(-1, Ordering::Relaxed);
            out.runner_up.store(-1, Ordering::Relaxed);
            out.bpm.store(0.0, Ordering::Relaxed);
        }
        let n = rx.slots();
        if let Ok(chunk) = rx.read_chunk(n) {
            for v in chunk {
                ring[write] = v;
                write = (write + 1) % cap;
            }
        }
        filled = (filled + n).min(cap);
        since += n;
        out.heard_seconds.store((filled as f64 / sr) as f32, Ordering::Relaxed);

        if filled as f64 >= sr * MIN_SECONDS && since as f64 >= sr * UPDATE_SECONDS {
            since = 0;
            window.clear();
            let start = (write + cap - filled) % cap;
            window.extend((0..filled).map(|i| ring[(start + i) % cap]));
            if window.iter().any(|v| v.abs() > 1e-4) {
                out.bpm.store(analyzer.tempo(&window, sr) as f32, Ordering::Relaxed);
                match analyzer.key(&window, sr) {
                    Some(k) => {
                        out.key.store(k.tonic as i32 + if k.minor { 12 } else { 0 }, Ordering::Relaxed);
                        out.key_confidence.store(k.confidence as f32, Ordering::Relaxed);
                        let (t, m) = k.runner_up;
                        out.runner_up.store(t as i32 + if m { 12 } else { 0 }, Ordering::Relaxed);
                    }
                    None => out.key.store(-1, Ordering::Relaxed),
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// "A minor" from a packed key (tonic + 12 for minor), or None for -1.
pub fn key_label(packed: i32) -> Option<String> {
    (0..24).contains(&packed).then(|| crate::analysis::label((packed % 12) as usize, packed >= 12))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::tests::groove;
    use std::time::Instant;

    #[test]
    fn reads_a_groove_streamed_in_blocks() {
        let sr = 48000.0;
        let r = Arc::new(Readings::new());
        let (live, mut tx) = LiveAnalyzer::start(sr, r.clone());
        // Like a host: 512-sample blocks, in real time's order (faster than real time).
        for block in groove(9, true, 88.0, 10.0, sr).chunks(512) {
            for &v in block {
                while tx.push(v).is_err() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        let t = Instant::now();
        while r.key.load(Ordering::Relaxed) < 0 && t.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(key_label(r.key.load(Ordering::Relaxed)).as_deref(), Some("A minor"));
        assert!((r.bpm.load(Ordering::Relaxed) - 88.0).abs() < 0.1);
        drop(live); // joins the thread
        assert_eq!(r.dropped.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn key_label_unpacks() {
        assert_eq!(key_label(9 + 12).as_deref(), Some("A minor"));
        assert_eq!(key_label(0).as_deref(), Some("C major"));
        assert_eq!(key_label(-1), None);
    }
}
