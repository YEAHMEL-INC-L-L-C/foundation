//! The live analyzer: the audio thread hands mono samples over a lock-free ring
//! buffer, and a background thread keeps the last few seconds. It re-reads tempo
//! and key about once a second, and the chord twice a second. While the host
//! plays, each chord and the loudness are filed under the bar they were heard in,
//! building a bar-by-bar map of the song. Results go out through atomics and a
//! mutex that only this thread and the GUI touch (never the audio thread).

use crate::analysis::{Analyzer, Chord, QUALITIES};
use crate::recorder::{Recorder, Take};
use nih_plug::prelude::AtomicF32;
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// How much audio each key and tempo reading looks at.
pub const WINDOW_SECONDS: f64 = 12.0;
/// No key or tempo reading until there's this much audio (tempo needs a few bars).
pub const MIN_SECONDS: f64 = 6.0;
/// How often key and tempo are re-read.
pub const UPDATE_SECONDS: f64 = 1.0;
/// Each chord reading looks at this much audio...
pub const CHORD_SECONDS: f64 = 2.0;
/// ...and is made this often.
pub const CHORD_UPDATE_SECONDS: f64 = 0.5;
/// Bars kept in the map (about 10 minutes at 100 BPM in 4/4).
const MAX_BARS: usize = 256;

const N_CHORDS: usize = 12 * 8;
/// Bands in the header visualizer.
pub const BANDS: usize = 32;
/// The visualizer updates about this often.
const SPECTRUM_SECONDS: f64 = 0.03;

/// One bar of the map: votes for each chord heard in it, its loudness, and the
/// chord the artist set for it, if any.
#[derive(Clone)]
pub struct Bar {
    votes: [f32; N_CHORDS],
    energy: f64,
    energy_n: u32,
    /// The artist's correction: Some(None) is a rest, Some(Some(c)) a chord.
    /// It wins over the votes, which keep being counted underneath.
    fixed: Option<Option<Chord>>,
}

impl Default for Bar {
    fn default() -> Self {
        Self { votes: [0.0; N_CHORDS], energy: 0.0, energy_n: 0, fixed: None }
    }
}

impl Bar {
    /// The chord for this bar: the artist's, else the one heard most.
    pub fn chord(&self) -> Option<Chord> {
        match self.fixed {
            Some(f) => f,
            None => self.heard(),
        }
    }
    /// The chord heard most in this bar, whatever the artist set.
    pub fn heard(&self) -> Option<Chord> {
        let (i, v) = self.votes.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        if *v > 0.0 {
            Chord::unpack(i as i32)
        } else {
            None
        }
    }
    /// Up to `n` chords heard in this bar, most heard first, with their share
    /// of the bar's readings (0..1).
    pub fn candidates(&self, n: usize) -> Vec<(Chord, f32)> {
        let total: f32 = self.votes.iter().sum();
        if total <= 0.0 {
            return vec![];
        }
        let mut v: Vec<(usize, f32)> = self.votes.iter().copied().enumerate().filter(|(_, x)| *x > 0.0).collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        v.into_iter().take(n).filter_map(|(i, x)| Chord::unpack(i as i32).map(|c| (c, x / total))).collect()
    }
    /// Whether the artist set this bar's chord.
    pub fn edited(&self) -> bool {
        self.fixed.is_some()
    }
    /// Mean RMS level heard in this bar.
    pub fn energy(&self) -> f64 {
        if self.energy_n > 0 {
            self.energy / self.energy_n as f64
        } else {
            0.0
        }
    }
}

/// A bar as the GUI and the MIDI export see it.
#[derive(Clone, Debug, PartialEq)]
pub struct BarInfo {
    /// 0 = the host's bar 1.
    pub index: i64,
    /// The artist's chord if set, else the one heard most.
    pub chord: Option<Chord>,
    pub energy: f64,
    /// The chord heard most, kept for showing next to a correction.
    pub heard: Option<Chord>,
    pub edited: bool,
}

