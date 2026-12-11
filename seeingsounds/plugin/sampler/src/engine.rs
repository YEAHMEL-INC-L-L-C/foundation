//! The sampler's sound: 16 pads, each a slice of a sample with its own play
//! mode, envelope, filter, tune, gain and pan, played by up to 32 voices.
//!
//! Everything here is plain Rust with no plug-in API in it, so the tests can
//! play notes and read the output sample by sample. `Engine::render` runs on
//! the audio thread: it never allocates, locks or frees sample memory (a voice
//! that holds the last reference to a sample hands it back through the
//! garbage queue instead of dropping it there).

use rtrb::Producer;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::sync::Arc;

pub const PADS: usize = 16;
pub const MACROS: usize = 8;
pub const VOICES: usize = 32;
/// In pads mode, MIDI notes 36 to 51 play pads 1 to 16 (the usual drum-pad
/// notes: C1 to D#2 in most DAWs, C3 to D#4 in FL Studio).
pub const FIRST_PAD_NOTE: u8 = 36;
/// In keys mode (and on the window's keyboard) MIDI 60 plays the slice at its
/// own pitch (C5 in FL Studio, C3 or C4 elsewhere).
pub const KEYS_ROOT: u8 = 60;
/// The longest sub-block rendered between parameter updates.
pub const MAX_BLOCK: usize = 64;
/// A choked or stolen voice fades out over this long instead of clicking.
const CHOKE_MS: f32 = 4.0;
/// Slices fade in and out over this long at their edges.
const EDGE_MS: f32 = 1.5;

/// Decoded audio, one Vec per channel (1 or 2), at the file's own rate.
pub struct SampleData {
    pub name: String,
    pub rate: f64,
    pub channels: Vec<Vec<f32>>,
    /// (min, max) of the channels' mix in each of `OVERVIEW_BINS` slices of the
    /// file, for drawing its waveform.
    pub overview: Vec<(f32, f32)>,
}

pub const OVERVIEW_BINS: usize = 2048;

impl SampleData {
    pub fn new(name: String, rate: f64, mut channels: Vec<Vec<f32>>) -> Self {
        channels.truncate(2);
        let frames = channels.first().map_or(0, |c| c.len());
        let mut overview = Vec::with_capacity(OVERVIEW_BINS);
        if frames > 0 {
            for b in 0..OVERVIEW_BINS {
                let a = b * frames / OVERVIEW_BINS;
                let z = ((b + 1) * frames / OVERVIEW_BINS).max(a + 1).min(frames);
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for i in a..z {
                    let v = channels.iter().map(|c| c[i]).sum::<f32>() / channels.len() as f32;
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                overview.push((lo, hi));
            }
        }
        Self { name, rate, channels, overview }
    }

    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, |c| c.len())
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.rate
    }

    /// The channels mixed to mono, for analysis.
    pub fn mono(&self) -> Vec<f32> {
        let n = self.channels.len().max(1) as f32;
        (0..self.frames()).map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() / n).collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlayMode {
    /// Plays the whole slice on any hit; note-offs are ignored.
    #[default]
    OneShot,
    /// Plays while the note is held, then releases.
    Gate,
    /// Loops the slice while the note is held, then releases.
    Loop,
}

impl PlayMode {
    pub const ALL: [PlayMode; 3] = [PlayMode::OneShot, PlayMode::Gate, PlayMode::Loop];
    pub fn label(self) -> &'static str {
        match self {
            PlayMode::OneShot => "One-shot",
            PlayMode::Gate => "Gate",
            PlayMode::Loop => "Loop",
        }
    }
}

/// One pad's sound settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadSettings {
    pub mode: PlayMode,
    pub gain_db: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// Semitones; the fraction is cents.
    pub tune: f32,
    pub attack_ms: f32,
    pub decay_ms: f32,
    /// 0 to 1.
    pub sustain: f32,
    pub release_ms: f32,
    /// Low-pass cutoff; 20 kHz and up is off.
    pub cutoff_hz: f32,
    /// 0 to 1.
    pub resonance: f32,
    pub reverse: bool,
}

impl Default for PadSettings {
    fn default() -> Self {
        Self {
            mode: PlayMode::OneShot,
            gain_db: 0.0,
            pan: 0.0,
            tune: 0.0,
            attack_ms: 0.0,
            decay_ms: 400.0,
            sustain: 1.0,
            release_ms: 120.0,
            cutoff_hz: 20000.0,
            resonance: 0.0,
            reverse: false,
        }
    }
}

