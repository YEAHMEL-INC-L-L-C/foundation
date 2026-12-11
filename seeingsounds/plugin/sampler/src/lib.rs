//! Seeing Sounds Sampler: an instrument with 16 pads and chromatic keys.
//! Load your own WAVs, chop them where the Seeing Sounds engine hears the
//! hits, tag them with key and tempo, shape each pad, and save the lot (with
//! its look) as a pack you can share.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

pub mod audio_file;
pub mod chop;
pub mod editor;
pub mod engine;
pub mod kit;
pub mod picker;
pub mod skin;

use engine::{route, Engine, Garbage, Kit, NoteId, SampleData, MACROS, MAX_BLOCK, PADS, UI_CHANNEL};
use kit::KitSpec;

/// A note from the window: a pad click (`keys` false) or the keyboard.
#[derive(Clone, Copy, Debug)]
pub struct UiNote {
    pub on: bool,
    pub pad: u8,
    pub keys: bool,
    /// MIDI note for keys (60 = the pad's own pitch).
    pub note: u8,
}

/// Pad clicks use their own channel so they never release keyboard notes.
const UI_PAD_CHANNEL: u8 = UI_CHANNEL + 1;

/// What the window and the audio thread share.
pub struct Shared {
    /// The kit as saved with the project (the same Mutex the params persist).
    pub kit: Arc<Mutex<KitSpec>>,
    samples: Mutex<HashMap<String, Arc<SampleData>>>,
    /// Sources whose files couldn't be read at the last publish.
    missing: Mutex<Vec<String>>,
    kit_tx: Mutex<Producer<Arc<Kit>>>,
    garbage_rx: Mutex<Consumer<Garbage>>,
    notes_tx: Mutex<Producer<UiNote>>,
    /// Pads sounding (bit n = pad n).
    pub active: AtomicU32,
    /// Each pad's newest voice position in its sample (u32::MAX = silent).
    pub playheads: [AtomicU32; PADS],
}

impl Shared {
    /// A sample by path: from memory, or read from disk.
    pub fn sample(&self, path: &str) -> Result<Arc<SampleData>, String> {
        if let Some(s) = self.samples.lock().unwrap().get(path) {
            return Ok(s.clone());
        }
        let s = Arc::new(audio_file::load(std::path::Path::new(path))?);
        self.samples.lock().unwrap().insert(path.to_string(), s.clone());
        Ok(s)
    }

    /// Builds the audio kit from the saved kit and sends it to the audio
    /// thread. Reads any samples not in memory yet; forgets ones no pad uses.
    pub fn publish(&self) {
        let kit = self.build();
        self.collect_garbage();
        let _ = self.kit_tx.lock().unwrap().push(Arc::new(kit));
    }

    fn build(&self) -> Kit {
        let spec = self.kit.lock().unwrap().clone();
        let mut missing = vec![];
        for s in &spec.sources {
            if let Err(e) = self.sample(&s.path) {
                missing.push(e);
            }
        }
        *self.missing.lock().unwrap() = missing;
        let mut samples = self.samples.lock().unwrap();
        samples.retain(|path, _| spec.sources.iter().any(|s| &s.path == path));
        spec.build(&samples)
    }

    pub fn missing(&self) -> Vec<String> {
        self.missing.lock().unwrap().clone()
    }

    /// Frees kits and samples the audio thread has finished with.
    pub fn collect_garbage(&self) {
        let mut rx = self.garbage_rx.lock().unwrap();
        while rx.pop().is_ok() {}
    }

    pub fn play(&self, n: UiNote) {
        let _ = self.notes_tx.lock().unwrap().push(n);
    }
}

pub struct Sampler {
    params: Arc<SamplerParams>,
    shared: Arc<Shared>,
    engine: Engine,
    kit_rx: Consumer<Arc<Kit>>,
    notes_rx: Consumer<UiNote>,
    left: [f32; MAX_BLOCK],
    right: [f32; MAX_BLOCK],
}

#[derive(Params)]
pub struct SamplerParams {
    /// Window size, saved with the project.
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,
    /// The kit: samples (by path), slices, pad settings, macros and skin.
    #[persist = "kit"]
    pub kit: Arc<Mutex<KitSpec>>,
    #[id = "gain"]
    pub gain: FloatParam,
    /// Off: notes 36-51 play the pads. On: every note plays the keys pad chromatically.
    #[id = "keys"]
    pub keys: BoolParam,
    /// The pack's eight macro knobs (IDs macro_1 to macro_8).
    #[nested(array, group = "Macros")]
    pub macros: [MacroParam; MACROS],
}

#[derive(Params)]
pub struct MacroParam {
    #[id = "macro"]
    pub value: FloatParam,
}

impl MacroParam {
    fn new(i: usize) -> Self {
        Self {
            value: FloatParam::new(format!("Macro {}", i + 1), 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_unit(" %")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
        }
    }
}

impl Default for SamplerParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(editor::DEFAULT_SIZE.0, editor::DEFAULT_SIZE.1),
            kit: Arc::new(Mutex::new(KitSpec::default())),
            gain: FloatParam::new(
                "Gain",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-36.0),
                    max: util::db_to_gain(12.0),
                    factor: FloatRange::gain_skew_factor(-36.0, 12.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(30.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(1))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            keys: BoolParam::new("Keys mode", false),
            macros: std::array::from_fn(MacroParam::new),
        }
    }
}