/// What the GUI shows. Written by the audio thread (transport, level) and the
/// analysis thread (tempo, key, chord, bars); read by the GUI.
#[derive(Default)]
pub struct Readings {
    pub bpm: AtomicF32,
    /// Tonic 0-11, +12 for minor; -1 for no key yet.
    pub key: AtomicI32,
    pub key_confidence: AtomicF32,
    pub runner_up: AtomicI32,
    pub runner_up_confidence: AtomicF32,
    /// The key the artist chose (packed like `key`), or -1 to follow the
    /// reading. Shared with the plug-in's saved state, so it's kept with the
    /// project; playback restarts don't touch it.
    pub key_lock: Arc<AtomicI32>,
    /// The chord now (`Chord::pack`), -1 for none.
    pub chord: AtomicI32,
    /// Seconds of audio in the current window.
    pub heard_seconds: AtomicF32,
    pub host_bpm: AtomicF32,
    pub host_playing: AtomicBool,
    /// Host playhead in quarter notes (f64 bits); valid only while `pos_valid`.
    pub pos_beats: AtomicU64,
    pub pos_valid: AtomicBool,
    pub beats_per_bar: AtomicU32,
    pub level: AtomicF32,
    /// Set by the audio thread to drop what's been heard (playback restarted).
    pub clear: AtomicBool,
    /// Set by the GUI to empty the bar map.
    pub clear_bars: AtomicBool,
    /// Samples the analysis thread couldn't keep up with (should stay 0).
    pub dropped: AtomicU32,
    /// The visualizer: loudness per band, 0..1.
    pub spectrum: [AtomicF32; BANDS],
    /// Bar index (0 = the host's bar 1) -> what was heard in it.
    pub bars: Mutex<BTreeMap<i64, Bar>>,
    /// Set by the GUI to record the next play-through for feedback; cleared
    /// (by the GUI to stop early, or here) when the take ends.
    pub rec_armed: AtomicBool,
    /// Recording right now, and for how long.
    pub rec_active: AtomicBool,
    pub rec_seconds: AtomicF32,
    /// The last finished take.
    pub take: Mutex<Option<Take>>,
}

impl Readings {
    pub fn new() -> Self {
        let r = Self::default();
        r.key.store(-1, Ordering::Relaxed);
        r.runner_up.store(-1, Ordering::Relaxed);
        r.key_lock.store(-1, Ordering::Relaxed);
        r.chord.store(-1, Ordering::Relaxed);
        r.beats_per_bar.store(4, Ordering::Relaxed);
        r
    }

    pub fn set_pos(&self, beats: Option<f64>) {
        if let Some(b) = beats {
            self.pos_beats.store(b.to_bits(), Ordering::Relaxed);
        }
        self.pos_valid.store(beats.is_some(), Ordering::Relaxed);
    }

    /// The playhead in quarter notes, if the host reports it.
    pub fn pos(&self) -> Option<f64> {
        self.pos_valid.load(Ordering::Relaxed).then(|| f64::from_bits(self.pos_beats.load(Ordering::Relaxed)))
    }

    /// Files a chord reading and/or a loudness reading under a bar.
    pub fn add_to_bar(&self, bar: i64, chord: Option<Chord>, rms: Option<f64>) {
        if let Ok(mut bars) = self.bars.lock() {
            let b = bars.entry(bar).or_default();
            if let Some(c) = chord {
                b.votes[c.pack() as usize] += 1.0;
            }
            if let Some(e) = rms {
                b.energy += e;
                b.energy_n += 1;
            }
            while bars.len() > MAX_BARS {
                let first = *bars.keys().next().unwrap();
                bars.remove(&first);
            }
        }
    }

    /// The bar map, oldest first.
    pub fn bar_list(&self) -> Vec<BarInfo> {
        match self.bars.lock() {
            Ok(b) => b
                .iter()
                .map(|(i, bar)| BarInfo { index: *i, chord: bar.chord(), energy: bar.energy(), heard: bar.heard(), edited: bar.edited() })
                .collect(),
            Err(_) => vec![],
        }
    }

    /// The chords heard in one bar, most heard first, with their share.
    pub fn bar_candidates(&self, bar: i64, n: usize) -> Vec<(Chord, f32)> {
        self.bars.lock().ok().and_then(|b| b.get(&bar).map(|b| b.candidates(n))).unwrap_or_default()
    }

