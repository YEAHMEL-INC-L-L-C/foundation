//! Seeing Sounds as an audio plug-in: passes audio through untouched and shows
//! the track's live key, tempo and chords, with a bar-by-bar chord map that can
//! be saved as MIDI.

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use rtrb::Producer;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;

/// The tempo, key and chord math lives in `core/` so the sampler can share it.
pub use seeing_sounds_core::analysis;
pub mod consent;
pub mod editor;
pub mod live;
pub mod feedback;
pub mod midi;
pub mod recorder;
pub mod theory;

use live::{LiveAnalyzer, Readings};

pub struct SeeingSounds {
    params: Arc<SeeingSoundsParams>,
    readings: Arc<Readings>,
    analyzer: Option<LiveAnalyzer>,
    tx: Option<Producer<f32>>,
    was_playing: bool,
    level_decay: f32,
}

#[derive(Params)]
pub struct SeeingSoundsParams {
    /// Window size and scale, saved with the project.
    #[persist = "editor-state"]
    editor_state: Arc<EguiState>,
    /// The key the artist locked (tonic + 12 for minor), or -1 to follow the
    /// reading. Saved with the project.
    #[persist = "key-lock"]
    key_lock: Arc<AtomicI32>,
}

impl Default for SeeingSounds {
    fn default() -> Self {
        let readings = Arc::new(Readings::new());
        Self {
            params: Arc::new(SeeingSoundsParams {
                editor_state: EguiState::from_size(editor::DEFAULT_SIZE.0, editor::DEFAULT_SIZE.1),
                key_lock: readings.key_lock.clone(),
            }),
            readings,
            analyzer: None,
            tx: None,
            was_playing: false,
            level_decay: 0.99,
        }
    }
}

impl Plugin for SeeingSounds {
    const NAME: &'static str = "Seeing Sounds";
    const VENDOR: &'static str = "YEAHMEL INC LLC";
    const URL: &'static str = "https://app.yeahmel.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.editor_state.clone(), self.readings.clone())
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let sr = buffer_config.sample_rate as f64;
        // Replacing the analyzer stops the old thread first (on drop).
        self.analyzer = None;
        let (analyzer, tx) = LiveAnalyzer::start(sr, self.readings.clone());
        self.analyzer = Some(analyzer);
        self.tx = Some(tx);
        // The level meter falls 20 dB in about 300 ms.
        self.level_decay = 0.1f64.powf(1.0 / (0.3 * sr)) as f32;
        true
    }

    fn reset(&mut self) {
        self.readings.clear.store(true, Ordering::Relaxed);
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let transport = context.transport();
        let playing = transport.playing;
        if playing && !self.was_playing {
            // A new take: forget what was heard before, so the reading follows it.
            self.readings.clear.store(true, Ordering::Relaxed);
        }
        self.was_playing = playing;
        self.readings.host_playing.store(playing, Ordering::Relaxed);
        self.readings.host_bpm.store(transport.tempo.unwrap_or(0.0) as f32, Ordering::Relaxed);
        self.readings.set_pos(transport.pos_beats());
        if let Some(n) = transport.time_sig_numerator.filter(|n| *n > 0) {
            self.readings.beats_per_bar.store(n as u32, Ordering::Relaxed);
        }

        // Audio passes through unchanged; only a mono copy goes to the analyzer.
        let mut level = self.readings.level.load(Ordering::Relaxed);
        let mut dropped = 0u32;
        for channel_samples in buffer.iter_samples() {
            let n = channel_samples.len() as f32;
            let mono = channel_samples.into_iter().map(|s| *s).sum::<f32>() / n;
            level = mono.abs().max(level * self.level_decay);
            if let Some(tx) = self.tx.as_mut() {
                if tx.push(mono).is_err() {
                    dropped += 1;
                }
            }
        }
        self.readings.level.store(level, Ordering::Relaxed);
        if dropped > 0 {
            self.readings.dropped.fetch_add(dropped, Ordering::Relaxed);
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for SeeingSounds {
    const CLAP_ID: &'static str = "com.yeahmel.seeing-sounds";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Live tempo and key for independent artists");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Analyzer, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Utility];
}

#[cfg(feature = "vst3")]
impl Vst3Plugin for SeeingSounds {
    const VST3_CLASS_ID: [u8; 16] = *b"YeahMelSeeSounds";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Analyzer];
}

nih_export_clap!(SeeingSounds);
#[cfg(feature = "vst3")]
nih_export_vst3!(SeeingSounds);
