//! The plug-in window: a live visualizer beside the SS mark, key / tempo /
//! chord cards, a piano lighting the key's scale and the chord being played,
//! a strip of bars with their chords and roman numerals, and saving the chords
//! as MIDI. The key can be locked or swapped to the runner-up, any bar's chord
//! corrected, bars selected by dragging and saved on their own, and the strip
//! scrolled back through the song. The window resizes from its corner. Black,
//! with the mark's red and pink as accents, set in Archivo like the web app.
//! The Song feedback tab opens with Mel's note, red on yellow like the web
//! app's: his reminder and the box that agrees to the updated terms.

use crate::analysis::{Chord, NOTES, QUALITIES};
use crate::live::{chord_label, key_label, BarInfo, Readings, BANDS, MIN_SECONDS};
use crate::feedback::{self, Status};
use crate::{consent, midi, theory};
use nih_plug::prelude::{util, Editor};
use nih_plug_egui::egui::{self, Color32, FontFamily, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, TextureHandle, UiBuilder, Vec2};
use nih_plug_egui::resizable_window::ResizableWindow;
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
// Mel's note before the suggestions: dark red on yellow (about 4.9:1), edged in
// the mark's red, as in the web app.
const NOTE_YELLOW: Color32 = Color32::from_rgb(0xff, 0xe1, 0x4d);
const NOTE_RED: Color32 = Color32::from_rgb(0xb8, 0x00, 0x10);

/// The SS mark, 128 px, decoded into a texture when the window opens.
const LOGO_PNG: &[u8] = include_bytes!("../assets/ss-mark-128.png");
/// Archivo (SIL OFL 1.1, assets/fonts/OFL.txt): regular for text, and an
/// expanded heavy cut for the big readings, as on the web app.
const FONT_TEXT: &[u8] = include_bytes!("../assets/fonts/Archivo-Regular.ttf");
const FONT_DISPLAY: &[u8] = include_bytes!("../assets/fonts/Archivo-ExpandedBlack.ttf");

/// The window's size for a new instance, and the smallest it can be dragged to.
pub const DEFAULT_SIZE: (u32, u32) = (480, 540);
pub const MIN_SIZE: (u32, u32) = (480, 520);
/// Space between bars in the strip, and the narrowest a bar gets.
const STRIP_GAP: f32 = 6.0;
const STRIP_MIN_BAR: f32 = 50.0;
/// Scrolling this far (in points) moves the strip one bar.
const SCROLL_PER_BAR: f32 = 36.0;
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

/// How many bars the strip shows at a width: as many as fit, 8 to 16.
pub fn strip_bars(width: f32) -> i64 {
    (((width + STRIP_GAP) / (STRIP_MIN_BAR + STRIP_GAP)).floor() as i64).clamp(8, 16)
}

/// The strip's last bar: the playhead's (or the last mapped) when following,
/// else where it was scrolled to, kept within the mapped bars.
pub fn strip_end(pinned: Option<i64>, live_end: i64, first_mapped: Option<i64>, n: i64) -> i64 {
    let lowest = first_mapped.map_or(n - 1, |f| (f + n - 1).max(n - 1)).min(live_end);
    pinned.map_or(live_end, |e| e.clamp(lowest, live_end))
}

/// Where a click on the key card leaves the lock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyClick {
    /// The card: lock the key shown, or unlock if locked.
    Card,
    /// The chip under it: the runner-up, or back to the reading.
    Other,
}

/// The new lock (-1 = follow the reading) after a click.
pub fn key_after_click(click: KeyClick, lock: i32, detected: i32, runner_up: i32) -> i32 {
    let valid = |k: i32| (0..24).contains(&k);
    let locked = valid(lock);
    match click {
        KeyClick::Card if locked => -1,
        KeyClick::Card => if valid(detected) { detected } else { -1 },
        KeyClick::Other => {
            let shown = if locked { lock } else { detected };
            if shown == detected && valid(runner_up) {
                runner_up
            } else if locked {
                -1
            } else {
                lock
            }
        }
    }
}

/// The chip under the key: "or B major" (the runner-up) when the reading is
/// shown, "heard D# minor" when the artist chose something else.
pub fn other_key_label(lock: i32, detected: i32, runner_up: i32) -> Option<String> {
    let locked = (0..24).contains(&lock);
    let shown = if locked { lock } else { detected };
    if shown == detected {
        key_label(runner_up).map(|k| format!("or {k}"))
    } else {
        key_label(detected).map(|k| format!("heard {k}"))
    }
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
    /// Whether the box in Mel's note is ticked; read from this computer the
    /// first time the tab opens (None until then).
    agreed: Option<bool>,
    /// Why the tick couldn't be saved, if it couldn't.
    consent_note: Option<String>,
    /// A message under the feedback (copied, saved, or an error saving).
    fb_note: Option<(String, Option<PathBuf>)>,
    /// The strip's last bar when scrolled back or held still to edit; None
    /// follows the playhead.
    pinned_end: Option<i64>,
    scroll_acc: f32,
    /// Selected bars (first, last), and where a drag started.
    selection: Option<(i64, i64)>,
    drag_anchor: Option<i64>,
    /// The bar whose chord picker is open, and the root picked in it.
    editing: Option<i64>,
    pick_root: usize,
    /// Set on the frame the picker opens: a quick tap can press and release in
    /// one frame, and that press mustn't count as a click outside it.
    picker_fresh: bool,
}

