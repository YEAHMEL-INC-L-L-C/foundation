//! The plug-in window: key, tempo against the session's, the chord now, a strip
//! of the last bars with their chords and loudness, and saving the chords as MIDI.
//! Black, with the Seeing Sounds mark's red and pink as accents.

use crate::live::{chord_label, key_label, Readings, BANDS, MIN_SECONDS};
use crate::midi;
use nih_plug::prelude::{util, Editor};
use nih_plug_egui::egui::{self, Color32, FontId, Pos2, Rect, RichText, Stroke, TextureHandle, Vec2};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

// The SS mark's colors on black.
const BLACK: Color32 = Color32::from_rgb(0x05, 0x05, 0x05);
const CARD: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);
const EDGE: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
const RED: Color32 = Color32::from_rgb(0xfc, 0x01, 0x11);
const PINK: Color32 = Color32::from_rgb(0xfb, 0x04, 0x6e);
const WHITE: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5);
const MUTED: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);

/// The SS mark, 128 px, decoded into a texture when the window opens.
const LOGO_PNG: &[u8] = include_bytes!("../assets/ss-mark-128.png");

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

/// The GUI's own state: the logo, and the last save's message (with its file if it worked).
#[derive(Default)]
pub struct UiState {
    logo: Option<TextureHandle>,
    /// The visualizer's bars, eased toward the latest spectrum.
    vis: [f32; BANDS],
    saved: Option<(String, Option<PathBuf>)>,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Decodes the embedded logo (an 8-bit RGBA PNG).
pub fn logo_image() -> Option<egui::ColorImage> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(LOGO_PNG)).read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    (info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight).then(|| {
        egui::ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf[..info.buffer_size()])
    })
}

/// A horizontal red-to-pink band.
fn gradient(p: &egui::Painter, r: Rect, alpha: f32) {
    let a = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0) as u8);
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), a(RED));
    m.colored_vertex(r.right_top(), a(PINK));
    m.colored_vertex(r.right_bottom(), a(PINK));
    m.colored_vertex(r.left_bottom(), a(RED));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// Mirrored bars, red at the lows to pink at the highs, each with a soft glow
/// when it's loud. Silent bands show as small dots, so the shape stays visible.
fn visualizer(p: &egui::Painter, r: Rect, v: &[f32]) {
    let n = v.len() as f32;
    let gap = 3.0;
    let w = ((r.width() - gap * (n - 1.0)) / n).max(1.0);
    let cy = r.center().y;
    for (i, &x) in v.iter().enumerate() {
        let t = i as f32 / (n - 1.0);
        let c = mix(RED, PINK, t);
        let h = (w.min(4.0) + (r.height() - w.min(4.0)) * x.clamp(0.0, 1.0)) / 2.0;
        let left = r.left() + i as f32 * (w + gap);
        let bar = Rect::from_min_max(Pos2::new(left, cy - h), Pos2::new(left + w, cy + h));
        if x > 0.45 {
            let a = ((x - 0.45) / 0.55 * 70.0) as u8;
            p.rect_filled(bar.expand(2.5), w, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a));
        }
        p.rect_filled(bar, w / 2.0, mix(mix(CARD, c, 0.35), c, x * 1.4));
    }
}

/// A rounded card with a small caps label; returns the area inside it.
fn card(ui: &mut egui::Ui, rect: Rect, label: &str) -> Rect {
    let p = ui.painter();
    p.rect_filled(rect, 10.0, CARD);
    p.rect_stroke(rect, 10.0, Stroke::new(1.0_f32, EDGE), egui::StrokeKind::Inside);
    p.text(rect.left_top() + Vec2::new(12.0, 10.0), egui::Align2::LEFT_TOP, label, FontId::proportional(10.0), MUTED);
    rect.shrink2(Vec2::new(12.0, 10.0))
}

pub fn create(state: Arc<EguiState>, r: Arc<Readings>) -> Option<Box<dyn Editor>> {
    create_egui_editor(state, UiState::default(), |ctx, s| setup(ctx, s), move |ctx, _setter, s| draw(ctx, &r, s))
}

pub fn setup(ctx: &egui::Context, s: &mut UiState) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BLACK;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, EDGE);
    v.widgets.hovered.weak_bg_fill = mix(CARD, PINK, 0.25);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PINK);
    v.widgets.active.weak_bg_fill = mix(CARD, PINK, 0.45);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.corner_radius = egui::CornerRadius::same(8);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|st| st.spacing.button_padding = Vec2::new(12.0, 6.0));
    s.logo = logo_image().map(|img| ctx.load_texture("ss-mark", img, egui::TextureOptions::LINEAR));
}