/// A pad setting a macro knob can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PadParam {
    Gain,
    Pan,
    Tune,
    Attack,
    Decay,
    Sustain,
    Release,
    Cutoff,
    Resonance,
}

impl PadParam {
    pub const ALL: [PadParam; 9] = [
        PadParam::Gain,
        PadParam::Pan,
        PadParam::Tune,
        PadParam::Attack,
        PadParam::Decay,
        PadParam::Sustain,
        PadParam::Release,
        PadParam::Cutoff,
        PadParam::Resonance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PadParam::Gain => "Gain",
            PadParam::Pan => "Pan",
            PadParam::Tune => "Tune",
            PadParam::Attack => "Attack",
            PadParam::Decay => "Decay",
            PadParam::Sustain => "Sustain",
            PadParam::Release => "Release",
            PadParam::Cutoff => "Cutoff",
            PadParam::Resonance => "Resonance",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            PadParam::Gain => "dB",
            PadParam::Tune => "st",
            PadParam::Attack | PadParam::Decay | PadParam::Release => "ms",
            PadParam::Cutoff => "Hz",
            PadParam::Pan | PadParam::Sustain | PadParam::Resonance => "",
        }
    }

    /// The setting's allowed range.
    pub fn range(self) -> (f32, f32) {
        match self {
            PadParam::Gain => (-48.0, 12.0),
            PadParam::Pan => (-1.0, 1.0),
            PadParam::Tune => (-24.0, 24.0),
            PadParam::Attack => (0.0, 2000.0),
            PadParam::Decay => (1.0, 10000.0),
            PadParam::Sustain => (0.0, 1.0),
            PadParam::Release => (1.0, 10000.0),
            PadParam::Cutoff => (40.0, 20000.0),
            PadParam::Resonance => (0.0, 1.0),
        }
    }

    /// Macro depth for decay, release and cutoff is in octaves, so a knob
    /// sweeps them evenly by ear. (Attack starts at 0 ms, so it adds ms.)
    pub fn octaves(self) -> bool {
        matches!(self, PadParam::Decay | PadParam::Release | PadParam::Cutoff)
    }

    /// The deepest a macro can move this setting, either way.
    pub fn depth_limit(self) -> f32 {
        match self {
            PadParam::Gain => 48.0,
            PadParam::Pan => 2.0,
            PadParam::Tune => 24.0,
            PadParam::Attack => 2000.0,
            PadParam::Decay | PadParam::Release => 8.0,
            PadParam::Sustain | PadParam::Resonance => 1.0,
            PadParam::Cutoff => 10.0,
        }
    }

    pub fn depth_unit(self) -> &'static str {
        if self.octaves() {
            "oct"
        } else {
            self.unit()
        }
    }

    pub fn get(self, s: &PadSettings) -> f32 {
        match self {
            PadParam::Gain => s.gain_db,
            PadParam::Pan => s.pan,
            PadParam::Tune => s.tune,
            PadParam::Attack => s.attack_ms,
            PadParam::Decay => s.decay_ms,
            PadParam::Sustain => s.sustain,
            PadParam::Release => s.release_ms,
            PadParam::Cutoff => s.cutoff_hz,
            PadParam::Resonance => s.resonance,
        }
    }

    pub fn set(self, s: &mut PadSettings, v: f32) {
        let (lo, hi) = self.range();
        let v = if v.is_finite() { v.clamp(lo, hi) } else { lo };
        match self {
            PadParam::Gain => s.gain_db = v,
            PadParam::Pan => s.pan = v,
            PadParam::Tune => s.tune = v,
            PadParam::Attack => s.attack_ms = v,
            PadParam::Decay => s.decay_ms = v,
            PadParam::Sustain => s.sustain = v,
            PadParam::Release => s.release_ms = v,
            PadParam::Cutoff => s.cutoff_hz = v,
            PadParam::Resonance => s.resonance = v,
        }
    }
}

/// What one macro knob moves: a setting on one pad (or every pad), offset
/// from the pad's own value by up to `depth` at the knob's top. At zero the
/// knob does nothing, so pad settings still work under it. Depth is in the
/// setting's units (dB, semitones, ms, ...) except times after the attack
/// and the cutoff, which move in octaves (each octave doubles or halves).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroTarget {
    /// 0-based pad, or None for every pad.
    pub pad: Option<u8>,
    pub param: PadParam,
    pub depth: f32,
}

impl MacroTarget {
    /// Applies the knob at `m` (0 to 1) to the pad's settings.
    pub fn apply(&self, s: &mut PadSettings, m: f32) {
        let d = self.depth * m.clamp(0.0, 1.0);
        let base = self.param.get(s);
        let v = if self.param.octaves() { base * 2f32.powf(d) } else { base + d };
        self.param.set(s, v);
    }
}

