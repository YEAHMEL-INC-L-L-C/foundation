//! The plug-in window: a live visualizer beside the SS mark, key / tempo /
//! chord cards, a piano lighting the key's scale and the chord being played,
//! a strip of the last bars, and saving the chords as MIDI. Black, with the
//! mark's red and pink as accents, set in Archivo like the web app.

use crate::analysis::Chord;
use crate::live::{chord_label, key_label, Readings, BANDS, MIN_SECONDS};
use crate::feedback::{self, Status};
use crate::midi;
use nih_plug::prelude::{util, Editor};
use nih_plug_egui::egui::{self, Color32, FontFamily, FontId, Pos2, Rect, RichText, Stroke, TextureHandle, Vec2};
use nih_plug_egui::{create_egui_editor, EguiState};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// The SS mark's colors on black.
const BLACK: Color32 = Color32::from_rgb(0x05, 0x05, 0x06);
const CARD: Color32 = Color32::from_rgb(0x0f, 0x0e, 0x10);
const EDGE: Color32 = Color32::from_rgb(0x24, 0x22, 0x26);
const RED: Color32 = Color32::from_rgb(0xfc, 0x01, 0x11);
const PINK: Color32 = Color32::from_rgb(0xfb, 0x04, 0x6e);
const WHITE: Color32 = Color32::from_rgb(0xf7, 0xf5, 0xf6);
const MUTED: Color32 = Color32::from_rgb(0x8e, 0x88, 0x8c);
const DIM: Color32 = Color32::from_rgb(0x5a, 0x55, 0x59);

/// The SS mark, 128 px, decoded into a texture when the window opens.
const LOGO_PNG: &[u8] = include_bytes!("../assets/ss-mark-128.png");
/// Archivo (SIL OFL 1.1, assets/fonts/OFL.txt): regular for text, and an
/// expanded heavy cut for the big readings, as on the web app.
const FONT_TEXT: &[u8] = include_bytes!("../assets/fonts/Archivo-Regular.ttf");
const FONT_DISPLAY: &[u8] = include_bytes!("../assets/fonts/Archivo-ExpandedBlack.ttf");

/// Bars shown in the strip.
const STRIP_BARS: i64 = 8;
const MAJOR_SCALE: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR_SCALE: [usize; 7] = [0, 2, 3, 5, 7, 8, 10];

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

/// Pitch classes of a packed key's natural scale (tonic + 12 for minor).
pub fn scale_of(packed: i32) -> Vec<usize> {
    if !(0..24).contains(&packed) {
        return vec![];
    }
    let tonic = (packed % 12) as usize;
    let steps = if packed >= 12 { MINOR_SCALE } else { MAJOR_SCALE };
    steps.iter().map(|s| (tonic + s) % 12).collect()
}

/// The GUI's own state: the logo, the eased visualizer, and the last save.
#[derive(Default)]
pub struct UiState {
    logo: Option<TextureHandle>,
    /// The visualizer's bars, eased toward the latest spectrum.
    vis: [f32; BANDS],
    /// Piano keys' glow, eased so chord changes fade instead of blinking.
    keys: [f32; 12],
    saved: Option<(String, Option<PathBuf>)>,
    tab: Tab,
    title: String,
    lyrics: String,
    notes: String,
    feedback: Arc<Mutex<Status>>,
    /// A message under the feedback (copied, saved, or an error saving).
    fb_note: Option<(String, Option<PathBuf>)>,
}