pub fn draw(ctx: &egui::Context, r: &Readings, s: &mut UiState) {
    // About 30 frames a second, for the visualizer.
    ctx.request_repaint_after(Duration::from_millis(30));
    let playing = r.host_playing.load(Ordering::Relaxed);
    egui::CentralPanel::default().frame(egui::Frame::new().fill(BLACK).inner_margin(16.0)).show(ctx, |ui| {
        let full = ui.available_width();

        // Header: the SS mark, a live visualizer, and a live dot.
        let (head, _) = ui.allocate_exact_size(Vec2::new(full, 48.0), egui::Sense::hover());
        if let Some(t) = &s.logo {
            let logo = Rect::from_min_size(head.left_top(), Vec2::splat(48.0));
            ui.painter().image(t.id(), logo, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        for (v, a) in s.vis.iter_mut().zip(&r.spectrum) {
            let target = a.load(Ordering::Relaxed);
            // Quick to rise, slow to fall, like a meter.
            *v += (target - *v) * if target > *v { 0.55 } else { 0.12 };
        }
        let vis = Rect::from_min_max(Pos2::new(head.left() + 62.0, head.top() + 2.0), Pos2::new(head.right() - 70.0, head.bottom() - 2.0));
        visualizer(ui.painter(), vis, &s.vis);
        let p = ui.painter();
        let dot = Pos2::new(head.right() - 52.0, head.center().y);
        p.circle_filled(dot, 4.0, if playing { PINK } else { EDGE });
        p.text(dot + Vec2::new(9.0, 0.0), egui::Align2::LEFT_CENTER, if playing { "LIVE" } else { "PAUSED" },
            FontId::proportional(10.0), if playing { WHITE } else { MUTED });
        ui.add_space(8.0);
        let (line, _) = ui.allocate_exact_size(Vec2::new(full, 2.0), egui::Sense::hover());
        gradient(ui.painter(), line, 1.0);
        ui.add_space(12.0);

        // Key, tempo and chord cards.
        let key = key_label(r.key.load(Ordering::Relaxed));
        let heard = r.heard_seconds.load(Ordering::Relaxed);
        let bpm = r.bpm.load(Ordering::Relaxed);
        let host = r.host_bpm.load(Ordering::Relaxed);
        let chord = chord_label(r.chord.load(Ordering::Relaxed));
        let gap = 8.0;
        let cw = (full - 2.0 * gap) / 3.0;
        let (row, _) = ui.allocate_exact_size(Vec2::new(full, 96.0), egui::Sense::hover());
        let cell = |i: f32| Rect::from_min_size(row.left_top() + Vec2::new(i * (cw + gap), 0.0), Vec2::new(cw, row.height()));
        let big = FontId::proportional(24.0);
        let small = FontId::proportional(10.0);

        let k = card(ui, cell(0.0), "KEY");
        let p = ui.painter();
        match &key {
            Some(name) => {
                p.text(k.left_top() + Vec2::new(0.0, 22.0), egui::Align2::LEFT_TOP, name, big.clone(), WHITE);
                let alt = key_label(r.runner_up.load(Ordering::Relaxed)).unwrap_or_default();
                let conf = r.key_confidence.load(Ordering::Relaxed);
                p.text(k.left_bottom(), egui::Align2::LEFT_BOTTOM, format!("confidence {conf:.2} · or {alt}"), small.clone(), MUTED);
            }
            None => {
                let msg = if heard < MIN_SECONDS as f32 { format!("listening… {heard:.0}/{MIN_SECONDS:.0}s") } else { "no clear key".into() };
                p.text(k.left_top() + Vec2::new(0.0, 28.0), egui::Align2::LEFT_TOP, msg, FontId::proportional(13.0), MUTED);
            }
        }

        let t = card(ui, cell(1.0), "TEMPO");
        let p = ui.painter();
        let tempo = if bpm > 0.0 { format!("{bpm:.2}") } else { "—".into() };
        let tw = p.text(t.left_top() + Vec2::new(0.0, 22.0), egui::Align2::LEFT_TOP, tempo, big.clone(), WHITE).width();
        if bpm > 0.0 {
            p.text(t.left_top() + Vec2::new(tw + 4.0, 33.0), egui::Align2::LEFT_TOP, "BPM", small.clone(), MUTED);
        }
        if host > 0.0 {
            let m = tempo_match(bpm, host);
            let c = if m == "matches the session" { WHITE } else if m.is_empty() { MUTED } else { PINK };
            p.text(t.left_bottom() - Vec2::new(0.0, 13.0), egui::Align2::LEFT_BOTTOM, format!("session {host:.2}"), small.clone(), MUTED);
            p.text(t.left_bottom(), egui::Align2::LEFT_BOTTOM, m, small.clone(), c);
        }

        let c = card(ui, cell(2.0), "CHORD NOW");
        ui.painter().text(c.left_top() + Vec2::new(0.0, 22.0), egui::Align2::LEFT_TOP, chord.as_deref().unwrap_or("—"), big, PINK);
        ui.add_space(12.0);

        // Level meter: the gradient, as wide as the level.
        let (meter, _) = ui.allocate_exact_size(Vec2::new(full, 4.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(meter, 2.0, CARD);
        let lv = ((util::gain_to_db(r.level.load(Ordering::Relaxed)) + 60.0) / 60.0).clamp(0.0, 1.0);
        if lv > 0.0 {
            gradient(p, Rect::from_min_size(meter.left_top(), Vec2::new(full * lv, meter.height())), 1.0);
        }
        ui.add_space(14.0);

        // The strip: the last bars up to the playhead, each with its chord, glowing
        // red to pink with loudness relative to the loudest bar mapped so far.
        let bars = r.bar_list();
        let bpb = r.beats_per_bar.load(Ordering::Relaxed).max(1);
        let now_bar = r.pos().map(|p| (p / bpb as f64).floor() as i64);
        let last = now_bar.or(bars.last().map(|b| b.0)).unwrap_or(0).max(STRIP_BARS - 1);
        let loudest = bars.iter().map(|b| b.2).fold(0.0, f64::max);
        ui.label(RichText::new("BARS").size(10.0).color(MUTED));
        ui.add_space(4.0);
        let bw = (full - 6.0 * (STRIP_BARS - 1) as f32) / STRIP_BARS as f32;
        let (strip, _) = ui.allocate_exact_size(Vec2::new(full, 58.0), egui::Sense::hover());
        let p = ui.painter();
        for (n, i) in ((last - STRIP_BARS + 1)..=last).enumerate() {
            let rect = Rect::from_min_size(strip.left_top() + Vec2::new(n as f32 * (bw + 6.0), 0.0), Vec2::new(bw, strip.height()));
            let b = bars.iter().find(|b| b.0 == i);
            let e = b.map_or(0.0, |b| if loudest > 0.0 { (b.2 / loudest) as f32 } else { 0.0 });
            let hue = mix(RED, PINK, n as f32 / (STRIP_BARS - 1) as f32);
            p.rect_filled(rect, 8.0, mix(CARD, hue, 0.12 + 0.55 * e * e));
            let now = now_bar == Some(i) && playing;
            p.rect_stroke(rect, 8.0, Stroke::new(if now { 2.0_f32 } else { 1.0 }, if now { WHITE } else { EDGE }), egui::StrokeKind::Inside);
            p.text(rect.left_top() + Vec2::new(6.0, 5.0), egui::Align2::LEFT_TOP, format!("{}", i + 1), FontId::proportional(9.0), MUTED);
            let label = b.and_then(|b| b.1).map(|c| c.label()).unwrap_or_default();
            p.text(rect.center() + Vec2::new(0.0, 6.0), egui::Align2::CENTER_CENTER, label, FontId::proportional(15.0), WHITE);
        }
        ui.add_space(14.0);

        ui.horizontal(|ui| {
            let save = egui::Button::new(RichText::new("Save chords as MIDI").color(BLACK).strong()).fill(PINK);
            if ui.add(save).clicked() {
                let tempo = if host > 0.0 { host as f64 } else { bpm as f64 };
                s.saved = Some(match midi::save(&bars, tempo.max(1.0), bpb, key.as_deref()) {
                    Ok((path, from)) => (
                        format!(
                            "Saved — drag it in at bar {from}: {}",
                            path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
                        ),
                        Some(path),
                    ),
                    Err(e) => (e, None),
                });
            }
            if ui.button(RichText::new("Clear bars").color(WHITE)).clicked() {
                r.clear_bars.store(true, Ordering::Relaxed);
                s.saved = None;
            }
            if let Some((_, Some(path))) = &s.saved {
                if ui.button(RichText::new("Show file").color(WHITE)).clicked() {
                    midi::reveal(path);
                }
            }
        });
        if let Some((msg, path)) = &s.saved {
            ui.label(RichText::new(msg).size(11.0).color(if path.is_some() { MUTED } else { RED }));
        } else if !playing {
            ui.label(RichText::new("Press play — the bars fill in as the song plays.").size(11.0).color(MUTED));
        }

        // Footer, pinned to the bottom.
        let bottom = ui.max_rect().bottom();
        let mid = ui.max_rect().center().x;
        let p = ui.painter();
        let f = FontId::proportional(10.0);
        let y = bottom - 4.0;
        let a = p.layout_no_wrap("Built with Claude ".into(), f.clone(), MUTED);
        let x = p.layout_no_wrap("×".into(), f.clone(), PINK);
        let b = p.layout_no_wrap(" YeahMel".into(), f, MUTED);
        let total = a.size().x + x.size().x + b.size().x;
        let mut cx = mid - total / 2.0;
        for g in [a, x, b] {
            let w = g.size().x;
            p.galley(Pos2::new(cx, y - g.size().y), g, MUTED);
            cx += w;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{logo_image, tempo_match};

    #[test]
    fn tempo_match_reads_half_and_double_time() {
        assert_eq!(tempo_match(140.0, 140.0), "matches the session");
        assert_eq!(tempo_match(70.0, 140.0), "half the session tempo");
        assert_eq!(tempo_match(140.0, 70.0), "double the session tempo");
        assert_eq!(tempo_match(128.0, 140.0), "differs from the session");
        assert_eq!(tempo_match(0.0, 140.0), "");
    }

    #[test]
    fn logo_decodes() {
        let img = logo_image().expect("logo");
        assert_eq!(img.size, [128, 128]);
    }
}