impl Default for Sampler {
    fn default() -> Self {
        let params = Arc::new(SamplerParams::default());
        let (kit_tx, kit_rx) = RingBuffer::new(64);
        let (garbage_tx, garbage_rx) = RingBuffer::new(256);
        let (notes_tx, notes_rx) = RingBuffer::new(256);
        let shared = Arc::new(Shared {
            kit: params.kit.clone(),
            samples: Mutex::new(HashMap::new()),
            missing: Mutex::new(vec![]),
            kit_tx: Mutex::new(kit_tx),
            garbage_rx: Mutex::new(garbage_rx),
            notes_tx: Mutex::new(notes_tx),
            active: AtomicU32::new(0),
            playheads: std::array::from_fn(|_| AtomicU32::new(u32::MAX)),
        });
        let mut engine = Engine::new(44100.0);
        engine.set_garbage(garbage_tx);
        Self { params, shared, engine, kit_rx, notes_rx, left: [0.0; MAX_BLOCK], right: [0.0; MAX_BLOCK] }
    }
}

impl Sampler {
    /// The parameters and the shared state, for the preview example.
    pub fn parts(&self) -> (Arc<SamplerParams>, Arc<Shared>) {
        (self.params.clone(), self.shared.clone())
    }

    fn handle(&mut self, event: NoteEvent<()>) {
        match event {
            NoteEvent::NoteOn { voice_id, channel, note, velocity, .. } => {
                let keys = self.params.keys.value();
                let id = NoteId { note, channel, voice_id };
                if velocity <= 0.0 {
                    self.engine.note_off(id);
                } else if let Some((pad, semis)) = route(note, keys, self.engine.kit().keys_pad) {
                    self.engine.note_on(pad, semis, keys, velocity, id);
                }
            }
            NoteEvent::NoteOff { voice_id, channel, note, .. } => self.engine.note_off(NoteId { note, channel, voice_id }),
            NoteEvent::Choke { voice_id, channel, note, .. } => self.engine.choke_note(NoteId { note, channel, voice_id }),
            _ => {}
        }
    }

    fn ui_note(&mut self, n: UiNote) {
        let id = if n.keys {
            NoteId { note: n.note, channel: UI_CHANNEL, voice_id: None }
        } else {
            NoteId { note: n.pad, channel: UI_PAD_CHANNEL, voice_id: None }
        };
        if n.on {
            let semis = if n.keys { n.note as f32 - engine::KEYS_ROOT as f32 } else { 0.0 };
            self.engine.note_on(n.pad as usize, semis, n.keys, 0.85, id);
        } else {
            self.engine.note_off(id);
        }
    }
}

impl Plugin for Sampler {
    const NAME: &'static str = "Seeing Sounds Sampler";
    const VENDOR: &'static str = "YEAHMEL INC LLC";
    const URL: &'static str = "https://app.yeahmel.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];
    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.shared.clone())
    }

    fn initialize(&mut self, _layout: &AudioIOLayout, buffer_config: &BufferConfig, _context: &mut impl InitContext<Self>) -> bool {
        self.engine.set_sample_rate(buffer_config.sample_rate);
        // Called again after the host restores a project: rebuild from the
        // saved kit (reading its samples) and drop any kit still queued.
        self.shared.kit.lock().unwrap().normalize();
        let kit = Arc::new(self.shared.build());
        while self.kit_rx.pop().is_ok() {}
        self.engine.set_kit(kit);
        self.engine.stop_all();
        self.shared.collect_garbage();
        true
    }

    fn reset(&mut self) {
        self.engine.stop_all();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        while let Ok(kit) = self.kit_rx.pop() {
            self.engine.set_kit(kit);
        }
        while let Ok(n) = self.notes_rx.pop() {
            self.ui_note(n);
        }
        let n = buffer.samples();
        let out = buffer.as_slice();
        let mut next = context.next_event();
        let mut pos = 0;
        while pos < n {
            while let Some(ev) = next {
                if ev.timing() as usize > pos {
                    break;
                }
                self.handle(ev);
                next = context.next_event();
            }
            let until = next.map_or(n, |e| (e.timing() as usize).min(n));
            let end = until.min(pos + MAX_BLOCK).max(pos + 1);
            let len = end - pos;
            let mut macros = [0.0; MACROS];
            for (m, p) in macros.iter_mut().zip(&self.params.macros) {
                *m = p.value.smoothed.next_step(len as u32);
            }
            let (l, r) = (&mut self.left[..len], &mut self.right[..len]);
            l.fill(0.0);
            r.fill(0.0);
            self.engine.render(l, r, &macros);
            for i in 0..len {
                let g = self.params.gain.smoothed.next();
                out[0][pos + i] = l[i] * g;
                if out.len() > 1 {
                    out[1][pos + i] = r[i] * g;
                }
            }
            pos = end;
        }
        // Late events (timing past the buffer) still count.
        while let Some(ev) = next {
            self.handle(ev);
            next = context.next_event();
        }
        self.shared.active.store(self.engine.active_pads(), Ordering::Relaxed);
        for (p, a) in self.shared.playheads.iter().enumerate() {
            a.store(self.engine.playhead(p).map_or(u32::MAX, |f| f.min(u32::MAX as usize - 1) as u32), Ordering::Relaxed);
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for Sampler {
    const CLAP_ID: &'static str = "com.yeahmel.seeing-sounds-sampler";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("16 pads and keys, chopped where the Seeing Sounds engine hears the hits");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::Instrument, ClapFeature::Sampler, ClapFeature::DrumMachine, ClapFeature::Stereo];
}

#[cfg(feature = "vst3")]
impl Vst3Plugin for Sampler {
    const VST3_CLASS_ID: [u8; 16] = *b"YeahMelSSSampler";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Sampler, Vst3SubCategory::Drum];
}

nih_export_clap!(Sampler);
#[cfg(feature = "vst3")]
nih_export_vst3!(Sampler);