impl UiState {
    /// Opens a tab, optionally with feedback already in it (for the preview).
    pub fn show(&mut self, tab: Tab, fb: Option<feedback::Feedback>) {
        self.tab = tab;
        if let (Some(f), Ok(mut g)) = (fb, self.feedback.lock()) {
            *g = Status::Done(Box::new(f));
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Live,
    Feedback,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn text(size: f32) -> FontId {
    FontId::proportional(size)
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
fn gradient(p: &egui::Painter, r: Rect, a: f32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), alpha(RED, a));
    m.colored_vertex(r.right_top(), alpha(PINK, a));
    m.colored_vertex(r.right_bottom(), alpha(PINK, a));
    m.colored_vertex(r.left_bottom(), alpha(RED, a));
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

/// A soft round glow: `c` at `a` in the middle, fading to nothing at `radius`.
fn glow(p: &egui::Painter, center: Pos2, radius: f32, c: Color32, a: f32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(center, alpha(c, a));
    let n = 48;
    for i in 0..=n {
        let t = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(center + Vec2::new(t.cos(), t.sin()) * radius, Color32::TRANSPARENT);
        if i > 0 {
            m.add_triangle(0, i, i + 1);
        }
    }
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
        let c = mix(RED, PINK, i as f32 / (n - 1.0));
        let h = (w.min(4.0) + (r.height() - w.min(4.0)) * x.clamp(0.0, 1.0)) / 2.0;
        let left = r.left() + i as f32 * (w + gap);
        let bar = Rect::from_min_max(Pos2::new(left, cy - h), Pos2::new(left + w, cy + h));
        if x > 0.45 {
            p.rect_filled(bar.expand(1.5), w, alpha(c, (x - 0.45) / 0.55 * 0.16));
        }
        p.rect_filled(bar, w / 2.0, mix(mix(CARD, c, 0.35), c, x * 1.4));
    }
}

/// A card: dark fill, hairline edge, a red-to-pink line along the top, and a
/// small caps label. Returns the area inside it.
fn card(p: &egui::Painter, rect: Rect, label: &str) -> Rect {
    p.rect_filled(rect, 12.0, CARD);
    p.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, EDGE), egui::StrokeKind::Inside);
    gradient(p, Rect::from_min_max(rect.left_top() + Vec2::new(14.0, 0.0), Pos2::new(rect.right() - 14.0, rect.top() + 1.5)), 0.9);
    p.text(rect.left_top() + Vec2::new(14.0, 12.0), egui::Align2::LEFT_TOP, label, text(9.5), MUTED);
    rect.shrink2(Vec2::new(14.0, 12.0))
}

/// Two octaves from C: the key's scale on dim pink, the chord's notes lit, the
/// tonic marked with a dot.
fn piano(p: &egui::Painter, r: Rect, scale: &[usize], tonic: Option<usize>, lit: &[f32; 12]) {
    const WHITES: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
    const BLACKS: [(usize, f32); 5] = [(1, 1.0), (3, 2.0), (6, 4.0), (8, 5.0), (10, 6.0)];
    let ww = r.width() / 14.0;
    let key_color = |pc: usize, base: Color32| {
        let c = if scale.contains(&pc) { mix(base, PINK, 0.24) } else { base };
        mix(c, mix(RED, PINK, pc as f32 / 11.0), lit[pc])
    };
    for oct in 0..2 {
        let x0 = r.left() + oct as f32 * 7.0 * ww;
        for (i, &pc) in WHITES.iter().enumerate() {
            let k = Rect::from_min_size(Pos2::new(x0 + i as f32 * ww, r.top()), Vec2::new(ww - 2.0, r.height()));
            if lit[pc] > 0.05 {
                p.rect_filled(k.expand(2.0), 6.0, alpha(PINK, lit[pc] * 0.22));
            }
            p.rect_filled(k, 4.0, key_color(pc, Color32::from_rgb(0x1f, 0x1d, 0x20)));
            if tonic == Some(pc) {
                p.circle_filled(Pos2::new(k.center().x, k.bottom() - 8.0), 2.2, WHITE);
            }
        }
        for (pc, at) in BLACKS {
            let k = Rect::from_min_size(Pos2::new(x0 + at * ww - ww * 0.32 - 1.0, r.top()), Vec2::new(ww * 0.64, r.height() * 0.6));
            p.rect_filled(k.expand(1.5), 4.0, BLACK);
            p.rect_filled(k, 3.0, key_color(pc, Color32::from_rgb(0x0b, 0x0a, 0x0c)));
            if tonic == Some(pc) {
                p.circle_filled(Pos2::new(k.center().x, k.bottom() - 6.0), 2.0, WHITE);
            }
        }
    }
}