/// One pad as the audio thread sees it.
#[derive(Clone, Default)]
pub struct PadRt {
    pub sample: Option<Arc<SampleData>>,
    /// The slice, in the sample's frames: start < end <= frames.
    pub start: usize,
    pub end: usize,
    pub settings: PadSettings,
}

/// Everything the audio thread needs to play: built on the GUI thread (or in
/// `initialize`) and handed over whole.
#[derive(Clone, Default)]
pub struct Kit {
    pub pads: [PadRt; PADS],
    pub macros: [Vec<MacroTarget>; MACROS],
    /// The pad keys mode plays.
    pub keys_pad: usize,
}

impl Kit {
    /// Pad settings with the macros applied, in order.
    pub fn effective(&self, macros: &[f32; MACROS], out: &mut [PadSettings; PADS]) {
        for (o, p) in out.iter_mut().zip(&self.pads) {
            *o = p.settings;
        }
        for (targets, &m) in self.macros.iter().zip(macros) {
            if m <= 0.0 {
                continue;
            }
            for t in targets {
                match t.pad {
                    Some(p) if (p as usize) < PADS => t.apply(&mut out[p as usize], m),
                    Some(_) => {}
                    None => out.iter_mut().for_each(|s| t.apply(s, m)),
                }
            }
        }
    }
}

/// Which pad a MIDI note plays, and how many semitones from its own pitch.
pub fn route(note: u8, keys_mode: bool, keys_pad: usize) -> Option<(usize, f32)> {
    if keys_mode {
        Some((keys_pad.min(PADS - 1), note as f32 - KEYS_ROOT as f32))
    } else if (FIRST_PAD_NOTE..FIRST_PAD_NOTE + PADS as u8).contains(&note) {
        Some(((note - FIRST_PAD_NOTE) as usize, 0.0))
    } else {
        None
    }
}

/// Memory the audio thread is done with, for another thread to free.
pub enum Garbage {
    Kit(Arc<Kit>),
    Sample(Arc<SampleData>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
    Done,
}

/// A linear attack, then exponential decay to the sustain level and
/// exponential release: each time is how long the curve takes to get within
/// 60 dB of where it's heading.
#[derive(Clone, Copy, Debug)]
pub struct Adsr {
    stage: Stage,
    pub level: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct AdsrRates {
    attack_step: f32,
    decay_coef: f32,
    sustain: f32,
    release_coef: f32,
}

/// The per-sample multiplier that takes a curve 60 dB down in `ms`.
fn coef_60db(ms: f32, sr: f32) -> f32 {
    let n = (ms.max(0.05) * 0.001 * sr).max(1.0);
    (-6.907_755 / n).exp()
}

impl AdsrRates {
    pub fn new(s: &PadSettings, sr: f32) -> Self {
        Self {
            attack_step: if s.attack_ms <= 0.0 { 1.0 } else { 1.0 / (s.attack_ms * 0.001 * sr).max(1.0) },
            decay_coef: coef_60db(s.decay_ms, sr),
            sustain: s.sustain.clamp(0.0, 1.0),
            release_coef: coef_60db(s.release_ms, sr),
        }
    }
}

impl Default for Adsr {
    fn default() -> Self {
        Self::new()
    }
}

impl Adsr {
    pub fn new() -> Self {
        Self { stage: Stage::Attack, level: 0.0 }
    }

    pub fn release(&mut self) {
        if self.stage != Stage::Done {
            self.stage = Stage::Release;
        }
    }

    pub fn done(&self) -> bool {
        self.stage == Stage::Done
    }

    pub fn releasing(&self) -> bool {
        matches!(self.stage, Stage::Release | Stage::Done)
    }

    pub fn next(&mut self, r: &AdsrRates) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += r.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = r.sustain + (self.level - r.sustain) * r.decay_coef;
                if (self.level - r.sustain).abs() < 1e-4 {
                    self.level = r.sustain;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => {
                // Follows the knob (or a macro) if sustain moves while held.
                self.level = r.sustain + (self.level - r.sustain) * 0.999;
            }
            Stage::Release => {
                self.level *= r.release_coef;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Done;
                }
            }
            Stage::Done => self.level = 0.0,
        }
        self.level
    }
}

/// A 2-pole low-pass (the trapezoidal state-variable filter), one state per channel.
#[derive(Clone, Copy, Default, Debug)]
struct Svf {
    ic1: [f32; 2],
    ic2: [f32; 2],
}

