//! The plug-in window: key, tempo against the session's, the chord now, a strip
//! of the last bars with their chords and loudness, and saving the chords as MIDI.

use crate::live::{chord_label, key_label, Readings, MIN_SECONDS};
use crate::midi;
use nih_plug::prelude::{util, Editor};
use nih_plug_egui::egui::{self, Color32, RichText, Stroke};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

// The web app's palette.
const BG: Color32 = Color32::from_rgb(0x14, 0x11, 0x0c);
const CELL: Color32 = Color32::from_rgb(0x2a, 0x26, 0x1f);
const AMBER: Color32 = Color32::from_rgb(0xe8, 0xa8, 0x4c);
const MUTED: Color32 = Color32::from_rgb(0x9c, 0x8f, 0x78);
const TEXT: Color32 = Color32::from_rgb(0xf3, 0xe9, 0xd2);
const ERROR: Color32 = Color32::from_rgb(0xe2, 0x72, 0x5b);

/// Bars shown in the strip.
const STRIP_BARS: i64 = 8;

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

/// The GUI's own state: the last save's message, and its file if it worked.
#[derive(Default)]
struct UiState {
    saved: Option<(String, Option<PathBuf>)>,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn create(state: Arc<EguiState>, r: Arc<Readings>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        state,
        UiState::default(),
        |ctx, _| {
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG;
            ctx.set_visuals(v);
        },
        move |ctx, _setter, ui_state| {
            // Readings change a few times a second; the meter needs a bit more.
            ctx.request_repaint_after(Duration::from_millis(50));
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label(RichText::new("SEEING SOUNDS").color(AMBER).strong());
                ui.add_space(6.0);

                let key = key_label(r.key.load(Ordering::Relaxed));
                let heard = r.heard_seconds.load(Ordering::Relaxed);
                let bpm = r.bpm.load(Ordering::Relaxed);
                let host = r.host_bpm.load(Ordering::Relaxed);
                let chord = chord_label(r.chord.load(Ordering::Relaxed));

                ui.columns(3, |cols| {
                    cols[0].label(RichText::new("Key").color(MUTED));
                    match &key {
                        Some(k) => {
                            cols[0].label(RichText::new(k).size(24.0).color(TEXT));
                            let alt = key_label(r.runner_up.load(Ordering::Relaxed)).unwrap_or_default();
                            cols[0].label(
                                RichText::new(format!(
                                    "confidence {:.2}\nnext closest {alt}",
                                    r.key_confidence.load(Ordering::Relaxed)
                                ))
                                .small()
                                .color(MUTED),
                            );
                        }
                        None => {
                            let msg = if heard < MIN_SECONDS as f32 {
                                format!("listening… {heard:.0}/{MIN_SECONDS:.0} s")
                            } else {
                                "no clear key yet".to_string()
                            };
                            cols[0].label(RichText::new(msg).color(MUTED));
                        }
                    }

                    cols[1].label(RichText::new("Tempo").color(MUTED));
                    cols[1].label(
                        RichText::new(if bpm > 0.0 { format!("{bpm:.2}") } else { "—".into() }).size(24.0).color(TEXT),
                    );
                    if host > 0.0 {
                        cols[1].label(
                            RichText::new(format!("session {host:.2}\n{}", tempo_match(bpm, host))).small().color(MUTED),
                        );
                    }

                    cols[2].label(RichText::new("Chord now").color(MUTED));
                    cols[2].label(RichText::new(chord.as_deref().unwrap_or("—")).size(24.0).color(AMBER));
                });
                ui.add_space(6.0);

                let db = util::gain_to_db(r.level.load(Ordering::Relaxed));
                ui.add(egui::ProgressBar::new(((db + 60.0) / 60.0).clamp(0.0, 1.0)).desired_height(4.0).fill(AMBER));
                ui.add_space(8.0);

                // The strip: the last bars up to the playhead, each with its chord,
                // shaded by loudness relative to the loudest bar mapped so far.
                let bars = r.bar_list();
                let bpb = r.beats_per_bar.load(Ordering::Relaxed).max(1);
                let now_bar = r.pos().map(|p| (p / bpb as f64).floor() as i64);
                let last = now_bar.or(bars.last().map(|b| b.0)).unwrap_or(0).max(STRIP_BARS - 1);
                let loudest = bars.iter().map(|b| b.2).fold(0.0, f64::max);
                ui.label(RichText::new("Bars").color(MUTED));
                let w = (ui.available_width() - 4.0 * (STRIP_BARS - 1) as f32) / STRIP_BARS as f32;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for i in (last - STRIP_BARS + 1)..=last {
                        let b = bars.iter().find(|b| b.0 == i);
                        let e = b.map_or(0.0, |b| if loudest > 0.0 { (b.2 / loudest) as f32 } else { 0.0 });
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 54.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(rect, 6.0, mix(CELL, Color32::from_rgb(0x6b, 0x4a, 0x1c), e));
                        if now_bar == Some(i) && r.host_playing.load(Ordering::Relaxed) {
                            p.rect_stroke(rect, 6.0, Stroke::new(1.5_f32, AMBER), egui::StrokeKind::Inside);
                        }
                        p.text(rect.left_top() + egui::vec2(5.0, 4.0), egui::Align2::LEFT_TOP, format!("{}", i + 1),
                            egui::FontId::proportional(10.0), MUTED);
                        let label = b.and_then(|b| b.1).map(|c| c.label()).unwrap_or_default();
                        p.text(rect.center() + egui::vec2(0.0, 6.0), egui::Align2::CENTER_CENTER, label,
                            egui::FontId::proportional(16.0), TEXT);
                    }
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if ui.button("Save chords as MIDI").clicked() {
                        let tempo = if host > 0.0 { host as f64 } else { bpm as f64 };
                        ui_state.saved = Some(match midi::save(&bars, tempo.max(1.0), bpb, key.as_deref()) {
                            Ok((path, from)) => (
                                format!(
                                    "Saved. Drag it into FL Studio at bar {from}:\n{}",
                                    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                                ),
                                Some(path),
                            ),
                            Err(e) => (e, None),
                        });
                    }
                    if ui.button("Clear bars").clicked() {
                        r.clear_bars.store(true, Ordering::Relaxed);
                        ui_state.saved = None;
                    }
                });
                if let Some((msg, path)) = &ui_state.saved {
                    ui.label(RichText::new(msg).small().color(if path.is_some() { MUTED } else { ERROR }));
                    if let Some(path) = path {
                        if ui.small_button("Show file").clicked() {
                            midi::reveal(path);
                        }
                    }
                }
                if !r.host_playing.load(Ordering::Relaxed) {
                    ui.label(RichText::new("Press play: the bars fill in as the song plays.").small().color(MUTED));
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