/// "LIVE" and "SONG FEEDBACK" pills under the header; the feedback one shows
/// a red dot while a take is recording.
fn tabs(ui: &mut egui::Ui, s: &mut UiState, r: &Readings) {
    ui.horizontal(|ui| {
        for (t, label) in [(Tab::Live, "LIVE"), (Tab::Feedback, "SONG FEEDBACK")] {
            let on = s.tab == t;
            let mut text_ = RichText::new(label).font(text(10.5)).color(if on { WHITE } else { MUTED });
            if t == Tab::Feedback && r.rec_active.load(Ordering::Relaxed) {
                text_ = RichText::new(format!("● {label}")).font(text(10.5)).color(if on { WHITE } else { RED });
            }
            let b = egui::Button::new(text_).fill(if on { mix(CARD, PINK, 0.55) } else { CARD });
            if ui.add(b).clicked() {
                s.tab = t;
            }
        }
    });
}

fn mmss(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A labelled paragraph, skipped when empty.
fn para(ui: &mut egui::Ui, label: &str, body: &str) {
    if body.trim().is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(RichText::new(format!("{label}  ")).font(text(11.0)).color(PINK));
        ui.label(RichText::new(body).font(text(11.5)).color(WHITE));
    });
}

fn heading(ui: &mut egui::Ui, t: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(t).font(text(10.0)).color(MUTED));
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    gradient(ui.painter(), line, 0.6);
    ui.add_space(4.0);
}

