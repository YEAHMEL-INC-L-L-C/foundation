//! Opens the plug-in's window outside a DAW, filled with sample readings, to
//! check the design:
//!
//!     cargo run --example preview

use eframe::egui;
use seeing_sounds_plugin::analysis::Chord;
use seeing_sounds_plugin::editor::{draw, setup, Tab, UiState};
use seeing_sounds_plugin::recorder::Take;
use seeing_sounds_plugin::live::Readings;
use std::sync::atomic::Ordering;

fn main() -> eframe::Result {
    let zoom: f32 = std::env::var("SS_PREVIEW_SCALE").ok().and_then(|z| z.parse().ok()).unwrap_or(1.0);
    let r = Readings::new();
    r.key.store(1 + 12, Ordering::Relaxed); // C# minor
    r.key_confidence.store(0.83, Ordering::Relaxed);
    r.runner_up.store(4, Ordering::Relaxed); // E major
    r.bpm.store(160.05, Ordering::Relaxed);
    r.host_bpm.store(160.0, Ordering::Relaxed);
    r.host_playing.store(true, Ordering::Relaxed);
    r.chord.store(Chord { root: 1, quality: 1 }.pack(), Ordering::Relaxed);
    r.level.store(0.4, Ordering::Relaxed);
    r.set_pos(Some(7.0 * 4.0 + 1.5));
    let prog = [(1, 1), (1, 1), (9, 0), (11, 0), (1, 1), (6, 6), (9, 4), (8, 1)];
    for (bar, (root, quality)) in prog.into_iter().enumerate() {
        r.add_to_bar(bar as i64, Some(Chord { root, quality }), Some(0.2 + 0.1 * bar as f64));
    }
    let mut s = UiState::default();
    // SS_PREVIEW_TAB=feedback opens the feedback tab with a take ready;
    // =result also fills in sample feedback.
    let tab = std::env::var("SS_PREVIEW_TAB").unwrap_or_default();
    if tab == "feedback" || tab == "result" {
        *r.take.lock().unwrap() = Some(Take { samples: vec![0; 22050 * 192], sample_rate: 22050 });
        let fb = (tab == "result").then(|| serde_json::from_str(SAMPLE_FEEDBACK).unwrap());
        s.show(Tab::Feedback, fb);
    }
    let mut ready = false;
    eframe::run_simple_native(
        "Seeing Sounds preview",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default().with_inner_size([480.0 * zoom, 520.0 * zoom]),
            ..Default::default()
        },
        move |ctx, _| {
            if !ready {
                // SS_PREVIEW_SCALE=2 for a sharp screenshot.
                ctx.set_zoom_factor(zoom);
                setup(ctx, &mut s);
                ready = true;
            }
            // A moving, music-like spectrum: a strong low end, a bump in the mids,
            // and highs that flicker.
            let t = ctx.input(|i| i.time) as f32;
            // The playhead loops through bar 8 at 160 BPM.
            r.set_pos(Some(28.0 + (t as f64 * 160.0 / 60.0) % 4.0));
            for (b, a) in r.spectrum.iter().enumerate() {
                let x = b as f32 / 31.0;
                let shape = 0.85 * (-x * 2.2).exp() + 0.35 * (-((x - 0.55) / 0.18).powi(2)).exp() + 0.2;
                let wob = 0.18 * ((t * 3.1 + b as f32 * 0.7).sin() + (t * 7.3 + b as f32 * 1.9).sin() * 0.5);
                a.store((shape + wob).clamp(0.0, 1.0), Ordering::Relaxed);
            }
            draw(ctx, &r, &mut s);
        },
    )
}

const SAMPLE_FEEDBACK: &str = r#"{
 "summary": "A moody, confident record with a hook that sticks; the low end and the second verse's delivery are what stand between it and a playlist-ready master.",
 "feeling": {"mood": "Dark, determined", "atmosphere": "Late-night drive, city lights", "energy_arc": "Simmers through the intro, lifts at 0:32 when the 808 enters, peaks in the last hook at 2:40."},
 "lyrics": {"themes": ["ambition", "loyalty", "cost of success"], "story": "Looking back at what it took to get here, and who stayed.",
   "breakdown": [{"start": "0:00", "end": "0:32", "section": "Intro", "notes": "Sets the scene in four lines."}, {"start": "0:32", "end": "1:10", "section": "Hook", "notes": "Strong and repeatable."}],
   "standout_lines": [{"time": "0:48", "line": "[example line]", "why": "Vivid and specific."}]},
 "delivery": {"enunciation": "Clear in the verses; a few words blur in the ad-libs.", "flow": "Pocketed on the hi-hats, switches to triplets at 1:22.", "clarity_notes": [{"time": "1:41", "note": "The end of the line is swallowed by the 808."}]},
 "mainstream": {"appeal": "High for melodic trap playlists.", "hook_strength": "The hook lands by the second listen.", "comparable_lanes": ["melodic trap", "dark R&B-leaning rap"], "playlist_fit": ["late-night rap", "workout"]},
 "mix": [{"area": "808 / low end", "time": "throughout", "note": "The 808 masks the kick around 50-60 Hz.", "fix": "Sidechain the 808 to the kick, or notch 55 Hz on the 808 by 2-3 dB."}],
 "next_steps": ["Carve space for the kick under the 808.", "Re-record the 1:41 line.", "Add one ear-candy moment before the last hook."],
 "measurement_notes": ""}"#;
