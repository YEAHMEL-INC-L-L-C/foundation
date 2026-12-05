//! The plug-in window: key, detected tempo against the host's, and input level.

use crate::live::{key_label, Readings, MIN_SECONDS};
use nih_plug::prelude::{util, Editor};
use nih_plug_egui::egui::{self, Color32, RichText};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

// The web app's palette.
const BG: Color32 = Color32::from_rgb(0x14, 0x11, 0x0c);
const AMBER: Color32 = Color32::from_rgb(0xe8, 0xa8, 0x4c);
const MUTED: Color32 = Color32::from_rgb(0x9c, 0x8f, 0x78);
const TEXT: Color32 = Color32::from_rgb(0xf3, 0xe9, 0xd2);

/// How the detected tempo relates to the host's: the same, double or half time, or off.
pub fn tempo_match(detected: f32, host: f32) -> &'static str {
    if detected <= 0.0 || host <= 0.0 {
        return "";
    }
    let close = |a: f32| (a - host).abs() <= 0.25;
    if close(detected) {
        "matches the session"
    } else if close(detected * 2.0) {
        "half the session tempo"
    } else if close(detected / 2.0) {
        "double the session tempo"
    } else {
        "differs from the session"
    }
}

pub fn create(state: Arc<EguiState>, r: Arc<Readings>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        state,
        (),
        |ctx, _| {
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG;
            ctx.set_visuals(v);
        },
        move |ctx, _setter, _| {
            // Readings change about once a second; the meter needs a bit more.
            ctx.request_repaint_after(Duration::from_millis(50));
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label(RichText::new("SEEING SOUNDS").color(AMBER).strong());
                ui.add_space(8.0);

                let key = key_label(r.key.load(Ordering::Relaxed));
                let heard = r.heard_seconds.load(Ordering::Relaxed);
                ui.label(RichText::new("Key").color(MUTED));
                match &key {
                    Some(k) => {
                        ui.label(RichText::new(k).size(30.0).color(TEXT));
                        let alt = key_label(r.runner_up.load(Ordering::Relaxed)).unwrap_or_default();
                        ui.label(
                            RichText::new(format!(
                                "confidence {:.2} · next closest {alt}",
                                r.key_confidence.load(Ordering::Relaxed)
                            ))
                            .color(MUTED),
                        );
                    }
                    None => {
                        let msg = if heard < MIN_SECONDS as f32 {
                            format!("listening… {heard:.0} of {MIN_SECONDS:.0} s")
                        } else {
                            "no clear key yet".to_string()
                        };
                        ui.label(RichText::new(msg).size(18.0).color(MUTED));
                    }
                }
                ui.add_space(8.0);

                let bpm = r.bpm.load(Ordering::Relaxed);
                let host = r.host_bpm.load(Ordering::Relaxed);
                ui.label(RichText::new("Tempo").color(MUTED));
                ui.label(
                    RichText::new(if bpm > 0.0 { format!("{bpm:.2} BPM") } else { "—".into() })
                        .size(30.0)
                        .color(TEXT),
                );
                if host > 0.0 {
                    ui.label(RichText::new(format!("session {host:.2} BPM · {}", tempo_match(bpm, host))).color(MUTED));
                }
                ui.add_space(8.0);

                let db = util::gain_to_db(r.level.load(Ordering::Relaxed));
                ui.add(egui::ProgressBar::new(((db + 60.0) / 60.0).clamp(0.0, 1.0)).desired_height(6.0).fill(AMBER));
                if !r.host_playing.load(Ordering::Relaxed) {
                    ui.label(RichText::new("Press play to read the track.").color(MUTED));
                }
            });
        },
    )
}

#[cfg(test)]
mod tests {
    use super::tempo_match;

    #[test]
    fn tempo_match_reads_half_and_double_time() {
        assert_eq!(tempo_match(140.0, 140.0), "matches the session");
        assert_eq!(tempo_match(70.0, 140.0), "half the session tempo");
        assert_eq!(tempo_match(140.0, 70.0), "double the session tempo");
        assert_eq!(tempo_match(128.0, 140.0), "differs from the session");
        assert_eq!(tempo_match(0.0, 140.0), "");
    }
}