fn feedback_view(ui: &mut egui::Ui, r: &Readings, s: &mut UiState, playing: bool) {
    let status = s.feedback.lock().map(|g| g.clone()).unwrap_or_default();
    let take = r.take.lock().ok().and_then(|t| t.as_ref().map(|t| t.seconds()));
    let recording = r.rec_active.load(Ordering::Relaxed);
    let armed = r.rec_armed.load(Ordering::Relaxed);

    egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - 22.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Status::Done(fb) = &status {
            ui.label(RichText::new(&fb.summary).font(text(13.0)).color(WHITE));
            heading(ui, "FEELING");
            para(ui, "Mood", &fb.feeling.mood);
            para(ui, "Atmosphere", &fb.feeling.atmosphere);
            para(ui, "Energy", &fb.feeling.energy_arc);
            heading(ui, "LYRICS");
            para(ui, "Themes", &fb.lyrics.themes.join(" · "));
            para(ui, "Story", &fb.lyrics.story);
            for b in &fb.lyrics.breakdown {
                para(ui, &format!("{}–{} {}", b.start, b.end, b.section), &b.notes);
            }
            for l in &fb.lyrics.standout_lines {
                para(ui, &l.time, &format!("“{}” — {}", l.line, l.why));
            }
            heading(ui, "DELIVERY");
            para(ui, "Enunciation", &fb.delivery.enunciation);
            para(ui, "Flow", &fb.delivery.flow);
            for c in &fb.delivery.clarity_notes {
                para(ui, &c.time, &c.note);
            }
            heading(ui, "MAINSTREAM APPEAL");
            para(ui, "Appeal", &fb.mainstream.appeal);
            para(ui, "Hook", &fb.mainstream.hook_strength);
            para(ui, "Lanes", &fb.mainstream.comparable_lanes.join(" · "));
            para(ui, "Playlists", &fb.mainstream.playlist_fit.join(" · "));
            heading(ui, "MIX");
            for m in &fb.mix {
                para(ui, &format!("{} {}", m.area, m.time), &format!("{} Fix: {}", m.note, m.fix));
            }
            heading(ui, "NEXT STEPS");
            for (i, n) in fb.next_steps.iter().enumerate() {
                para(ui, &format!("{}.", i + 1), n);
            }
            if !fb.measurement_notes.trim().is_empty() {
                heading(ui, "ABOUT THE MEASUREMENTS");
                ui.label(RichText::new(&fb.measurement_notes).font(text(11.0)).color(MUTED));
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Copy").color(WHITE).font(text(12.0))).fill(PINK)).clicked() {
                    ui.ctx().copy_text(fb.to_text(&s.title));
                    s.fb_note = Some(("Copied.".into(), None));
                }
                if ui.button(RichText::new("Save as text").color(WHITE).font(text(12.0))).clicked() {
                    s.fb_note = Some(match feedback::save_text(fb, &s.title) {
                        Ok(p) => (format!("Saved to Music/Seeing Sounds: {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), Some(p)),
                        Err(e) => (e, None),
                    });
                }
                if let Some((_, Some(p))) = &s.fb_note {
                    if ui.button(RichText::new("Show file").color(WHITE).font(text(12.0))).clicked() {
                        midi::reveal(p);
                    }
                }
                if ui.button(RichText::new("New take").color(WHITE).font(text(12.0))).clicked() {
                    if let Ok(mut g) = s.feedback.lock() {
                        *g = Status::Idle;
                    }
                    s.fb_note = None;
                }
            });
            if let Some((msg, _)) = &s.fb_note {
                ui.label(RichText::new(msg).font(text(10.5)).color(MUTED));
            }
            return;
        }

        // 1. Record a take.
        ui.label(RichText::new("1  RECORD A TAKE").font(text(10.0)).color(MUTED));
        ui.horizontal(|ui| {
            if recording {
                let t = ui.input(|i| i.time) as f32;
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 5.0, alpha(RED, 0.55 + 0.45 * (t * 4.0).sin().abs()));
                ui.label(RichText::new(format!("Recording {}", mmss(r.rec_seconds.load(Ordering::Relaxed) as f64))).font(text(13.0)).color(WHITE));
                if ui.button(RichText::new("Stop").color(WHITE).font(text(12.0))).clicked() {
                    r.rec_armed.store(false, Ordering::Relaxed);
                }
            } else if armed {
                ui.label(RichText::new("Armed: press play in FL from the top of the song.").font(text(12.0)).color(WHITE));
                if ui.button(RichText::new("Cancel").color(WHITE).font(text(12.0))).clicked() {
                    r.rec_armed.store(false, Ordering::Relaxed);
                }
            } else {
                let label = if take.is_some() { "● Record again" } else { "● Record a take" };
                if ui.add(egui::Button::new(RichText::new(label).color(WHITE).font(text(12.0))).fill(if take.is_some() { CARD } else { RED })).clicked() {
                    r.rec_armed.store(true, Ordering::Relaxed);
                }
                if let Some(sec) = take {
                    ui.label(RichText::new(format!("Take ready · {}", mmss(sec))).font(text(12.0)).color(WHITE));
                }
            }
        });
        let hint = if recording {
            "Recording stops when playback stops."
        } else if playing && armed {
            "Starting…"
        } else {
            "Put Seeing Sounds on the master and play the whole song once."
        };
        ui.label(RichText::new(hint).font(text(10.5)).color(MUTED));

        // 2. Words.
        ui.add_space(8.0);
        ui.label(RichText::new("2  TELL IT ABOUT THE SONG (OPTIONAL)").font(text(10.0)).color(MUTED));
        ui.add(egui::TextEdit::singleline(&mut s.title).hint_text("Song title").desired_width(f32::INFINITY).font(text(12.0)));
        ui.add(egui::TextEdit::multiline(&mut s.lyrics).hint_text("Lyrics (helps it check what it hears)").desired_rows(3).desired_width(f32::INFINITY).font(text(12.0)));
        ui.add(egui::TextEdit::singleline(&mut s.notes).hint_text("Anything you want it to focus on?").desired_width(f32::INFINITY).font(text(12.0)));

        // 3. Send.
        ui.add_space(8.0);
        ui.label(RichText::new("3  GET FEEDBACK").font(text(10.0)).color(MUTED));
        match &status {
            Status::Sending(since) => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().color(PINK));
                    ui.label(RichText::new(format!("Listening… {} · this takes a minute or two", mmss(since.elapsed().as_secs_f64()))).font(text(12.0)).color(WHITE));
                });
            }
            _ => {
                let ready = take.is_some() && !recording;
                let b = egui::Button::new(RichText::new("Get detailed feedback").color(WHITE).font(text(12.0))).fill(if ready { PINK } else { CARD });
                if ui.add_enabled(ready, b).clicked() {
                    if let Some(t) = r.take.lock().ok().and_then(|t| t.clone()) {
                        feedback::send(t, s.title.clone(), s.lyrics.clone(), s.notes.clone(), s.feedback.clone());
                    }
                }
                if let Status::Failed(e) = &status {
                    ui.label(RichText::new(e).font(text(11.0)).color(RED));
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label(RichText::new("Your take, title, lyrics and notes go to Seeing Sounds and Google's Gemini API, and are deleted after. ").font(text(10.0)).color(DIM));
            if ui.link(RichText::new("Privacy").font(text(10.0)).color(MUTED)).clicked() {
                feedback::open_url(&format!("{}/privacy/#ai-song-feedback", feedback::server()));
            }
        });
    });
}