#[derive(Clone, Copy, Debug)]
struct SvfCoefs {
    a1: f32,
    a2: f32,
    a3: f32,
    on: bool,
}

impl SvfCoefs {
    fn new(cutoff: f32, resonance: f32, sr: f32) -> Self {
        if cutoff >= 19999.0 {
            return Self { a1: 0.0, a2: 0.0, a3: 0.0, on: false };
        }
        let fc = cutoff.clamp(20.0, 0.45 * sr);
        let g = (PI * fc / sr).tan();
        // Q from 0.5 (no resonance) to 8.
        let k = 2.0 * (1.0 - resonance.clamp(0.0, 1.0)) + 0.125 * resonance.clamp(0.0, 1.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Self { a1, a2, a3: g * a2, on: true }
    }
}

impl Svf {
    #[inline]
    fn tick(&mut self, c: &SvfCoefs, ch: usize, x: f32) -> f32 {
        let v3 = x - self.ic2[ch];
        let v1 = c.a1 * self.ic1[ch] + c.a2 * v3;
        let v2 = self.ic2[ch] + c.a2 * self.ic1[ch] + c.a3 * v3;
        self.ic1[ch] = 2.0 * v1 - self.ic1[ch];
        self.ic2[ch] = 2.0 * v2 - self.ic2[ch];
        v2
    }
}

/// 4-point Hermite interpolation of `c` at fractional index `x`, clamped to `lo..hi`.
#[inline]
fn hermite(c: &[f32], x: f64, lo: usize, hi: usize) -> f32 {
    let i = x.floor() as isize;
    let t = (x - i as f64) as f32;
    let at = |k: isize| c[(k.clamp(lo as isize, hi as isize - 1)) as usize];
    let (y0, y1, y2, y3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + y1
}

/// Where a note came from, so note-offs find their voice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoteId {
    pub note: u8,
    pub channel: u8,
    pub voice_id: Option<i32>,
}

/// Notes from the window (pad clicks, the keyboard) use this channel, so they
/// never release a note the host is holding.
pub const UI_CHANNEL: u8 = 16;

#[derive(Default)]
struct Voice {
    active: bool,
    pad: usize,
    /// Played as keys (chromatic) rather than as a pad.
    keys: bool,
    id: Option<NoteId>,
    held: bool,
    sample: Option<Arc<SampleData>>,
    start: usize,
    end: usize,
    /// Frames played into the slice, in the playing direction.
    pos: f64,
    semis: f32,
    velocity: f32,
    env: Adsr,
    filter: Svf,
    gain: [f32; 2],
    /// 1, or falling to 0 when choked.
    fade: f32,
    fade_step: f32,
    /// Samples rendered since the note started.
    played: u32,
    age: u64,
}

pub struct Engine {
    kit: Arc<Kit>,
    voices: Vec<Voice>,
    sr: f32,
    eff: [PadSettings; PADS],
    /// The macro knobs at the last render.
    macros: [f32; MACROS],
    age: u64,
    garbage: Option<Producer<Garbage>>,
}

impl Engine {
    pub fn new(sr: f32) -> Self {
        Self {
            kit: Arc::new(Kit::default()),
            voices: (0..VOICES).map(|_| Voice::default()).collect(),
            sr,
            eff: [PadSettings::default(); PADS],
            macros: [0.0; MACROS],
            age: 0,
            garbage: None,
        }
    }

    /// Where finished kits and samples go to be freed off the audio thread.
    pub fn set_garbage(&mut self, tx: Producer<Garbage>) {
        self.garbage = Some(tx);
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sr = sr;
    }

    pub fn kit(&self) -> &Kit {
        &self.kit
    }

    fn retire(&mut self, g: Garbage) {
        let last = match &g {
            Garbage::Kit(k) => Arc::strong_count(k) == 1,
            Garbage::Sample(s) => Arc::strong_count(s) == 1,
        };
        if last {
            if let Some(tx) = self.garbage.as_mut() {
                // If nobody has emptied the queue, dropping here is the fallback.
                let _ = tx.push(g);
            }
        }
    }

    /// Swaps in a new kit. Playing voices keep their own sample and slice.
    pub fn set_kit(&mut self, kit: Arc<Kit>) {
        let old = std::mem::replace(&mut self.kit, kit);
        self.kit.effective(&self.macros, &mut self.eff);
        self.retire(Garbage::Kit(old));
    }