impl UiState {
    /// Selects bars and/or opens a bar's chord picker (for the preview).
    pub fn preview_strip(&mut self, selection: Option<(i64, i64)>, editing: Option<i64>) {
        self.selection = selection;
        self.editing = editing;
        if let Some(e) = editing {
            self.pinned_end = Some(e.max(7));
        }
    }

    /// Ticks or clears the box in Mel's note without saving it (for the preview).
    pub fn preview_agreed(&mut self, agreed: bool) {
        self.agreed = Some(agreed);
    }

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

/// Mel's note before any AI suggestions: his reminder, what Seeing Sounds will
/// and won't do, and the box that agrees to the updated Terms of Service and
/// Privacy Policy. Feedback stays locked until it's ticked; the tick is saved
/// on this computer.
fn focus_note(ui: &mut egui::Ui, s: &mut UiState) {
    let named = FontFamily::Name("display".into());
    let family = if ui.ctx().fonts(|f| f.families().contains(&named)) { named } else { FontFamily::Proportional };
    egui::Frame::new()
        .fill(NOTE_YELLOW)
        .stroke(Stroke::new(2.0_f32, RED))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new("BEFORE THE SUGGESTIONS").font(FontId::new(10.0, family)).color(NOTE_RED));
            ui.label(RichText::new(consent::FOCUS_REMINDER).font(text(13.5)).color(NOTE_RED));
            ui.label(RichText::new(consent::PROMISE).font(text(11.0)).color(NOTE_RED));
            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(line, 0.0, alpha(RED, 0.3));
            // The box, drawn for the yellow: white with a red edge and a red tick.
            let v = ui.visuals_mut();
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                w.bg_fill = Color32::WHITE;
                w.weak_bg_fill = Color32::WHITE;
                w.bg_stroke = Stroke::new(2.0_f32, RED);
                w.fg_stroke = Stroke::new(2.5_f32, NOTE_RED);
                w.corner_radius = egui::CornerRadius::same(4);
                w.expansion = 0.0;
            }
            v.hyperlink_color = NOTE_RED;
            let mut on = s.agreed == Some(true);
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                changed |= ui.add(egui::Checkbox::without_text(&mut on)).changed();
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.x = 0.0;
                let f = text(11.5);
                let words = |t: &str| RichText::new(t).font(f.clone()).color(NOTE_RED);
                // The words tick the box too, like a label in the web app.
                if ui.add(egui::Label::new(words("I agree to the updated ")).sense(Sense::click())).clicked() {
                    on = !on;
                    changed = true;
                }
                if ui.link(words("Terms of Service").underline()).clicked() {
                    feedback::open_url(&format!("{}{}", feedback::server(), consent::TERMS_PATH));
                }
                ui.label(words(" and "));
                if ui.link(words("Privacy Policy").underline()).clicked() {
                    feedback::open_url(&format!("{}{}", feedback::server(), consent::PRIVACY_PATH));
                }
                ui.label(words("."));
            });
            if changed {
                s.agreed = Some(on);
                s.consent_note = consent::save(on).err();
            }
            if let Some(e) = &s.consent_note {
                ui.label(RichText::new(e).font(text(10.0)).color(NOTE_RED));
            }
        });
}