pub fn create(state: Arc<EguiState>, r: Arc<Readings>) -> Option<Box<dyn Editor>> {
    create_egui_editor(state, UiState::default(), |ctx, s| setup(ctx, s), move |ctx, _setter, s| draw(ctx, &r, s))
}

pub fn setup(ctx: &egui::Context, s: &mut UiState) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("archivo".into(), Arc::new(egui::FontData::from_static(FONT_TEXT)));
    fonts.font_data.insert("archivo-display".into(), Arc::new(egui::FontData::from_static(FONT_DISPLAY)));
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "archivo".into());
    let fallback = prop.clone();
    let mut disp = vec!["archivo-display".to_string()];
    disp.extend(fallback);
    fonts.families.insert(FontFamily::Name("display".into()), disp);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BLACK;
    v.extreme_bg_color = CARD;
    v.selection.bg_fill = alpha(PINK, 0.45);
    v.selection.stroke = Stroke::new(1.0_f32, PINK);
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, EDGE);
    v.widgets.hovered.weak_bg_fill = mix(CARD, PINK, 0.25);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PINK);
    v.widgets.active.weak_bg_fill = mix(CARD, PINK, 0.45);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.corner_radius = egui::CornerRadius::same(18);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|st| st.spacing.button_padding = Vec2::new(14.0, 7.0));
    s.logo = logo_image().map(|img| ctx.load_texture("ss-mark", img, egui::TextureOptions::LINEAR));
}