    /// Pads (bit n = pad n) with a voice sounding.
    pub fn active_pads(&self) -> u32 {
        self.voices.iter().filter(|v| v.active).fold(0, |m, v| m | 1 << v.pad)
    }

    /// The newest sounding voice on a pad: frames from the sample's start.
    pub fn playhead(&self, pad: usize) -> Option<usize> {
        let v = self.voices.iter().filter(|v| v.active && v.pad == pad).max_by_key(|v| v.age)?;
        let p = v.pos as usize;
        let reverse = self.kit.pads[pad].settings.reverse;
        Some(if reverse { v.end.saturating_sub(p + 1) } else { v.start + p })
    }

    pub fn voices_sounding(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    fn choke(v: &mut Voice, sr: f32) {
        if v.active && v.fade_step == 0.0 {
            v.fade_step = 1.0 / (CHOKE_MS * 0.001 * sr).max(1.0);
        }
    }

    /// Starts a voice on `pad`, `semis` from its pitch. `keys` voices are
    /// polyphonic; a pad hit cuts the pad's previous hit, like a drum machine.
    pub fn note_on(&mut self, pad: usize, semis: f32, keys: bool, velocity: f32, id: NoteId) {
        if pad >= PADS {
            return;
        }
        let p = &self.kit.pads[pad];
        let Some(sample) = p.sample.clone() else { return };
        let (start, end) = (p.start.min(sample.frames()), p.end.min(sample.frames()));
        if end <= start {
            return;
        }
        let sr = self.sr;
        for v in self.voices.iter_mut().filter(|v| v.active && v.pad == pad) {
            let same_note = v.id.is_some_and(|o| o.note == id.note && o.channel == id.channel);
            if (!keys && !v.keys) || (keys && v.keys && same_note) {
                Self::choke(v, sr);
            }
        }
        let slot = match self.voices.iter().position(|v| !v.active) {
            Some(i) => i,
            None => {
                // Steal the oldest, releasing voices first.
                let i = (0..VOICES)
                    .min_by_key(|&i| (!self.voices[i].env.releasing(), self.voices[i].age))
                    .unwrap_or(0);
                self.end_voice(i);
                i
            }
        };
        self.age += 1;
        let v = &mut self.voices[slot];
        *v = Voice {
            active: true,
            pad,
            keys,
            id: Some(id),
            held: true,
            sample: Some(sample),
            start,
            end,
            pos: 0.0,
            semis,
            velocity: velocity.clamp(0.0, 1.0),
            env: Adsr::new(),
            filter: Svf::default(),
            gain: [0.0; 2],
            fade: 1.0,
            fade_step: 0.0,
            played: 0,
            age: self.age,
        };
        // The first block's gain starts where it should be, not from 0.
        let s = &self.eff[pad];
        v.gain = Self::target_gain(s, v.velocity);
    }

    pub fn note_off(&mut self, id: NoteId) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.held) {
            let Some(o) = v.id else { continue };
            let hit = match (id.voice_id, o.voice_id) {
                (Some(a), Some(b)) => a == b,
                _ => o.note == id.note && o.channel == id.channel,
            };
            if hit {
                v.held = false;
                let mode = self.kit.pads[v.pad].settings.mode;
                if mode != PlayMode::OneShot || v.keys {
                    v.env.release();
                }
            }
        }
    }

    /// Stops a note at once (a host choke, or the transport stopping).
    pub fn choke_note(&mut self, id: NoteId) {
        let sr = self.sr;
        for v in self.voices.iter_mut().filter(|v| v.active) {
            if v.id.is_some_and(|o| o.note == id.note && o.channel == id.channel) {
                Self::choke(v, sr);
            }
        }
    }

    pub fn stop_all(&mut self) {
        for i in 0..VOICES {
            if self.voices[i].active {
                self.end_voice(i);
            }
        }
    }

    fn end_voice(&mut self, i: usize) {
        let v = &mut self.voices[i];
        v.active = false;
        if let Some(s) = v.sample.take() {
            self.retire(Garbage::Sample(s));
        }
    }

    fn target_gain(s: &PadSettings, velocity: f32) -> [f32; 2] {
        let g = 10f32.powf(s.gain_db / 20.0) * velocity;
        let pan = s.pan.clamp(-1.0, 1.0);
        [g * (1.0 - pan).min(1.0), g * (1.0 + pan).min(1.0)]
    }