    /// Sets a bar's chord by hand: `Some(Some(c))` a chord, `Some(None)` a
    /// rest, `None` back to what was heard. Works on bars nothing was heard in.
    pub fn set_bar_chord(&self, bar: i64, fixed: Option<Option<Chord>>) {
        if let Ok(mut bars) = self.bars.lock() {
            match fixed {
                Some(_) => bars.entry(bar).or_default().fixed = fixed,
                None => {
                    if let Some(b) = bars.get_mut(&bar) {
                        b.fixed = None;
                    }
                }
            }
            while bars.len() > MAX_BARS {
                let first = *bars.keys().next().unwrap();
                bars.remove(&first);
            }
        }
    }

    /// The key to show and export: the artist's lock, else the reading.
    pub fn chosen_key(&self) -> i32 {
        let lock = self.key_lock.load(Ordering::Relaxed);
        if (0..24).contains(&lock) {
            lock
        } else {
            self.key.load(Ordering::Relaxed)
        }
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

/// The bar a moment `ago` seconds before the playhead fell in.
fn bar_at(out: &Readings, ago: f64) -> Option<i64> {
    let pos = out.pos()?;
    let bpm = out.host_bpm.load(Ordering::Relaxed) as f64;
    let bpb = out.beats_per_bar.load(Ordering::Relaxed).max(1) as f64;
    if !out.host_playing.load(Ordering::Relaxed) || bpm <= 0.0 {
        return None;
    }
    let beat = pos - ago * bpm / 60.0;
    (beat >= 0.0).then(|| (beat / bpb).floor() as i64)
}


fn run(mut rx: Consumer<f32>, sr: f64, out: Arc<Readings>, stop: Arc<AtomicBool>) {
    let cap = (sr * WINDOW_SECONDS) as usize;
    // A circular window of the most recent `cap` samples.
    let mut ring = vec![0.0f32; cap];
    let (mut write, mut filled, mut since, mut since_chord, mut since_spec) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut analyzer = Analyzer::new();
    let mut window = Vec::with_capacity(cap);
    let mut recorder = Recorder::new(sr);
    let mut fresh: Vec<f32> = Vec::with_capacity((sr * 4.0) as usize);
    // The last `len` samples, oldest first.
    let tail = |ring: &[f32], write: usize, len: usize, out: &mut Vec<f32>| {
        out.clear();
        let start = (write + cap - len) % cap;
        out.extend((0..len).map(|i| ring[(start + i) % cap]));
    };
    while !stop.load(Ordering::Relaxed) {
        if out.clear.swap(false, Ordering::Relaxed) {
            filled = 0;
            since = 0;
            since_chord = 0;
            out.key.store(-1, Ordering::Relaxed);
            out.runner_up.store(-1, Ordering::Relaxed);
            out.chord.store(-1, Ordering::Relaxed);
            out.bpm.store(0.0, Ordering::Relaxed);
        }
        if out.clear_bars.swap(false, Ordering::Relaxed) {
            if let Ok(mut b) = out.bars.lock() {
                b.clear();
            }
        }
        let n = rx.slots();
        fresh.clear();
        if let Ok(chunk) = rx.read_chunk(n) {
            for v in chunk {
                ring[write] = v;
                write = (write + 1) % cap;
                fresh.push(v);
            }
        }
        let armed = out.rec_armed.load(Ordering::Relaxed);
        if let Some(take) = recorder.feed(&fresh, armed, out.host_playing.load(Ordering::Relaxed)) {
            if let Ok(mut t) = out.take.lock() {
                *t = Some(take);
            }
            out.rec_armed.store(false, Ordering::Relaxed);
        }
        out.rec_active.store(recorder.active(), Ordering::Relaxed);
        out.rec_seconds.store(recorder.seconds() as f32, Ordering::Relaxed);
        filled = (filled + n).min(cap);
        since += n;
        since_chord += n;
        since_spec += n;
        out.heard_seconds.store((filled as f64 / sr) as f32, Ordering::Relaxed);
        let mut worked = false;

        if since_spec as f64 >= sr * SPECTRUM_SECONDS {
            since_spec = 0;
            tail(&ring, write, filled.min(4096), &mut window);
            for (a, v) in out.spectrum.iter().zip(analyzer.bands(&window, sr, BANDS)) {
                a.store(v, Ordering::Relaxed);
            }
        }

        let chord_len = (sr * CHORD_SECONDS) as usize;
        if filled >= chord_len && since_chord as f64 >= sr * CHORD_UPDATE_SECONDS {
            worked = true;
            // Loudness of what's new since the last chord reading.
            let fresh = since_chord.min(filled);
            tail(&ring, write, fresh, &mut window);
            let rms = (window.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / fresh.max(1) as f64).sqrt();
            if let Some(bar) = bar_at(&out, fresh as f64 / sr / 2.0) {
                out.add_to_bar(bar, None, Some(rms));
            }
            since_chord = 0;
            tail(&ring, write, chord_len, &mut window);
            let chord = if rms > 1e-4 { analyzer.chord(&window, sr) } else { None };
            out.chord.store(chord.map_or(-1, |c| c.pack()), Ordering::Relaxed);
            // The reading describes the middle of its window.
            if let (Some(c), Some(bar)) = (chord, bar_at(&out, CHORD_SECONDS / 2.0)) {
                out.add_to_bar(bar, Some(c), None);
            }
        }

        if filled as f64 >= sr * MIN_SECONDS && since as f64 >= sr * UPDATE_SECONDS {
            worked = true;
            since = 0;
            tail(&ring, write, filled, &mut window);
            if window.iter().any(|v| v.abs() > 1e-4) {
                out.bpm.store(analyzer.tempo(&window, sr) as f32, Ordering::Relaxed);
                match analyzer.key(&window, sr) {
                    Some(k) => {
                        out.key.store(k.tonic as i32 + if k.minor { 12 } else { 0 }, Ordering::Relaxed);
                        out.key_confidence.store(k.confidence as f32, Ordering::Relaxed);
                        let (t, m) = k.runner_up;
                        out.runner_up.store(t as i32 + if m { 12 } else { 0 }, Ordering::Relaxed);
                        out.runner_up_confidence.store(k.runner_up_confidence as f32, Ordering::Relaxed);
                    }
                    None => out.key.store(-1, Ordering::Relaxed),
                }
            }
        }
        if !worked {
            // Short naps keep the visualizer smooth; a reading's work is bigger.
            std::thread::sleep(Duration::from_millis(12));
        }
    }
}

/// "A minor" from a packed key (tonic + 12 for minor), or None for -1.
pub fn key_label(packed: i32) -> Option<String> {
    (0..24).contains(&packed).then(|| crate::analysis::label((packed % 12) as usize, packed >= 12))
}

/// "Am7" from a packed chord, or None.
pub fn chord_label(packed: i32) -> Option<String> {
    Chord::unpack(packed).map(|c| c.label())
}

const _: () = assert!(QUALITIES.len() <= 8, "Chord::pack fits 8 qualities per root");

#[cfg(test)]
mod tests {
    use super::*;
    use seeing_sounds_core::testing::groove;
    use std::time::Instant;

    #[test]
    fn reads_a_groove_streamed_in_blocks() {
        let sr = 48000.0;
        let bpm = 88.0;
        let r = Arc::new(Readings::new());
        r.host_bpm.store(bpm as f32, Ordering::Relaxed);
        r.host_playing.store(true, Ordering::Relaxed);
        let (live, mut tx) = LiveAnalyzer::start(sr, r.clone());
        // Like a host: 512-sample blocks with the playhead moving along, but
        // waiting for the thread to catch up every quarter second so the bar
        // positions stay close to true.
        let x = groove(9, true, bpm, 10.0, sr);
        for (k, block) in x.chunks(512).enumerate() {
            r.set_pos(Some((k * 512 + block.len()) as f64 / sr * bpm / 60.0));
            for &v in block {
                while tx.push(v).is_err() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            if k % 24 == 23 {
                while tx.slots() < tx.buffer().capacity() {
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
        assert_eq!(chord_label(r.chord.load(Ordering::Relaxed)).as_deref(), Some("Am"));
        // 10 s at 88 BPM is 3.7 bars of 4/4: bars 0-3 are mapped, all Am.
        let bars = r.bar_list();
        assert!(bars.iter().all(|b| (0..=3).contains(&b.index)), "{:?}", bars.iter().map(|b| b.index).collect::<Vec<_>>());
        assert!(bars.iter().filter_map(|b| b.chord).all(|c| c.label() == "Am"));
        assert!(bars.iter().filter(|b| b.chord.is_some()).count() >= 2);
        drop(live); // joins the thread
        assert_eq!(r.dropped.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn labels_unpack() {
        assert_eq!(key_label(9 + 12).as_deref(), Some("A minor"));
        assert_eq!(key_label(0).as_deref(), Some("C major"));
        assert_eq!(key_label(-1), None);
        assert_eq!(chord_label(Chord { root: 9, quality: 1 }.pack()).as_deref(), Some("Am"));
        assert_eq!(chord_label(-1), None);
    }

    #[test]
    fn bar_takes_the_most_heard_chord() {
        let mut b = Bar::default();
        assert_eq!(b.chord(), None);
        b.votes[Chord { root: 0, quality: 0 }.pack() as usize] += 1.0;
        b.votes[Chord { root: 7, quality: 4 }.pack() as usize] += 2.0;
        assert_eq!(b.chord().map(|c| c.label()).as_deref(), Some("G7"));
    }

    #[test]
    fn a_correction_wins_and_can_be_undone() {
        let r = Readings::new();
        let am = Chord { root: 9, quality: 1 };
        let f = Chord { root: 5, quality: 0 };
        r.add_to_bar(4, Some(am), Some(0.3));
        r.add_to_bar(4, Some(am), None);
        r.add_to_bar(4, Some(f), None);
        assert_eq!(r.bar_list()[0].chord, Some(am));
        // The artist hears F: it wins, and new readings don't overturn it.
        r.set_bar_chord(4, Some(Some(f)));
        r.add_to_bar(4, Some(am), None);
        let b = &r.bar_list()[0];
        assert_eq!((b.chord, b.heard, b.edited), (Some(f), Some(am), true));
        // A rest, then back to what was heard.
        r.set_bar_chord(4, Some(None));
        assert_eq!(r.bar_list()[0].chord, None);
        r.set_bar_chord(4, None);
        assert_eq!((r.bar_list()[0].chord, r.bar_list()[0].edited), (Some(am), false));
        // A chord set on a bar nothing was heard in.
        r.set_bar_chord(7, Some(Some(f)));
        assert_eq!(r.bar_list().iter().map(|b| (b.index, b.chord)).collect::<Vec<_>>(), vec![(4, Some(am)), (7, Some(f))]);
        // Undoing a bar that doesn't exist does nothing.
        r.set_bar_chord(99, None);
        assert_eq!(r.bar_list().len(), 2);
    }

    #[test]
    fn candidates_rank_by_share() {
        let mut b = Bar::default();
        assert!(b.candidates(3).is_empty());
        let am = Chord { root: 9, quality: 1 };
        let c = Chord { root: 0, quality: 0 };
        b.votes[am.pack() as usize] = 3.0;
        b.votes[c.pack() as usize] = 1.0;
        assert_eq!(b.candidates(3), vec![(am, 0.75), (c, 0.25)]);
        assert_eq!(b.candidates(1), vec![(am, 0.75)]);
    }

    #[test]
    fn the_lock_wins_over_the_reading() {
        let r = Readings::new();
        r.key.store(3 + 12, Ordering::Relaxed); // D# minor
        assert_eq!(r.chosen_key(), 15);
        r.key_lock.store(11, Ordering::Relaxed); // B major
        assert_eq!(r.chosen_key(), 11);
        r.key_lock.store(-1, Ordering::Relaxed);
        assert_eq!(r.chosen_key(), 15);
    }
}