pub fn draw(ctx: &egui::Context, r: &Readings, s: &mut UiState) {
    // About 30 frames a second, for the visualizer.
    ctx.request_repaint_after(Duration::from_millis(30));
    let playing = r.host_playing.load(Ordering::Relaxed);
    let bpb = r.beats_per_bar.load(Ordering::Relaxed).max(1);
    let pos = r.pos().filter(|_| playing);
    // 1 on each beat, fading to 0 before the next: drives the pulses.
    let pulse = pos.map_or(0.0, |b| (1.0 - b.fract() as f32).powi(3));
    // Fonts set in `setup` take effect from the next frame; until then the big
    // readings use the regular family.
    let named = FontFamily::Name("display".into());
    let family = if ctx.fonts(|f| f.families().contains(&named)) { named } else { FontFamily::Proportional };
    let display = |size: f32| FontId::new(size, family.clone());

    egui::CentralPanel::default().frame(egui::Frame::new().fill(BLACK).inner_margin(18.0)).show(ctx, |ui| {
        let full = ui.available_width();
        let win = ui.max_rect().expand(18.0);
        // Ambient light: the mark's colors glowing in from the corners.
        let level = s.vis.iter().take(6).sum::<f32>() / 6.0;
        glow(ui.painter(), win.left_top() + Vec2::new(40.0, 30.0), 260.0, RED, 0.07 + 0.07 * level);
        glow(ui.painter(), win.right_bottom() - Vec2::new(30.0, 60.0), 300.0, PINK, 0.08 + 0.06 * pulse);

        // Header: the SS mark, the visualizer, and a live dot.
        let (head, _) = ui.allocate_exact_size(Vec2::new(full, 52.0), egui::Sense::hover());
        if let Some(t) = &s.logo {
            let logo = Rect::from_min_size(head.left_top() + Vec2::new(0.0, 2.0), Vec2::splat(48.0));
            ui.painter().image(t.id(), logo, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        for (v, a) in s.vis.iter_mut().zip(&r.spectrum) {
            let target = a.load(Ordering::Relaxed);
            // Quick to rise, slow to fall, like a meter.
            *v += (target - *v) * if target > *v { 0.55 } else { 0.12 };
        }
        let vis = Rect::from_min_max(Pos2::new(head.left() + 64.0, head.top() + 4.0), Pos2::new(head.right() - 66.0, head.bottom() - 4.0));
        visualizer(ui.painter(), vis, &s.vis);
        let p = ui.painter();
        let dot = Pos2::new(head.right() - 50.0, head.center().y);
        if playing {
            p.circle_filled(dot, 4.0 + 5.0 * pulse, alpha(PINK, 0.35 * pulse));
        }
        p.circle_filled(dot, 4.0, if playing { PINK } else { EDGE });
        p.text(dot + Vec2::new(10.0, 0.0), egui::Align2::LEFT_CENTER, if playing { "LIVE" } else { "PAUSED" },
            text(10.0), if playing { WHITE } else { MUTED });
        ui.add_space(8.0);
        tabs(ui, s, r);
        ui.add_space(10.0);

        if s.tab == Tab::Live {
            // Key, tempo and chord cards.
            let packed_key = r.key.load(Ordering::Relaxed);
            let key = key_label(packed_key);
            let heard = r.heard_seconds.load(Ordering::Relaxed);
            let bpm = r.bpm.load(Ordering::Relaxed);
            let host = r.host_bpm.load(Ordering::Relaxed);
            let packed_chord = r.chord.load(Ordering::Relaxed);
            let chord = chord_label(packed_chord);
            let gap = 10.0;
            let cw = (full - 2.0 * gap) / 3.0;
            let (row, _) = ui.allocate_exact_size(Vec2::new(full, 104.0), egui::Sense::hover());
            let cell = |i: f32| Rect::from_min_size(row.left_top() + Vec2::new(i * (cw + gap), 0.0), Vec2::new(cw, row.height()));
            let p = ui.painter();

            let k = card(p, cell(0.0), "KEY");
            match (&key, packed_key) {
                (Some(_), pk) => {
                    let note = crate::analysis::NOTES[(pk % 12) as usize];
                    let w = p.text(k.left_top() + Vec2::new(0.0, 20.0), egui::Align2::LEFT_TOP, note, display(28.0), WHITE).width();
                    p.text(k.left_top() + Vec2::new(w + 6.0, 32.0), egui::Align2::LEFT_TOP, if pk >= 12 { "minor" } else { "major" }, text(13.0), PINK);
                    let alt = key_label(r.runner_up.load(Ordering::Relaxed)).unwrap_or_default();
                    let conf = r.key_confidence.load(Ordering::Relaxed);
                    // Confidence as a thin gradient bar, then the runner-up.
                    let bar = Rect::from_min_size(k.left_bottom() - Vec2::new(0.0, 20.0), Vec2::new(k.width(), 3.0));
                    p.rect_filled(bar, 1.5, EDGE);
                    gradient(p, Rect::from_min_size(bar.min, Vec2::new(bar.width() * conf.clamp(0.0, 1.0), 3.0)), 1.0);
                    p.text(k.left_bottom(), egui::Align2::LEFT_BOTTOM, format!("{:.0}% · or {alt}", conf * 100.0), text(9.5), MUTED);
                }
                _ => {
                    let msg = if heard < MIN_SECONDS as f32 { format!("listening… {heard:.0}/{MIN_SECONDS:.0}s") } else { "no clear key".into() };
                    p.text(k.left_top() + Vec2::new(0.0, 30.0), egui::Align2::LEFT_TOP, msg, text(12.0), MUTED);
                }
            }

            let t = card(p, cell(1.0), "TEMPO");
            if bpm > 0.0 {
                let whole = format!("{}", bpm.trunc() as i32);
                let w = p.text(t.left_top() + Vec2::new(0.0, 20.0), egui::Align2::LEFT_TOP, &whole, display(28.0), WHITE).width();
                p.text(t.left_top() + Vec2::new(w + 2.0, 32.0), egui::Align2::LEFT_TOP, format!(".{:02}", ((bpm.fract() * 100.0).round() as i32).min(99)), text(13.0), MUTED);
            } else {
                p.text(t.left_top() + Vec2::new(0.0, 20.0), egui::Align2::LEFT_TOP, "—", display(28.0), DIM);
            }
            // Beat dots, following the host's playhead.
            let n = bpb.min(8) as usize;
            let beat = pos.map(|b| (b.floor() as i64).rem_euclid(bpb as i64) as usize);
            for i in 0..n {
                let c = Pos2::new(t.left() + 4.0 + i as f32 * 12.0, t.bottom() - 26.0);
                let on = beat == Some(i);
                if on {
                    p.circle_filled(c, 3.0 + 4.0 * pulse, alpha(if i == 0 { RED } else { PINK }, 0.4 * pulse));
                }
                p.circle_filled(c, 3.0, if on { if i == 0 { RED } else { PINK } } else { EDGE });
            }
            if host > 0.0 {
                let m = tempo_match(bpm, host);
                let c = if m == "matches the session" { MUTED } else if m.is_empty() { DIM } else { PINK };
                let line = if m.is_empty() { format!("session {host:.2}") } else { format!("session {host:.0} · {}", m.replace(" the session", "").replace("the session ", "")) };
                p.text(t.left_bottom(), egui::Align2::LEFT_BOTTOM, line, text(9.5), c);
            }

            let c = card(p, cell(2.0), "CHORD");
            let cc = c.left_top() + Vec2::new(0.0, 20.0);
            match &chord {
                Some(name) => {
                    let gal = p.layout_no_wrap(name.clone(), display(28.0), PINK);
                    glow(p, cc + gal.size() / 2.0, gal.size().x.max(40.0), PINK, 0.10 + 0.12 * pulse);
                    p.galley(cc, gal, PINK);
                }
                None => {
                    p.text(cc, egui::Align2::LEFT_TOP, "—", display(28.0), DIM);
                }
            }
            let tones = Chord::unpack(packed_chord).map(|c| c.pitch_classes()).unwrap_or_default();
            let names: Vec<&str> = tones.iter().map(|&pc| crate::analysis::NOTES[pc]).collect();
            p.text(c.left_bottom(), egui::Align2::LEFT_BOTTOM, names.join(" · "), text(9.5), MUTED);
            ui.add_space(12.0);

            // Piano: the key's scale and the chord's notes.
            for pc in 0..12 {
                let target = if tones.contains(&pc) { 1.0 } else { 0.0 };
                s.keys[pc] += (target - s.keys[pc]) * 0.25;
            }
            let (pr, _) = ui.allocate_exact_size(Vec2::new(full, 64.0), egui::Sense::hover());
            let scale = scale_of(packed_key);
            piano(ui.painter(), pr, &scale, (0..24).contains(&packed_key).then(|| (packed_key % 12) as usize), &s.keys);
            ui.add_space(12.0);

            // Level meter: the gradient, as wide as the level.
            let (meter, _) = ui.allocate_exact_size(Vec2::new(full, 3.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(meter, 1.5, EDGE);
            let lv = ((util::gain_to_db(r.level.load(Ordering::Relaxed)) + 60.0) / 60.0).clamp(0.0, 1.0);
            if lv > 0.0 {
                let fill = Rect::from_min_size(meter.left_top(), Vec2::new(full * lv, meter.height()));
                p.rect_filled(fill.expand(2.0), 3.0, alpha(PINK, 0.15));
                gradient(p, fill, 1.0);
            }
            ui.add_space(14.0);

            // The strip: the last bars up to the playhead, each with its chord, glowing
            // red to pink with loudness relative to the loudest bar mapped so far.
            let bars = r.bar_list();
            let now_bar = pos.map(|p| (p / bpb as f64).floor() as i64);
            let last = now_bar.or(bars.last().map(|b| b.0)).unwrap_or(0).max(STRIP_BARS - 1);
            let loudest = bars.iter().map(|b| b.2).fold(0.0, f64::max);
            let (lab, _) = ui.allocate_exact_size(Vec2::new(full, 12.0), egui::Sense::hover());
            ui.painter().text(lab.left_top(), egui::Align2::LEFT_TOP, "BARS", text(9.5), MUTED);
            ui.add_space(4.0);
            let bw = (full - 6.0 * (STRIP_BARS - 1) as f32) / STRIP_BARS as f32;
            let (strip, _) = ui.allocate_exact_size(Vec2::new(full, 56.0), egui::Sense::hover());
            let p = ui.painter();
            for (n, i) in ((last - STRIP_BARS + 1)..=last).enumerate() {
                let rect = Rect::from_min_size(strip.left_top() + Vec2::new(n as f32 * (bw + 6.0), 0.0), Vec2::new(bw, strip.height()));
                let b = bars.iter().find(|b| b.0 == i);
                let e = b.map_or(0.0, |b| if loudest > 0.0 { (b.2 / loudest) as f32 } else { 0.0 });
                let hue = mix(RED, PINK, n as f32 / (STRIP_BARS - 1) as f32);
                let now = now_bar == Some(i);
                if now {
                    p.rect_filled(rect.expand(3.0), 12.0, alpha(hue, 0.18 + 0.25 * pulse));
                }
                p.rect_filled(rect, 10.0, mix(CARD, hue, 0.10 + 0.55 * e * e + if now { 0.15 * pulse } else { 0.0 }));
                p.rect_stroke(rect, 10.0, Stroke::new(if now { 1.5_f32 } else { 1.0 }, if now { WHITE } else { EDGE }), egui::StrokeKind::Inside);
                p.text(rect.left_top() + Vec2::new(7.0, 6.0), egui::Align2::LEFT_TOP, format!("{}", i + 1), text(8.5), if now { WHITE } else { DIM });
                let label = b.and_then(|b| b.1).map(|c| c.label()).unwrap_or_default();
                p.text(rect.center() + Vec2::new(0.0, 6.0), egui::Align2::CENTER_CENTER, label, text(14.0), WHITE);
            }
            ui.add_space(14.0);

            ui.horizontal(|ui| {
                let save = egui::Button::new(RichText::new("Save chords as MIDI").color(WHITE).font(text(12.0))).fill(PINK);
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
                if ui.button(RichText::new("Clear bars").color(WHITE).font(text(12.0))).clicked() {
                    r.clear_bars.store(true, Ordering::Relaxed);
                    s.saved = None;
                }
                if let Some((_, Some(path))) = &s.saved {
                    if ui.button(RichText::new("Show file").color(WHITE).font(text(12.0))).clicked() {
                        midi::reveal(path);
                    }
                }
            });
            ui.add_space(2.0);
            if let Some((msg, path)) = &s.saved {
                ui.label(RichText::new(msg).font(text(10.5)).color(if path.is_some() { MUTED } else { RED }));
            } else if !playing {
                ui.label(RichText::new("Press play — the bars fill in as the song plays.").font(text(10.5)).color(MUTED));
            }

        } else {
            feedback_view(ui, r, s, playing);
        }

        // Footer, pinned to the bottom.
        let bottom = ui.max_rect().bottom();
        let mid = ui.max_rect().center().x;
        let p = ui.painter();
        let f = text(9.5);
        let parts = [("Built with Claude ", DIM), ("×", PINK), (" YeahMel", DIM)];
        let gals: Vec<_> = parts.iter().map(|(t, c)| p.layout_no_wrap(t.to_string(), f.clone(), *c)).collect();
        let mut cx = mid - gals.iter().map(|g| g.size().x).sum::<f32>() / 2.0;
        for g in gals {
            let w = g.size().x;
            p.galley(Pos2::new(cx, bottom - g.size().y), g, DIM);
            cx += w;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{logo_image, scale_of, tempo_match};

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

    #[test]
    fn scales() {
        assert_eq!(scale_of(1 + 12), vec![1, 3, 4, 6, 8, 9, 11]); // C# minor
        assert_eq!(scale_of(0), vec![0, 2, 4, 5, 7, 9, 11]); // C major
        assert!(scale_of(-1).is_empty());
    }
}