fn feedback_view(ui: &mut egui::Ui, r: &Readings, s: &mut UiState, playing: bool) {
    let status = s.feedback.lock().map(|g| g.clone()).unwrap_or_default();
    let take = r.take.lock().ok().and_then(|t| t.as_ref().map(|t| t.seconds()));
    let recording = r.rec_active.load(Ordering::Relaxed);
    let armed = r.rec_armed.load(Ordering::Relaxed);
    if s.agreed.is_none() {
        s.agreed = Some(consent::agreed());
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - 22.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        // Mel's reminder comes before any suggestions, every time.
        focus_note(ui, s);
        ui.add_space(6.0);
        let agreed = s.agreed == Some(true);
        if let (Status::Done(fb), true) = (&status, agreed) {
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
            if fb.suggestions.iter().any(|g| !g.idea.trim().is_empty()) {
                heading(ui, "QUICK WRITING IDEAS");
                ui.label(RichText::new("Ideas, not lyrics. Every word is yours to write.").font(text(10.5)).color(MUTED));
                for g in &fb.suggestions {
                    let label = match g.time.trim() {
                        "" => g.label(),
                        time => format!("{} {time}", g.label()),
                    };
                    para(ui, &label, &g.idea);
                }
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
                let ready = take.is_some() && !recording && agreed;
                let b = egui::Button::new(RichText::new("Get detailed feedback").color(WHITE).font(text(12.0))).fill(if ready { PINK } else { CARD });
                if ui.add_enabled(ready, b).clicked() {
                    if let Some(t) = r.take.lock().ok().and_then(|t| t.clone()) {
                        feedback::send(t, s.title.clone(), s.lyrics.clone(), s.notes.clone(), s.feedback.clone());
                    }
                }
                if !agreed {
                    ui.label(RichText::new("Tick the box in the yellow note to turn feedback on.").font(text(10.5)).color(PINK));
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
    let window = state.clone();
    create_egui_editor(state, UiState::default(), |ctx, s| setup(ctx, s), move |ctx, _setter, s| draw(ctx, &r, s, Some(&window)))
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
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0_f32, EDGE);
    v.window_corner_radius = egui::CornerRadius::same(10);
    v.menu_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(v);
    ctx.style_mut(|st| {
        st.spacing.button_padding = Vec2::new(14.0, 7.0);
        st.spacing.tooltip_width = 300.0;
        st.interaction.tooltip_delay = 0.35;
    });
    s.logo = logo_image().map(|img| ctx.load_texture("ss-mark", img, egui::TextureOptions::LINEAR));
}

/// Draws the window. In the plug-in, `window` is the editor's saved size, and
/// a corner handle resizes it through the host; the preview passes None and
/// lets its own window resize.
pub fn draw(ctx: &egui::Context, r: &Readings, s: &mut UiState, window: Option<&EguiState>) {
    // About 30 frames a second, for the visualizer.
    ctx.request_repaint_after(Duration::from_millis(30));
    match window {
        Some(state) => {
            ResizableWindow::new("seeing-sounds")
                .min_size(Vec2::new(MIN_SIZE.0 as f32, MIN_SIZE.1 as f32))
                .show(ctx, state, |ui| body(ui, r, s));
        }
        None => {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(BLACK)).show(ctx, |ui| {
                let mut inner = ui.new_child(UiBuilder::new().max_rect(ui.max_rect()).layout(*ui.layout()));
                body(&mut inner, r, s);
            });
        }
    }
}

/// A small rounded pill with text, clickable: the key's runner-up, the strip's
/// arrows. Returns its response.
fn chip(ui: &mut egui::Ui, at: Pos2, anchor: egui::Align2, label: &str, id: &str, on: bool) -> egui::Response {
    let gal = ui.painter().layout_no_wrap(label.to_string(), text(9.5), WHITE);
    let size = gal.size() + Vec2::new(12.0, 5.0);
    let rect = anchor.anchor_size(at, size);
    let resp = ui.interact(rect, Id::new(id), Sense::click());
    let fill = if on {
        mix(CARD, PINK, 0.55)
    } else if resp.hovered() {
        mix(CARD, PINK, 0.3)
    } else {
        mix(CARD, EDGE, 0.8)
    };
    let p = ui.painter();
    p.rect_filled(rect, size.y / 2.0, fill);
    p.galley(rect.center() - gal.size() / 2.0, gal, if on || resp.hovered() { WHITE } else { MUTED });
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// A hover hint in the window's style.
fn hint(resp: egui::Response, body: impl Into<String>) -> egui::Response {
    let body = body.into();
    resp.on_hover_ui(|ui| {
        ui.label(RichText::new(body).font(text(11.0)).color(WHITE));
    })
}

/// A compact button for the chord picker and key menu.
fn small_button(ui: &mut egui::Ui, label: impl Into<String>, on: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(label.into()).font(text(11.0)).color(WHITE))
        .fill(if on { mix(CARD, PINK, 0.6) } else { mix(CARD, EDGE, 0.7) })
        .corner_radius(8.0);
    ui.add(b)
}

/// A padlock, drawn: shackle and body.
fn padlock(p: &egui::Painter, at: Pos2, c: Color32) {
    let body = Rect::from_min_size(at + Vec2::new(-4.0, -1.0), Vec2::new(8.0, 6.0));
    p.rect_filled(body, 1.5, c);
    let pts: Vec<Pos2> = (0..=10)
        .map(|i| {
            let t = std::f32::consts::PI * i as f32 / 10.0;
            at + Vec2::new(-2.6 * t.cos(), -1.0 - 3.2 * t.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.4_f32, c)));
}

fn body(ui: &mut egui::Ui, r: &Readings, s: &mut UiState) {
    let ctx = ui.ctx().clone();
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

    let win = ui.max_rect();
    let mut inner = ui.new_child(UiBuilder::new().max_rect(win.shrink(18.0)).layout(*ui.layout()));
    let ui = &mut inner;
    {
        let full = ui.available_width();
        // Ambient light: the mark's colors glowing in from the corners.
        let level = s.vis.iter().take(6).sum::<f32>() / 6.0;
        glow(ui.painter(), win.left_top() + Vec2::new(40.0, 30.0), 260.0, RED, 0.07 + 0.07 * level);
        glow(ui.painter(), win.right_bottom() - Vec2::new(30.0, 60.0), 300.0, PINK, 0.08 + 0.06 * pulse);

        // Header: the SS mark, the visualizer, and a live dot.
        let (head, _) = ui.allocate_exact_size(Vec2::new(full, 52.0), Sense::hover());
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
            live_view(ui, r, s, pos, pulse, bpb, playing, &display);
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
    }
}

#[allow(clippy::too_many_arguments)]
fn live_view(
    ui: &mut egui::Ui,
    r: &Readings,
    s: &mut UiState,
    pos: Option<f64>,
    pulse: f32,
    bpb: u32,
    playing: bool,
    display: &dyn Fn(f32) -> FontId,
) {
    let full = ui.available_width();
    // Height beyond the smallest window goes to the piano and the strip.
    let extra = (ui.available_height() - 392.0).max(0.0);
    let detected = r.key.load(Ordering::Relaxed);
    let runner_up = r.runner_up.load(Ordering::Relaxed);
    let lock = r.key_lock.load(Ordering::Relaxed);
    let locked = (0..24).contains(&lock);
    let shown_key = r.chosen_key();
    let heard = r.heard_seconds.load(Ordering::Relaxed);
    let bpm = r.bpm.load(Ordering::Relaxed);
    let host = r.host_bpm.load(Ordering::Relaxed);
    let packed_chord = r.chord.load(Ordering::Relaxed);
    let chord = chord_label(packed_chord);
    let gap = 10.0;
    let cw = (full - 2.0 * gap) / 3.0;
    let (row, _) = ui.allocate_exact_size(Vec2::new(full, 104.0), Sense::hover());
    let cell = |i: f32| Rect::from_min_size(row.left_top() + Vec2::new(i * (cw + gap), 0.0), Vec2::new(cw, row.height()));

    // Key: the chosen key, locked or following the reading. Click to lock or
    // unlock; the chip swaps to the runner-up; right-click picks any key.
    let kr = cell(0.0);
    let key_resp = ui.interact(kr, Id::new("key-card"), Sense::click());
    let k = card(ui.painter(), kr, "KEY");
    let p = ui.painter().clone();
    if key_resp.hovered() {
        p.rect_stroke(kr, 12.0, Stroke::new(1.0_f32, alpha(PINK, 0.6)), egui::StrokeKind::Inside);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let tag = Pos2::new(kr.right() - 14.0, kr.top() + 12.0);
    if locked {
        let w = p.text(tag, egui::Align2::RIGHT_TOP, "LOCKED", text(9.0), PINK).width();
        padlock(&p, Pos2::new(tag.x - w - 9.0, tag.y + 4.5), PINK);
    } else {
        p.text(tag, egui::Align2::RIGHT_TOP, "AUTO", text(9.0), DIM);
    }
    let conf = r.key_confidence.load(Ordering::Relaxed);
    if (0..24).contains(&shown_key) {
        let note = NOTES[(shown_key % 12) as usize];
        let w = p.text(k.left_top() + Vec2::new(0.0, 20.0), egui::Align2::LEFT_TOP, note, display(28.0), WHITE).width();
        p.text(k.left_top() + Vec2::new(w + 6.0, 32.0), egui::Align2::LEFT_TOP, if shown_key >= 12 { "minor" } else { "major" }, text(13.0), PINK);
    } else {
        let msg = if heard < MIN_SECONDS as f32 { format!("listening… {heard:.0}/{MIN_SECONDS:.0}s") } else { "no clear key".into() };
        p.text(k.left_top() + Vec2::new(0.0, 30.0), egui::Align2::LEFT_TOP, msg, text(12.0), MUTED);
    }
    let mut other_resp = None;
    if (0..24).contains(&detected) {
        // The reading's confidence as a thin gradient bar, then the other key.
        let bar = Rect::from_min_size(k.left_bottom() - Vec2::new(0.0, 22.0), Vec2::new(k.width(), 3.0));
        p.rect_filled(bar, 1.5, EDGE);
        gradient(&p, Rect::from_min_size(bar.min, Vec2::new(bar.width() * conf.clamp(0.0, 1.0), 3.0)), 1.0);
        let w = p.text(k.left_bottom() + Vec2::new(0.0, 1.0), egui::Align2::LEFT_BOTTOM, format!("{:.0}%", conf * 100.0), text(9.5), MUTED).width();
        if let Some(other) = other_key_label(lock, detected, runner_up) {
            other_resp = Some(chip(ui, k.left_bottom() + Vec2::new(w + 5.0, 3.0), egui::Align2::LEFT_BOTTOM, &other, "key-other", false));
        }
    }
    let key_hint = theory::key_hint(detected, conf, runner_up, r.runner_up_confidence.load(Ordering::Relaxed), lock);
    if let Some(o) = other_resp {
        let tip = if other_key_label(lock, detected, runner_up).is_some_and(|l| l.starts_with("heard")) {
            "Follow the reading again."
        } else {
            "Use the runner-up key instead (locks it)."
        };
        if hint(o, tip).clicked() {
            r.key_lock.store(key_after_click(KeyClick::Other, lock, detected, runner_up), Ordering::Relaxed);
        }
    }
    let key_resp = hint(key_resp, key_hint);
    if key_resp.clicked() {
        r.key_lock.store(key_after_click(KeyClick::Card, lock, detected, runner_up), Ordering::Relaxed);
    }
    key_resp.context_menu(|ui| key_menu(ui, r, shown_key, locked));

    let t = card(&p, cell(1.0), "TEMPO");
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

    // Chord now, with its roman numeral in the chosen key.
    let cr = cell(2.0);
    let c = card(&p, cr, "CHORD");
    let cc = c.left_top() + Vec2::new(0.0, 20.0);
    let now_chord = Chord::unpack(packed_chord);
    match &chord {
        Some(name) => {
            let gal = p.layout_no_wrap(name.clone(), display(28.0), PINK);
            let gw = gal.size();
            glow(&p, cc + gw / 2.0, gw.x.max(40.0), PINK, 0.10 + 0.12 * pulse);
            p.galley(cc, gal, PINK);
            if let Some(num) = now_chord.and_then(|ch| theory::numeral(&ch, shown_key)) {
                p.text(cc + Vec2::new(gw.x + 6.0, 12.0), egui::Align2::LEFT_TOP, num, text(13.0), WHITE);
            }
        }
        None => {
            p.text(cc, egui::Align2::LEFT_TOP, "—", display(28.0), DIM);
        }
    }
    let tones = now_chord.map(|c| c.pitch_classes()).unwrap_or_default();
    let names: Vec<&str> = tones.iter().map(|&pc| NOTES[pc]).collect();
    p.text(c.left_bottom(), egui::Align2::LEFT_BOTTOM, names.join(" · "), text(9.5), MUTED);
    let chord_resp = ui.interact(cr, Id::new("chord-card"), Sense::hover());
    hint(chord_resp, chord_tip(now_chord, shown_key));
    ui.add_space(12.0);

    // Piano: the chosen key's scale and the chord's notes.
    for pc in 0..12 {
        let target = if tones.contains(&pc) { 1.0 } else { 0.0 };
        s.keys[pc] += (target - s.keys[pc]) * 0.25;
    }
    let (pr, _) = ui.allocate_exact_size(Vec2::new(full, 64.0 + (extra * 0.45).min(90.0)), Sense::hover());
    let scale = scale_of(shown_key);
    piano(ui.painter(), pr, &scale, (0..24).contains(&shown_key).then(|| (shown_key % 12) as usize), &s.keys);
    ui.add_space(12.0);

    // Level meter: the gradient, as wide as the level.
    let (meter, _) = ui.allocate_exact_size(Vec2::new(full, 3.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(meter, 1.5, EDGE);
    let lv = ((util::gain_to_db(r.level.load(Ordering::Relaxed)) + 60.0) / 60.0).clamp(0.0, 1.0);
    if lv > 0.0 {
        let fill = Rect::from_min_size(meter.left_top(), Vec2::new(full * lv, meter.height()));
        p.rect_filled(fill.expand(2.0), 3.0, alpha(PINK, 0.15));
        gradient(p, fill, 1.0);
    }
    ui.add_space(12.0);

    strip_view(ui, r, s, pos, pulse, bpb, playing, shown_key, (extra * 0.35).min(60.0));
}

/// The chord card's hover hint.
fn chord_tip(c: Option<Chord>, key: i32) -> String {
    let Some(c) = c else {
        return "The chord in the last 2 seconds. Read from the audio, so vocals and 808 overtones can add notes: a guide, not a transcription.".into();
    };
    match (theory::numeral(&c, key), theory::key_name(key), theory::function_hint(&c, key)) {
        (Some(n), Some(k), Some(f)) => format!("{} is {n} in {k}. {f}\n\n{}", c.label(), theory::NUMERAL_HINT),
        _ => format!("{} (no key yet, so no roman numeral).", c.label()),
    }
}

/// Right-click on the key card: follow the reading, or pick any of the 24 keys.
fn key_menu(ui: &mut egui::Ui, r: &Readings, shown: i32, locked: bool) {
    ui.spacing_mut().button_padding = Vec2::new(6.0, 3.0);
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
    if small_button(ui, "Follow the reading", !locked).clicked() {
        r.key_lock.store(-1, Ordering::Relaxed);
        ui.close_menu();
    }
    for (minor, label) in [(false, "MAJOR"), (true, "MINOR")] {
        ui.label(RichText::new(label).font(text(9.0)).color(MUTED));
        ui.horizontal(|ui| {
            for (t, note) in NOTES.iter().enumerate() {
                let k = t as i32 + if minor { 12 } else { 0 };
                if small_button(ui, *note, locked && shown == k).clicked() {
                    r.key_lock.store(k, Ordering::Relaxed);
                    ui.close_menu();
                }
            }
        });
    }
}

/// The strip: bars with their chords and numerals, glowing red to pink with
/// loudness. Drag to select, click to correct a chord, scroll to go back.
#[allow(clippy::too_many_arguments)]
fn strip_view(ui: &mut egui::Ui, r: &Readings, s: &mut UiState, pos: Option<f64>, pulse: f32, bpb: u32, playing: bool, key: i32, grow: f32) {
    let full = ui.available_width();
    let n = strip_bars(full);
    let bars = r.bar_list();
    let now_bar = pos.map(|p| (p / bpb as f64).floor() as i64);
    let live_end = now_bar.or(bars.last().map(|b| b.index)).unwrap_or(0).max(n - 1);
    let first_mapped = bars.first().map(|b| b.index);
    let mut end = strip_end(s.pinned_end, live_end, first_mapped, n);
    let loudest = bars.iter().map(|b| b.energy).fold(0.0, f64::max);

    // Label row: BARS, the range, and the scroll controls.
    let (lab, _) = ui.allocate_exact_size(Vec2::new(full, 16.0), Sense::hover());
    ui.painter().text(lab.left_center(), egui::Align2::LEFT_CENTER, "BARS", text(9.5), MUTED);
    let following = s.pinned_end.is_none();
    let live = chip(ui, lab.right_center(), egui::Align2::RIGHT_CENTER, if following { "FOLLOWING" } else { "BACK TO NOW" }, "strip-live", following);
    let live = hint(live, "Follow the playhead. Scrolling, selecting or editing holds the strip still.");
    if live.clicked() {
        s.pinned_end = None;
        end = live_end;
    }
    let fwd = chip(ui, Pos2::new(live.rect.left() - 6.0, lab.center().y), egui::Align2::RIGHT_CENTER, "›", "strip-fwd", false);
    let back = chip(ui, Pos2::new(fwd.rect.left() - 4.0, lab.center().y), egui::Align2::RIGHT_CENTER, "‹", "strip-back", false);
    let start = end - n + 1;
    ui.painter().text(
        Pos2::new(back.rect.left() - 8.0, lab.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{}–{}", start + 1, end + 1),
        text(9.5),
        DIM,
    );
    let mut step: i64 = 0;
    if hint(back, format!("Back {n} bars")).clicked() {
        step -= n;
    }
    if hint(fwd, format!("Forward {n} bars")).clicked() {
        step += n;
    }
    ui.add_space(4.0);

    let bw = (full - STRIP_GAP * (n - 1) as f32) / n as f32;
    let (strip, _) = ui.allocate_exact_size(Vec2::new(full, 58.0 + grow), Sense::hover());
    let resp = ui.interact(strip, Id::new("strip"), Sense::click_and_drag());
    let bar_at = |x: f32| start + (((x - strip.left()) / (bw + STRIP_GAP)).floor() as i64).clamp(0, n - 1);

    // Scrolling: wheel up or swipe right goes back in the song.
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta);
        s.scroll_acc += d.x + d.y;
        while s.scroll_acc >= SCROLL_PER_BAR {
            s.scroll_acc -= SCROLL_PER_BAR;
            step -= 1;
        }
        while s.scroll_acc <= -SCROLL_PER_BAR {
            s.scroll_acc += SCROLL_PER_BAR;
            step += 1;
        }
    } else {
        s.scroll_acc = 0.0;
    }
    if step != 0 {
        let e = strip_end(Some(end + step), live_end, first_mapped, n);
        s.pinned_end = if e >= live_end && step > 0 { None } else { Some(e) };
        end = e;
    }
    let start = end - n + 1;

    // Selecting: drag across bars; shift-click extends. Clicking opens the picker.
    let pointer_bar = |p: Option<Pos2>| p.map(|p| bar_at(p.x));
    if resp.drag_started() {
        let origin = ui.input(|i| i.pointer.press_origin());
        s.drag_anchor = pointer_bar(origin);
        s.editing = None;
        s.pinned_end = Some(end);
    }
    if resp.dragged() {
        if let (Some(a), Some(b)) = (s.drag_anchor, pointer_bar(resp.interact_pointer_pos())) {
            s.selection = Some((a.min(b), a.max(b)));
        }
    }
    if resp.drag_stopped() {
        s.drag_anchor = None;
    }
    if resp.clicked() {
        if let Some(b) = pointer_bar(resp.interact_pointer_pos()) {
            if ui.input(|i| i.modifiers.shift) {
                let a = s.selection.map_or(b, |(x, y)| if b < x { y } else { x });
                s.selection = Some((a.min(b), a.max(b)));
            } else {
                s.editing = Some(b);
                s.picker_fresh = true;
                s.pick_root = bars.iter().find(|x| x.index == b).and_then(|x| x.chord).map_or(
                    if (0..24).contains(&key) { (key % 12) as usize } else { 0 },
                    |c| c.root,
                );
            }
            s.pinned_end = Some(end);
        }
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        if s.editing.is_some() {
            s.editing = None;
        } else {
            s.selection = None;
        }
    }

    let p = ui.painter();
    for (col, i) in (start..=end).enumerate() {
        let rect = Rect::from_min_size(strip.left_top() + Vec2::new(col as f32 * (bw + STRIP_GAP), 0.0), Vec2::new(bw, strip.height()));
        let b = bars.iter().find(|b| b.index == i);
        let e = b.map_or(0.0, |b| if loudest > 0.0 { (b.energy / loudest) as f32 } else { 0.0 });
        let hue = mix(RED, PINK, col as f32 / (n - 1) as f32);
        let now = now_bar == Some(i);
        let selected = s.selection.is_some_and(|(a, z)| (a..=z).contains(&i));
        let editing = s.editing == Some(i);
        if now {
            p.rect_filled(rect.expand(3.0), 12.0, alpha(hue, 0.18 + 0.25 * pulse));
        }
        p.rect_filled(rect, 10.0, mix(CARD, hue, 0.10 + 0.55 * e * e + if now { 0.15 * pulse } else { 0.0 }));
        if selected {
            p.rect_filled(rect, 10.0, alpha(PINK, 0.22));
        }
        let (sw, sc) = if editing {
            (2.0_f32, WHITE)
        } else if selected {
            (1.5, PINK)
        } else if now {
            (1.5, WHITE)
        } else {
            (1.0, EDGE)
        };
        p.rect_stroke(rect, 10.0, Stroke::new(sw, sc), egui::StrokeKind::Inside);
        p.text(rect.left_top() + Vec2::new(7.0, 6.0), egui::Align2::LEFT_TOP, format!("{}", i + 1), text(8.5), if now || selected { WHITE } else { DIM });
        if b.is_some_and(|b| b.edited) {
            // Set by hand.
            p.circle_filled(rect.right_top() + Vec2::new(-8.0, 9.0), 2.5, PINK);
        }
        if let Some(c) = b.and_then(|b| b.chord) {
            p.text(rect.center() + Vec2::new(0.0, 2.0), egui::Align2::CENTER_CENTER, c.label(), text(14.0), WHITE);
            if let Some(num) = theory::numeral(&c, key) {
                p.text(rect.center_bottom() - Vec2::new(0.0, 6.0), egui::Align2::CENTER_BOTTOM, num, text(9.5), mix(MUTED, PINK, 0.35));
            }
        } else if b.is_some_and(|b| b.edited) {
            p.text(rect.center() + Vec2::new(0.0, 2.0), egui::Align2::CENTER_CENTER, "rest", text(11.0), MUTED);
        }
    }

    // Hover: what the bar holds, its numeral, and what to do.
    if resp.hovered() && s.editing.is_none() && !resp.dragged() {
        if let Some(i) = pointer_bar(resp.hover_pos()) {
            let b = bars.iter().find(|b| b.index == i);
            let mut tip = format!("Bar {}", i + 1);
            match b.and_then(|b| b.chord) {
                Some(c) => {
                    tip += &format!(": {}", c.label());
                    if let (Some(num), Some(k)) = (theory::numeral(&c, key), theory::key_name(key)) {
                        tip += &format!(", {num} in {k}.");
                        if let Some(f) = theory::function_hint(&c, key) {
                            tip += &format!(" {f}");
                        }
                    }
                }
                None => tip += ": no chord.",
            }
            if let Some(b) = b.filter(|b| b.edited) {
                tip += &format!("\n\nYou set this bar (heard: {}).", b.heard.map_or("nothing".into(), |h| h.label()));
            }
            tip += "\n\nClick to change the chord. Drag to select bars, shift-click to extend. Scroll for older bars.";
            hint(resp, tip);
        }
    }

    if let Some(i) = s.editing {
        chord_picker(ui, r, s, i, key, strip);
    }
    ui.add_space(12.0);

    // Saving: the selection if there is one, else every mapped bar.
    let host = r.host_bpm.load(Ordering::Relaxed);
    let bpm = r.bpm.load(Ordering::Relaxed);
    ui.horizontal(|ui| {
        let label = match s.selection {
            Some((a, z)) if a == z => format!("Save bar {} as MIDI", a + 1),
            Some((a, z)) => format!("Save bars {}–{} as MIDI", a + 1, z + 1),
            None => "Save chords as MIDI".into(),
        };
        let save = egui::Button::new(RichText::new(label).color(WHITE).font(text(12.0))).fill(PINK);
        if ui.add(save).clicked() {
            let tempo = if host > 0.0 { host as f64 } else { bpm as f64 };
            let key = (0..24).contains(&key).then_some(key);
            s.saved = Some(match midi::save(&bars, s.selection, tempo.max(1.0), bpb, key) {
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
        if s.selection.is_some() {
            if ui.button(RichText::new("Clear selection").color(WHITE).font(text(12.0))).clicked() {
                s.selection = None;
            }
        } else if ui.button(RichText::new("Clear bars").color(WHITE).font(text(12.0))).clicked() {
            r.clear_bars.store(true, Ordering::Relaxed);
            s.saved = None;
            s.editing = None;
            s.pinned_end = None;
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
    } else if bars.is_empty() && !playing {
        ui.label(RichText::new("Press play — the bars fill in as the song plays.").font(text(10.5)).color(MUTED));
    } else {
        ui.label(RichText::new("Click a bar to fix its chord · drag to select · scroll for older bars").font(text(10.5)).color(DIM));
    }
}

/// The chord picker for one bar, floating above the strip: what was heard in
/// the bar, the key's own chords, any chord, a rest, or back to what was heard.
fn chord_picker(ui: &mut egui::Ui, r: &Readings, s: &mut UiState, bar: i64, key: i32, strip: Rect) {
    let info: Option<BarInfo> = r.bar_list().into_iter().find(|b| b.index == bar);
    let current = info.as_ref().and_then(|b| b.chord);
    let candidates = r.bar_candidates(bar, 3);
    let mut pick: Option<Option<Option<Chord>>> = None;
    let mut close = false;
    let width = strip.width();
    let area = egui::Area::new(Id::new("chord-picker"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .fixed_pos(strip.left_top() - Vec2::new(0.0, 8.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(CARD)
                .stroke(Stroke::new(1.0_f32, mix(EDGE, PINK, 0.5)))
                .corner_radius(12.0)
                .inner_margin(12.0)
                .shadow(egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: alpha(BLACK, 0.8) })
                .show(ui, |ui| {
                    ui.set_width(width - 24.0);
                    ui.spacing_mut().button_padding = Vec2::new(7.0, 3.0);
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 5.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("BAR {}", bar + 1)).font(text(10.0)).color(WHITE));
                        let now = match (current, info.as_ref().is_some_and(|b| b.edited)) {
                            (Some(c), true) => format!("set to {} · heard {}", c.label(), info.as_ref().and_then(|b| b.heard).map_or("nothing".into(), |h| h.label())),
                            (None, true) => "set to rest".into(),
                            (Some(c), false) => format!("heard {}", c.label()),
                            (None, false) => "nothing heard yet".into(),
                        };
                        ui.label(RichText::new(now).font(text(10.0)).color(MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if small_button(ui, "×", false).clicked() {
                                close = true;
                            }
                        });
                    });
                    let row_label = |ui: &mut egui::Ui, t: &str| {
                        ui.add_space(2.0);
                        ui.label(RichText::new(t).font(text(9.0)).color(MUTED));
                    };
                    if !candidates.is_empty() {
                        row_label(ui, "HEARD IN THIS BAR");
                        ui.horizontal_wrapped(|ui| {
                            for (c, share) in &candidates {
                                let b = small_button(ui, format!("{}  {:.0}%", c.label(), share * 100.0), current == Some(*c));
                                if hint(b, "Share of this bar's chord readings.").clicked() {
                                    pick = Some(Some(Some(*c)));
                                }
                            }
                        });
                    }
                    if let Some(k) = theory::key_name(key) {
                        row_label(ui, &format!("IN {}", k.to_uppercase()));
                        ui.horizontal_wrapped(|ui| {
                            for c in theory::diatonic_triads(key) {
                                let num = theory::numeral(&c, key).unwrap_or_default();
                                let b = small_button(ui, format!("{} {num}", c.label()), current == Some(c));
                                let tip = theory::function_hint(&c, key).unwrap_or_default();
                                if hint(b, tip).clicked() {
                                    pick = Some(Some(Some(c)));
                                }
                            }
                        });
                    }
                    row_label(ui, "ANY CHORD: ROOT, THEN TYPE");
                    ui.horizontal_wrapped(|ui| {
                        for (pc, note) in NOTES.iter().enumerate() {
                            if small_button(ui, *note, s.pick_root == pc).clicked() {
                                s.pick_root = pc;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (q, (suffix, _)) in QUALITIES.iter().enumerate() {
                            let c = Chord { root: s.pick_root, quality: q };
                            let name = if suffix.is_empty() { "maj" } else { suffix };
                            if hint(small_button(ui, name, current == Some(c)), c.label()).clicked() {
                                pick = Some(Some(Some(c)));
                            }
                        }
                    });
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        if small_button(ui, "Rest (no chord)", info.as_ref().is_some_and(|b| b.edited && b.chord.is_none())).clicked() {
                            pick = Some(Some(None));
                        }
                        if info.as_ref().is_some_and(|b| b.edited) && small_button(ui, "Back to what was heard", false).clicked() {
                            pick = Some(None);
                        }
                    });
                });
        });
    if let Some(fixed) = pick {
        r.set_bar_chord(bar, fixed);
        close = true;
    }
    // A press anywhere else closes it (a click on another bar reopens it there).
    let outside = !std::mem::take(&mut s.picker_fresh)
        && ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
    if close || outside {
        s.editing = None;
    }
}

#[cfg(test)]
mod tests {
    use super::{key_after_click, logo_image, other_key_label, scale_of, strip_bars, strip_end, tempo_match, KeyClick};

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

    const DS_MINOR: i32 = 3 + 12;
    const B_MAJOR: i32 = 11;

    #[test]
    fn clicking_the_key_card_locks_and_unlocks() {
        // Following the reading: a click locks it; another click lets go.
        assert_eq!(key_after_click(KeyClick::Card, -1, DS_MINOR, B_MAJOR), DS_MINOR);
        assert_eq!(key_after_click(KeyClick::Card, DS_MINOR, DS_MINOR, B_MAJOR), -1);
        // No reading yet: nothing to lock.
        assert_eq!(key_after_click(KeyClick::Card, -1, -1, -1), -1);
    }

    #[test]
    fn the_chip_swaps_to_the_runner_up_and_back() {
        // D# minor read, B major runner-up: the chip offers B major and locks it.
        assert_eq!(other_key_label(-1, DS_MINOR, B_MAJOR).as_deref(), Some("or B major"));
        assert_eq!(key_after_click(KeyClick::Other, -1, DS_MINOR, B_MAJOR), B_MAJOR);
        // Locked to B major: the chip shows the reading and goes back to it.
        assert_eq!(other_key_label(B_MAJOR, DS_MINOR, B_MAJOR).as_deref(), Some("heard D# minor"));
        assert_eq!(key_after_click(KeyClick::Other, B_MAJOR, DS_MINOR, B_MAJOR), -1);
        // Locked to the reading itself: the chip still offers the runner-up.
        assert_eq!(key_after_click(KeyClick::Other, DS_MINOR, DS_MINOR, B_MAJOR), B_MAJOR);
    }

    #[test]
    fn the_strip_fits_the_width_and_scrolls_within_the_song() {
        assert_eq!(strip_bars(444.0), 8);
        assert_eq!(strip_bars(700.0), 12);
        assert_eq!(strip_bars(3000.0), 16);
        // Following: the playhead's bar is last.
        assert_eq!(strip_end(None, 40, Some(0), 8), 40);
        // Scrolled back: held there, but never before the first mapped bar...
        assert_eq!(strip_end(Some(20), 40, Some(0), 8), 20);
        assert_eq!(strip_end(Some(-5), 40, Some(4), 8), 11);
        // ...nor past now.
        assert_eq!(strip_end(Some(90), 40, Some(0), 8), 40);
        // Nothing mapped: bars 1-8.
        assert_eq!(strip_end(Some(-3), 7, None, 8), 7);
    }
}