    /// Adds the voices into `left` and `right` (same length, at most
    /// `MAX_BLOCK`), with the macro knobs at `macros`.
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32], macros: &[f32; MACROS]) {
        let n = left.len().min(right.len());
        if n == 0 {
            return;
        }
        self.macros = *macros;
        self.kit.effective(macros, &mut self.eff);
        let sr = self.sr;
        let edge = (EDGE_MS * 0.001 * sr).max(1.0);
        for i in 0..VOICES {
            if !self.voices[i].active {
                continue;
            }
            let s = self.eff[self.voices[i].pad];
            let rates = AdsrRates::new(&s, sr);
            let filt = SvfCoefs::new(s.cutoff_hz, s.resonance, sr);
            let v = &mut self.voices[i];
            let Some(sample) = v.sample.as_ref() else {
                v.active = false;
                continue;
            };
            let target = Self::target_gain(&s, v.velocity);
            let step = [(target[0] - v.gain[0]) / n as f32, (target[1] - v.gain[1]) / n as f32];
            let rate = sample.rate / sr as f64 * 2f64.powf((s.tune + v.semis) as f64 / 12.0);
            let len = (v.end - v.start) as f64;
            let looping = s.mode == PlayMode::Loop && v.held;
            let stereo = sample.channels.len() > 1;
            let frames = sample.frames();
            let mut finished = false;
            for k in 0..n {
                if v.pos >= len {
                    if looping {
                        v.pos %= len;
                    } else {
                        finished = true;
                        break;
                    }
                }
                let idx = if s.reverse { v.end as f64 - 1.0 - v.pos } else { v.start as f64 + v.pos };
                let env = v.env.next(&rates);
                if v.env.done() {
                    finished = true;
                    break;
                }
                // Short fades at the slice's edges, so a cut mid-sound doesn't click.
                let mut g = env * v.fade * ((v.played + 1) as f32 / edge).min(1.0);
                if !looping {
                    g *= (((len - v.pos) / rate) as f32 / edge).min(1.0);
                }
                v.played = v.played.saturating_add(1);
                v.gain[0] += step[0];
                v.gain[1] += step[1];
                let mut l = hermite(&sample.channels[0], idx, 0, frames);
                let mut r = if stereo { hermite(&sample.channels[1], idx, 0, frames) } else { l };
                if filt.on {
                    l = v.filter.tick(&filt, 0, l);
                    r = if stereo { v.filter.tick(&filt, 1, r) } else { l };
                }
                left[k] += l * g * v.gain[0];
                right[k] += r * g * v.gain[1];
                v.pos += rate;
                if v.fade_step > 0.0 {
                    v.fade -= v.fade_step;
                    if v.fade <= 0.0 {
                        finished = true;
                        break;
                    }
                }
            }
            v.gain = target;
            if finished {
                self.end_voice(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48000.0;

    fn tone(hz: f32, seconds: f32, rate: f64) -> Arc<SampleData> {
        let n = (seconds as f64 * rate) as usize;
        let x = (0..n).map(|i| (2.0 * PI * hz * i as f32 / rate as f32).sin() * 0.5).collect();
        Arc::new(SampleData::new("tone".into(), rate, vec![x]))
    }

    fn kit_with(sample: Arc<SampleData>, settings: PadSettings) -> Arc<Kit> {
        let mut kit = Kit::default();
        let frames = sample.frames();
        kit.pads[0] = PadRt { sample: Some(sample), start: 0, end: frames, settings };
        Arc::new(kit)
    }

    fn play(e: &mut Engine, samples: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; samples], vec![0.0; samples]);
        for (a, b) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
            e.render(a, b, &[0.0; MACROS]);
        }
        (l, r)
    }

    fn id(note: u8) -> NoteId {
        NoteId { note, channel: 0, voice_id: None }
    }

    /// A sine's frequency from its rising zero crossings (interpolated).
    fn pitch(x: &[f32], sr: f32) -> f32 {
        let t: Vec<f32> = (1..x.len())
            .filter(|&i| x[i - 1] <= 0.0 && x[i] > 0.0)
            .map(|i| i as f32 - 1.0 + -x[i - 1] / (x[i] - x[i - 1]))
            .collect();
        (t.len() - 1) as f32 * sr / (t[t.len() - 1] - t[0])
    }

    #[test]
    fn routes_pads_and_keys() {
        assert_eq!(route(36, false, 3), Some((0, 0.0)));
        assert_eq!(route(51, false, 3), Some((15, 0.0)));
        assert_eq!(route(52, false, 3), None);
        assert_eq!(route(35, false, 3), None);
        assert_eq!(route(60, true, 3), Some((3, 0.0)));
        assert_eq!(route(67, true, 3), Some((3, 7.0)));
        assert_eq!(route(48, true, 20), Some((15, -12.0)));
    }

    #[test]
    fn one_shot_plays_the_whole_slice_and_stops() {
        let mut e = Engine::new(SR);
        e.set_kit(kit_with(tone(440.0, 0.1, 48000.0), PadSettings::default()));
        e.note_on(0, 0.0, false, 1.0, id(36));
        e.note_off(id(36));
        let (l, _) = play(&mut e, 9600);
        // Still sounding after the note-off, silent after 0.1 s.
        assert!(l[1000..4000].iter().any(|v| v.abs() > 0.4));
        assert!(l[4900..].iter().all(|v| *v == 0.0));
        assert_eq!(e.voices_sounding(), 0);
    }

    #[test]
    fn keys_follow_equal_temperament_and_resample() {
        // A 44.1 kHz sample played at 48 kHz keeps its pitch, and +12 doubles it.
        for (semis, want) in [(0.0, 440.0), (12.0, 880.0), (-12.0, 220.0), (7.0, 659.26)] {
            let mut e = Engine::new(SR);
            e.set_kit(kit_with(tone(440.0, 2.0, 44100.0), PadSettings::default()));
            e.note_on(0, semis, true, 1.0, id(60));
            let (l, _) = play(&mut e, 24000);
            let got = pitch(&l[2400..], SR);
            assert!((got - want).abs() / want < 0.01, "{semis} st: {got} Hz, want {want}");
        }
    }

    #[test]
    fn gate_releases_and_loop_repeats_while_held() {
        let gate = PadSettings { mode: PlayMode::Gate, release_ms: 10.0, ..Default::default() };
        let mut e = Engine::new(SR);
        e.set_kit(kit_with(tone(220.0, 1.0, 48000.0), gate));
        e.note_on(0, 0.0, false, 1.0, id(36));
        play(&mut e, 4800);
        e.note_off(id(36));
        let (l, _) = play(&mut e, 4800);
        // 10 ms to -60 dB, and the voice ends below -80 dB.
        assert!(l[960..].iter().all(|v| v.abs() < 1e-3));
        assert_eq!(e.voices_sounding(), 0);

        let looped = PadSettings { mode: PlayMode::Loop, ..Default::default() };
        let mut e = Engine::new(SR);
        e.set_kit(kit_with(tone(220.0, 0.05, 48000.0), looped));
        e.note_on(0, 0.0, false, 1.0, id(36));
        let (l, _) = play(&mut e, 48000);
        // A 50 ms slice still sounding a second later.
        assert!(l[46000..].iter().any(|v| v.abs() > 0.4));
        e.note_off(id(36));
        play(&mut e, 48000);
        assert_eq!(e.voices_sounding(), 0);
    }

    #[test]
    fn a_pad_hit_cuts_the_last_one_but_keys_stack() {
        let mut e = Engine::new(SR);
        e.set_kit(kit_with(tone(220.0, 1.0, 48000.0), PadSettings::default()));
        e.note_on(0, 0.0, false, 1.0, id(36));
        play(&mut e, 256);
        e.note_on(0, 0.0, false, 1.0, id(36));
        play(&mut e, 512);
        assert_eq!(e.voices_sounding(), 1);
        e.stop_all();
        for note in [60, 64, 67] {
            e.note_on(0, (note - 60) as f32, true, 1.0, id(note));
        }
        play(&mut e, 256);
        assert_eq!(e.voices_sounding(), 3);
    }

    #[test]
    fn attack_ramps_and_sustain_holds() {
        let s = PadSettings { mode: PlayMode::Gate, attack_ms: 10.0, decay_ms: 50.0, sustain: 0.25, ..Default::default() };
        let r = AdsrRates::new(&s, SR);
        let mut a = Adsr::new();
        let lv: Vec<f32> = (0..9600).map(|_| a.next(&r)).collect();
        assert!((lv[239] - 0.5).abs() < 0.01, "half way through the attack: {}", lv[239]);
        assert!((lv[479] - 1.0).abs() < 0.01);
        // 50 ms after the peak the decay is within 60 dB of the sustain level.
        assert!((lv[480 + 2400] - 0.25).abs() < 0.75 * 0.001 + 1e-4);
        assert!((lv[9599] - 0.25).abs() < 1e-3);
    }

    #[test]
    fn filter_darkens_and_macros_sweep_it() {
        // White-ish noise through the pad, with macro 1 sweeping cutoff down 6.64 octaves (20 kHz -> 200 Hz).
        let mut seed = 1u32;
        let noise: Vec<f32> = (0..48000)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect();
        let sample = Arc::new(SampleData::new("noise".into(), 48000.0, vec![noise]));
        let mut kit = (*kit_with(sample, PadSettings::default())).clone();
        kit.macros[0] = vec![MacroTarget { pad: None, param: PadParam::Cutoff, depth: -100f32.log2() }];
        let kit = Arc::new(kit);
        let energy_of_change = |m: f32| {
            let mut e = Engine::new(SR);
            e.set_kit(kit.clone());
            e.note_on(0, 0.0, false, 1.0, id(36));
            let (mut l, mut r) = (vec![0.0; 9600], vec![0.0; 9600]);
            for (a, b) in l.chunks_mut(MAX_BLOCK).zip(r.chunks_mut(MAX_BLOCK)) {
                e.render(a, b, &[m, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
            }
            // High frequencies show up as sample-to-sample change.
            l.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>()
        };
        let open = energy_of_change(0.0);
        let closed = energy_of_change(1.0);
        assert!(closed < open * 0.01, "closed {closed} vs open {open}");
        let t = MacroTarget { pad: None, param: PadParam::Cutoff, depth: -100f32.log2() };
        let mut s = PadSettings::default();
        t.apply(&mut s, 0.5);
        assert!((s.cutoff_hz - 2000.0).abs() < 1.0, "halfway in octaves: {}", s.cutoff_hz);
    }

    #[test]
    fn macros_target_one_pad_or_all() {
        let mut kit = Kit::default();
        kit.macros[2] = vec![
            MacroTarget { pad: None, param: PadParam::Gain, depth: -12.0 },
            MacroTarget { pad: Some(4), param: PadParam::Tune, depth: -12.0 },
        ];
        kit.pads[4].settings.tune = 5.0;
        let mut eff = [PadSettings::default(); PADS];
        let mut m = [0.0; MACROS];
        // At zero the pads keep their own settings.
        kit.effective(&m, &mut eff);
        assert_eq!(eff[4].tune, 5.0);
        m[2] = 0.5;
        kit.effective(&m, &mut eff);
        assert!(eff.iter().all(|s| s.gain_db == -6.0));
        assert_eq!(eff[4].tune, -1.0);
        assert_eq!(eff[5].tune, 0.0);
        // Out-of-range values are clamped to the setting's range.
        PadParam::Sustain.set(&mut eff[0], 3.0);
        assert_eq!(eff[0].sustain, 1.0);
    }

    #[test]
    fn reverse_plays_the_slice_backwards() {
        let ramp: Vec<f32> = (0..4800).map(|i| i as f32 / 4800.0).collect();
        let sample = Arc::new(SampleData::new("ramp".into(), 48000.0, vec![ramp]));
        let mut e = Engine::new(SR);
        e.set_kit(kit_with(sample, PadSettings { reverse: true, ..Default::default() }));
        e.note_on(0, 0.0, false, 1.0, id(36));
        let (l, _) = play(&mut e, 4800);
        assert!(l[200] > 0.9 && l[4000] < 0.2);
    }

    #[test]
    fn swapping_kits_keeps_playing_voices_and_frees_off_thread() {
        let (tx, mut rx) = rtrb::RingBuffer::new(8);
        let mut e = Engine::new(SR);
        e.set_garbage(tx);
        e.set_kit(kit_with(tone(220.0, 0.5, 48000.0), PadSettings::default()));
        // The engine's empty starting kit.
        assert!(matches!(rx.pop(), Ok(Garbage::Kit(_))));
        e.note_on(0, 0.0, false, 1.0, id(36));
        play(&mut e, 512);
        // A new kit without the sample: the voice keeps the old one.
        e.set_kit(Arc::new(Kit::default()));
        assert!(matches!(rx.pop(), Ok(Garbage::Kit(_))));
        let (l, _) = play(&mut e, 4800);
        assert!(l.iter().any(|v| v.abs() > 0.4));
        play(&mut e, 48000);
        // The voice held the last reference to the sample, so it was handed back.
        assert!(matches!(rx.pop(), Ok(Garbage::Sample(_))));
    }

    #[test]
    fn pan_and_gain() {
        let mut e = Engine::new(SR);
        e.set_kit(kit_with(tone(220.0, 0.5, 48000.0), PadSettings { pan: 1.0, gain_db: -6.0206, ..Default::default() }));
        e.note_on(0, 0.0, false, 1.0, id(36));
        let (l, r) = play(&mut e, 4800);
        assert!(l.iter().all(|v| *v == 0.0));
        let peak = r[480..].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.25).abs() < 0.01, "peak {peak}");
    }
}
