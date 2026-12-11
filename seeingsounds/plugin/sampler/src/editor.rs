//! The Sampler's window. Top: the kit's name and file actions. Under it, the
//! selected pad's sample as a waveform with every pad's slice marked (drag a
//! marker to move a cut), its key and tempo, and the chop buttons. In the
//! middle, the stage (the pads and the eight macro knobs, laid out by the
//! skin) and, beside it, the selected pad's settings. At the bottom, a
//! keyboard that plays the selected pad chromatically.
//!
//! Edit mode turns the stage into a layout editor (drag pads and knobs; they
//! snap to a grid) and the side panel into the look and macro editors.

use crate::chop::{self, Tags, GAPS_S};
use crate::engine::{PadParam, PadSettings, PlayMode, SampleData, FIRST_PAD_NOTE, KEYS_ROOT, MACROS, PADS};
use crate::kit::{self, KitSpec, MacroSpec};
pub use crate::picker::Pick;
use crate::picker::{Asked, Picker, Request};
use crate::skin::{self, Layout, Palette, Rgb, Skin, STAGE_H, STAGE_W};
use crate::{SamplerParams, Shared, UiNote};
use nih_plug::prelude::{Editor, ParamSetter};
use nih_plug_egui::egui::{
    self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextureHandle, UiBuilder, Vec2,
};
use nih_plug_egui::resizable_window::ResizableWindow;
use nih_plug_egui::{create_egui_editor, EguiState};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const DEFAULT_SIZE: (u32, u32) = (900, 600);
pub const MIN_SIZE: (u32, u32) = (780, 540);

const LOGO_PNG: &[u8] = include_bytes!("../../assets/ss-mark-128.png");
const FONT_TEXT: &[u8] = include_bytes!("../../assets/fonts/Archivo-Regular.ttf");
const FONT_DISPLAY: &[u8] = include_bytes!("../../assets/fonts/Archivo-ExpandedBlack.ttf");

const TOP_H: f32 = 44.0;
const WAVE_H: f32 = 118.0;
const KEYS_H: f32 = 62.0;
const PANEL_W: f32 = 286.0;
const GAP: f32 = 8.0;
/// The window's keyboard: C3 to B5 (MIDI 48 to 83).
const KEYBOARD: (u8, u8) = (48, 84);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum EditTab {
    #[default]
    Look,
    Macros,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Pad(usize, [f32; 2], Vec2),
    Knob(usize, [f32; 2], Vec2),
}

/// The window's own state.
pub struct UiState {
    pub selected: usize,
    pub edit: bool,
    pub tab: EditTab,
    pub macro_sel: usize,
    /// Index into `GAPS_S` for chopping.
    pub gap: usize,
    /// The kit menu's "New kit" asks twice.
    confirm_new: bool,
    status: Option<(String, bool)>,
    /// A typed-path prompt: what for, the text, and whether it has had focus.
    prompt: Option<(Pick, String, bool)>,
    /// The system's file window, opened after the frame (see `picker`).
    picker: Picker,
    logo: Option<TextureHandle>,
    art: Option<(String, Option<TextureHandle>)>,
    applied: Option<Palette>,
    drag: Option<Drag>,
    held_pad: Option<usize>,
    held_key: Option<u8>,
    marker: Option<(usize, bool)>,
    /// Key and tempo readings finished on other threads: (path, tags).
    tagged: Arc<Mutex<Vec<(String, Tags)>>>,
    /// Without a host (the preview), the knobs and keys switch live here.
    pub preview_macros: [f32; MACROS],
    pub preview_keys: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            selected: 0,
            edit: false,
            tab: EditTab::Look,
            macro_sel: 0,
            gap: 0,
            confirm_new: false,
            status: None,
            prompt: None,
            picker: Picker::default(),
            logo: None,
            art: None,
            applied: None,
            drag: None,
            held_pad: None,
            held_key: None,
            marker: None,
            tagged: Arc::new(Mutex::new(vec![])),
            preview_macros: [0.0; MACROS],
            preview_keys: false,
        }
    }
}

impl UiState {
    pub fn say(&mut self, text: impl Into<String>, error: bool) {
        self.status = Some((text.into(), error));
    }
}

/// Host parameters, or the preview's stand-ins.
struct Ctl<'a> {
    params: &'a SamplerParams,
    setter: Option<&'a ParamSetter<'a>>,
}

impl Ctl<'_> {
    fn macro_value(&self, s: &UiState, i: usize) -> f32 {
        match self.setter {
            Some(_) => self.params.macros[i].value.value(),
            None => s.preview_macros[i],
        }
    }

    /// Moves a macro knob as one gesture: `phase` -1 begins, 1 ends, 0 is in between.
    fn set_macro(&self, s: &mut UiState, i: usize, v: f32, phase: i32) {
        let v = v.clamp(0.0, 1.0);
        match self.setter {
            Some(set) => {
                let p = &self.params.macros[i].value;
                if phase < 0 {
                    set.begin_set_parameter(p);
                }
                set.set_parameter(p, v);
                if phase > 0 {
                    set.end_set_parameter(p);
                }
            }
            None => s.preview_macros[i] = v,
        }
    }

    fn keys(&self, s: &UiState) -> bool {
        match self.setter {
            Some(_) => self.params.keys.value(),
            None => s.preview_keys,
        }
    }

    fn set_keys(&self, s: &mut UiState, on: bool) {
        match self.setter {
            Some(set) => {
                set.begin_set_parameter(&self.params.keys);
                set.set_parameter(&self.params.keys, on);
                set.end_set_parameter(&self.params.keys);
            }
            None => s.preview_keys = on,
        }
    }
}

pub fn create(params: Arc<SamplerParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    let window = params.editor_state.clone();
    create_egui_editor(params.editor_state.clone(), UiState::default(), setup, move |ctx, setter, s| {
        draw(ctx, &params, &shared, Some(setter), s, Some(&window))
    })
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
    ctx.style_mut(|st| {
        st.spacing.button_padding = Vec2::new(10.0, 5.0);
        st.spacing.item_spacing = Vec2::new(6.0, 6.0);
        st.spacing.tooltip_width = 300.0;
        st.interaction.tooltip_delay = 0.35;
    });
    s.logo = decode_png(LOGO_PNG).map(|img| ctx.load_texture("ss-mark", img, egui::TextureOptions::LINEAR));
}

fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.0[0], rgb.0[1], rgb.0[2])
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn alpha(col: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

fn text(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Is the palette light (dark text on it)?
fn light(p: &Palette) -> bool {
    let [r, g, b] = p.bg_top.0;
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 140.0
}

fn apply_visuals(ctx: &egui::Context, p: &Palette) {
    let mut v = if light(p) { egui::Visuals::light() } else { egui::Visuals::dark() };
    let (panel, edge, accent, txt) = (c(p.panel), c(p.edge), c(p.accent), c(p.text));
    v.panel_fill = c(p.bg_top);
    v.extreme_bg_color = mix(panel, c(p.bg_top), 0.5);
    v.override_text_color = Some(txt);
    v.selection.bg_fill = alpha(accent, 0.45);
    v.selection.stroke = Stroke::new(1.0_f32, accent);
    v.hyperlink_color = accent;
    for (w, t) in [(&mut v.widgets.inactive, 0.0), (&mut v.widgets.hovered, 0.25), (&mut v.widgets.active, 0.45)] {
        w.weak_bg_fill = mix(panel, accent, t);
        w.bg_fill = mix(panel, accent, t);
        w.bg_stroke = Stroke::new(1.0_f32, if t > 0.0 { accent } else { edge });
        w.fg_stroke = Stroke::new(1.0_f32, txt);
        w.corner_radius = egui::CornerRadius::same(14);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, edge);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, txt);
    v.window_fill = panel;
    v.window_stroke = Stroke::new(1.0_f32, edge);
    v.window_corner_radius = egui::CornerRadius::same(10);
    v.menu_corner_radius = egui::CornerRadius::same(10);
    ctx.set_visuals(v);
}

/// Decodes a PNG (any common bit depth and color type) into an image,
/// refusing very large ones.
pub fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == w * h * 4).then(|| egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// Draws the window. In the plug-in, `window` is the editor's saved size;
/// the preview passes None and lets its own window resize.
pub fn draw(
    ctx: &egui::Context,
    params: &SamplerParams,
    shared: &Shared,
    setter: Option<&ParamSetter>,
    s: &mut UiState,
    window: Option<&EguiState>,
) {
    ctx.request_repaint_after(Duration::from_millis(33));
    shared.collect_garbage();
    let ctl = Ctl { params, setter };
    match window {
        Some(state) => {
            ResizableWindow::new("seeing-sounds-sampler")
                .min_size(Vec2::new(MIN_SIZE.0 as f32, MIN_SIZE.1 as f32))
                .show(ctx, state, |ui| frame(ui, shared, &ctl, s));
        }
        None => {
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| {
                let mut inner = ui.new_child(UiBuilder::new().max_rect(ui.max_rect()).layout(*ui.layout()));
                frame(&mut inner, shared, &ctl, s);
            });
        }
    }
}

/// One frame: works on a copy of the kit and hands it back (and to the audio
/// thread) only if something changed.
fn frame(ui: &mut egui::Ui, shared: &Shared, ctl: &Ctl, s: &mut UiState) {
    let before = shared.kit.lock().unwrap().clone();
    let mut k = before.clone();
    for (path, tags) in s.tagged.lock().unwrap().drain(..) {
        for src in k.sources.iter_mut().filter(|x| x.path == path) {
            src.tags = tags.clone();
        }
    }
    if s.applied.as_ref() != Some(&k.skin.palette) {
        apply_visuals(ui.ctx(), &k.skin.palette);
        s.applied = Some(k.skin.palette.clone());
    }
    s.selected = s.selected.min(PADS - 1);
    match s.picker.take() {
        Some((what, Ok(paths))) if !paths.is_empty() => picked(what, paths, &mut k, shared, ctl, s),
        Some((_, Err(e))) => s.say(e, true),
        _ => {}
    }
    body(ui, &mut k, shared, ctl, s);
    if k != before {
        let audio_changed = k.pads != before.pads || k.sources.iter().map(|x| &x.path).ne(before.sources.iter().map(|x| &x.path))
            || k.macros.iter().map(|m| &m.targets).ne(before.macros.iter().map(|m| &m.targets))
            || k.keys_pad != before.keys_pad;
        *shared.kit.lock().unwrap() = k;
        if audio_changed {
            shared.publish();
        }
    }
}

fn body(ui: &mut egui::Ui, k: &mut KitSpec, shared: &Shared, ctl: &Ctl, s: &mut UiState) {
    let full = ui.max_rect();
    let pal = k.skin.palette.clone();
    background(ui.painter(), full, &pal);

    let top = Rect::from_min_size(full.min + Vec2::new(GAP, 0.0), Vec2::new(full.width() - 2.0 * GAP, TOP_H));
    top_bar(ui, top, k, ctl, s);
    let mut y = top.bottom();
    if s.prompt.is_some() {
        let r = Rect::from_min_size(Pos2::new(full.left() + GAP, y), Vec2::new(full.width() - 2.0 * GAP, 30.0));
        prompt_bar(ui, r, k, shared, ctl, s);
        y = r.bottom() + 4.0;
    }
    let wave = Rect::from_min_size(Pos2::new(full.left() + GAP, y), Vec2::new(full.width() - 2.0 * GAP, WAVE_H));
    waveform(ui, wave, k, shared, s);
    let keys = Rect::from_min_max(Pos2::new(full.left() + GAP, full.bottom() - KEYS_H - GAP), Pos2::new(full.right() - GAP, full.bottom() - GAP));
    let mid_top = wave.bottom() + GAP;
    let panel = Rect::from_min_max(Pos2::new(full.right() - GAP - PANEL_W, mid_top), Pos2::new(full.right() - GAP, keys.top() - GAP));
    let stage_r = Rect::from_min_max(Pos2::new(full.left() + GAP, mid_top), Pos2::new(panel.left() - GAP, keys.top() - GAP));
    stage(ui, stage_r, k, shared, ctl, s);
    card(ui.painter(), panel, &pal);
    let inner = panel.shrink(10.0);
    let mut pui = ui.new_child(UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    pui.set_clip_rect(inner);
    egui::ScrollArea::vertical().id_salt("side").auto_shrink([false, false]).show(&mut pui, |ui| {
        if s.edit {
            edit_panel(ui, k, ctl, s);
        } else {
            pad_panel(ui, k, shared, s);
        }
    });
    keyboard(ui, keys, k, shared, s);
}

fn background(p: &egui::Painter, r: Rect, pal: &Palette) {
    let mut m = egui::Mesh::default();
    let (a, b) = (c(pal.bg_top), c(pal.bg_bottom));
    m.colored_vertex(r.left_top(), a);
    m.colored_vertex(r.right_top(), a);
    m.colored_vertex(r.right_bottom(), b);
    m.colored_vertex(r.left_bottom(), b);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
    let strength = if light(pal) { 0.35 } else { 0.22 };
    glow(p, r.left_top() + Vec2::new(r.width() * 0.15, r.height() * 0.12), r.width() * 0.45, c(pal.glow_a), strength);
    glow(p, r.right_top() + Vec2::new(-r.width() * 0.12, r.height() * 0.25), r.width() * 0.4, c(pal.glow_b), strength);
}

/// A soft round glow: `col` at `a` in the middle, fading to nothing at `radius`.
fn glow(p: &egui::Painter, center: Pos2, radius: f32, col: Color32, a: f32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(center, alpha(col, a));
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

fn card(p: &egui::Painter, r: Rect, pal: &Palette) {
    p.rect_filled(r, 12.0, alpha(c(pal.panel), 0.82));
    p.rect_stroke(r, 12.0, Stroke::new(1.0_f32, c(pal.edge)), StrokeKind::Inside);
}

fn top_bar(ui: &mut egui::Ui, r: Rect, k: &mut KitSpec, ctl: &Ctl, s: &mut UiState) {
    let pal = k.skin.palette.clone();
    let p = ui.painter().clone();
    let mut x = r.left();
    if let Some(logo) = &s.logo {
        let lr = Rect::from_center_size(Pos2::new(x + 15.0, r.center().y), Vec2::splat(28.0));
        p.image(logo.id(), lr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        x += 36.0;
    }
    let g = p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, "SAMPLER", display(17.0), c(pal.text));
    x = g.right() + 14.0;
    let name_r = Rect::from_min_size(Pos2::new(x, r.center().y - 13.0), Vec2::new(180.0, 26.0));
    ui.put(name_r, egui::TextEdit::singleline(&mut k.name).hint_text("Kit name").font(text(14.0)).margin(Vec2::new(8.0, 4.0)))
        .on_hover_text("The kit's name: packs are saved under it.");

    let right = Rect::from_min_max(Pos2::new(name_r.right() + 10.0, r.top()), r.max);
    let mut bar = ui.new_child(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let edit = bar.selectable_label(s.edit, RichText::new("Edit").size(13.0)).on_hover_text(
        "Edit mode: drag pads and knobs to lay out the stage, pick colors and art, and set what each macro knob moves.",
    );
    if edit.clicked() {
        s.edit = !s.edit;
        s.drag = None;
    }
    let keys = ctl.keys(s);
    if bar
        .selectable_label(keys, RichText::new("Keys").size(13.0))
        .on_hover_text(format!(
            "Keys mode: every MIDI note plays pad {} chromatically (MIDI 60, C5 in FL Studio, is its own pitch). \
             Off: notes 36 to 51 play pads 1 to 16.",
            k.keys_pad + 1
        ))
        .clicked()
    {
        ctl.set_keys(s, !keys);
    }
    bar.menu_button(RichText::new("Kit").size(13.0), |ui| {
        ui.set_min_width(190.0);
        if ui.button("Open pack…").clicked() {
            ui.close_menu();
            pick(Pick::Pack, s);
        }
        if ui.button("Save pack").on_hover_text("Saves the samples the pads use, their slices and settings, the macros and the look as one zip in Music/Seeing Sounds/Packs.").clicked() {
            ui.close_menu();
            save_pack(k, s);
        }
        if ui.button("Show packs folder").clicked() {
            ui.close_menu();
            if let Some(d) = kit::packs_dir() {
                let _ = std::fs::create_dir_all(&d);
                reveal(&d);
            }
        }
        ui.separator();
        let label = if s.confirm_new { "Click again to clear every pad" } else { "New kit" };
        if ui.button(label).clicked() {
            if s.confirm_new {
                *k = KitSpec { skin: k.skin.clone(), ..KitSpec::default() };
                s.confirm_new = false;
                s.selected = 0;
                ui.close_menu();
                s.say("New kit: the look stays, the pads are empty.", false);
            } else {
                s.confirm_new = true;
            }
        }
    });
    if bar
        .button(RichText::new("Load samples…").size(13.0).strong())
        .on_hover_text(format!("WAV files onto pad {} and the pads after it, one file per pad.", s.selected + 1))
        .clicked()
    {
        pick(Pick::Samples, s);
    }
}

/// Asks for a file: the system dialog on macOS and Windows, a typed path
/// elsewhere. The dialog never opens inside this frame (that crashed FL
/// Studio on Mac): it opens once the frame is drawn, and `frame` acts on the
/// files chosen.
fn pick(what: Pick, s: &mut UiState) {
    let dir = match what {
        Pick::Pack => kit::packs_dir().filter(|d| d.is_dir()),
        Pick::Samples | Pick::Art => None,
    };
    match s.picker.request(Request { what, dir }) {
        Asked::Opening => {}
        Asked::AlreadyOpen => s.say("A file window is already open: choose there or cancel it first.", false),
        Asked::NoDialog => s.prompt = Some((what, String::new(), false)),
        Asked::Failed => s.say("The file window couldn't open. Try again.", true),
    }
}

/// Acts on chosen files.
fn picked(what: Pick, paths: Vec<PathBuf>, k: &mut KitSpec, shared: &Shared, ctl: &Ctl, s: &mut UiState) {
    match what {
        Pick::Samples => load_samples(&paths, k, shared, s),
        Pick::Pack => {
            let Some(path) = paths.into_iter().next() else { return };
            let Some(dir) = kit::packs_dir() else {
                s.say("No home folder to open packs into.", true);
                return;
            };
            match kit::open_pack(&path, &dir) {
                Ok(spec) => {
                    for (i, m) in spec.macros.iter().enumerate() {
                        ctl.set_macro(s, i, m.value, -1);
                        ctl.set_macro(s, i, m.value, 1);
                    }
                    let n = spec.pads.iter().filter(|p| p.source.is_some()).count();
                    let by = if spec.author.is_empty() { String::new() } else { format!(" by {}", spec.author) };
                    s.say(format!("Opened \"{}\"{by}: {n} pads.", spec.name), false);
                    *k = spec;
                    s.selected = 0;
                    s.art = None;
                }
                Err(e) => s.say(e, true),
            }
        }
        Pick::Art => {
            let Some(path) = paths.into_iter().next() else { return };
            match std::fs::read(&path).ok().and_then(|b| decode_png(&b)) {
                Some(_) => {
                    k.skin.art = Some(path.to_string_lossy().into_owned());
                    s.art = None;
                }
                None => s.say("That PNG can't be read (up to 4096 x 4096, not indexed color).", true),
            }
        }
    }
}

/// Puts each file on its own pad, from the selected one on, and starts
/// reading each one's key and tempo in the background.
pub fn load_samples(paths: &[PathBuf], k: &mut KitSpec, shared: &Shared, s: &mut UiState) {
    let mut loaded = 0;
    let mut errors = vec![];
    for path in paths {
        let pad = s.selected + loaded;
        if pad >= PADS {
            errors.push(format!("{} didn't fit: the pads after pad {} are full", path.display(), s.selected + 1));
            break;
        }
        let key = path.to_string_lossy().into_owned();
        match shared.sample(&key) {
            Ok(sample) => {
                let src = k.add_source(&key, Tags::default());
                k.assign_slices(src, &[(0, sample.frames())], pad);
                k.pads[pad].settings = PadSettings::default();
                tag_in_background(s, key, sample);
                loaded += 1;
            }
            Err(e) => errors.push(e),
        }
    }
    match (loaded, errors.first()) {
        (_, Some(e)) => s.say(e.clone(), true),
        (1, None) => s.say(format!("Loaded onto pad {}.", s.selected + 1), false),
        (n, None) => s.say(format!("Loaded {n} samples onto pads {} to {}.", s.selected + 1, s.selected + n), false),
    }
}

fn tag_in_background(s: &UiState, path: String, sample: Arc<SampleData>) {
    let out = s.tagged.clone();
    std::thread::spawn(move || {
        let t = chop::tag(&sample.mono(), sample.rate);
        out.lock().unwrap().push((path, t));
    });
}

fn save_pack(k: &KitSpec, s: &mut UiState) {
    let Some(dir) = kit::packs_dir() else {
        s.say("No home folder to save packs in.", true);
        return;
    };
    if k.pads.iter().all(|p| p.source.is_none()) {
        s.say("Load or chop something onto the pads first.", true);
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join(format!("{}.zip", kit::safe_name(&k.name)));
    match kit::save_pack(k, &dest) {
        Ok(n) => {
            s.say(format!("Saved {} ({n} samples).", dest.display()), false);
            reveal(&dest);
        }
        Err(e) => s.say(format!("Couldn't save the pack: {e}"), true),
    }
}

/// Shows a file in Finder / Explorer / the file manager.
fn reveal(path: &Path) {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(if path.is_dir() { path } else { path.parent().unwrap_or(path) }).spawn();
    let _ = r;
}

fn prompt_bar(ui: &mut egui::Ui, r: Rect, k: &mut KitSpec, shared: &Shared, ctl: &Ctl, s: &mut UiState) {
    let Some((what, mut typed, focused)) = s.prompt.take() else { return };
    let mut row = ui.new_child(UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
    row.label(match what {
        Pick::Samples => "WAV paths (separate with ;)",
        Pick::Pack => "Pack zip path",
        Pick::Art => "PNG path",
    });
    let edit = row.add(egui::TextEdit::singleline(&mut typed).desired_width(r.width() - 330.0));
    if !focused {
        edit.request_focus();
    }
    let go = row.button("Open").clicked() || (edit.lost_focus() && row.input(|i| i.key_pressed(egui::Key::Enter)));
    let cancel = row.button("Cancel").clicked();
    if go {
        let paths: Vec<PathBuf> = typed.split(';').map(str::trim).filter(|p| !p.is_empty()).map(PathBuf::from).collect();
        picked(what, paths, k, shared, ctl, s);
    } else if !cancel {
        s.prompt = Some((what, typed, true));
    }
}

/// The selected pad's sample with every pad's cut marked.
fn waveform(ui: &mut egui::Ui, r: Rect, k: &mut KitSpec, shared: &Shared, s: &mut UiState) {
    let pal = k.skin.palette.clone();
    card(ui.painter(), r, &pal);
    let info_h = 30.0;
    let wr = Rect::from_min_max(r.min + Vec2::new(10.0, 8.0), Pos2::new(r.right() - 10.0, r.bottom() - info_h));
    let info = Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - info_h), Pos2::new(r.right() - 10.0, r.bottom() - 4.0));
    let p = ui.painter_at(r);
    let pad = s.selected;
    let source = k.pads[pad].source;
    let sample = source.and_then(|i| k.sources.get(i)).and_then(|src| shared.sample(&src.path).ok());
    let (txt, muted, accent) = (c(pal.text), c(pal.muted), c(pal.accent));

    let Some(sample) = sample.filter(|x| x.frames() > 0) else {
        let msg = match source.and_then(|i| k.sources.get(i)) {
            Some(src) => format!("Can't find {}: it was moved or deleted.", src.path),
            None => format!("Pad {} is empty. Load samples, or open a pack from the Kit menu.", pad + 1),
        };
        p.text(wr.center(), Align2::CENTER_CENTER, msg, text(13.0), muted);
        status_line(ui, info, k, shared, s, &pal);
        return;
    };
    let frames = sample.frames();
    let src = source.unwrap_or(0);
    let fx = |f: usize| wr.left() + f as f32 / frames as f32 * wr.width();
    let xf = |x: f32| (((x - wr.left()) / wr.width()).clamp(0.0, 1.0) * frames as f32) as usize;

    // The selected slice, lit.
    let sel = &k.pads[pad];
    let end = if sel.end == 0 { frames } else { sel.end.min(frames) };
    let sel_r = Rect::from_min_max(Pos2::new(fx(sel.start.min(end)), wr.top()), Pos2::new(fx(end), wr.bottom()));
    p.rect_filled(sel_r, 4.0, alpha(accent, 0.16));

    let n = sample.overview.len();
    let cols = wr.width().max(1.0) as usize;
    let cy = wr.center().y;
    let amp = wr.height() * 0.48;
    for x in 0..cols {
        let a = x * n / cols;
        let b = ((x + 1) * n / cols).max(a + 1).min(n);
        let (lo, hi) = sample.overview[a..b].iter().fold((0f32, 0f32), |(l, h), &(mn, mx)| (l.min(mn), h.max(mx)));
        let px = wr.left() + x as f32 + 0.5;
        let inside = px >= sel_r.left() && px <= sel_r.right();
        let col = if inside { mix(txt, accent, 0.35) } else { alpha(muted, 0.7) };
        p.line_segment([Pos2::new(px, cy - hi.min(1.0) * amp), Pos2::new(px, cy - lo.max(-1.0) * amp - 0.5)], Stroke::new(1.0_f32, col));
    }

    // Every pad on this sample: its cut, numbered, and where it's playing.
    let mut markers = vec![];
    for (i, q) in k.pads.iter().enumerate().filter(|(_, q)| q.source == Some(src)) {
        let col = c(k.skin.pad_color(i));
        let x = fx(q.start.min(frames));
        let strong = i == pad;
        p.line_segment([Pos2::new(x, wr.top()), Pos2::new(x, wr.bottom())], Stroke::new(if strong { 2.0_f32 } else { 1.0 }, col));
        let tag = Rect::from_min_size(Pos2::new(x, wr.top()), Vec2::new(18.0, 14.0));
        p.rect_filled(tag, 3.0, col);
        p.text(tag.center(), Align2::CENTER_CENTER, format!("{}", i + 1), text(10.0), Color32::BLACK);
        markers.push((i, false, x));
        if strong {
            let ex = fx(if q.end == 0 { frames } else { q.end.min(frames) });
            p.line_segment([Pos2::new(ex, wr.top() + 14.0), Pos2::new(ex, wr.bottom())], Stroke::new(1.5_f32, alpha(col, 0.8)));
            markers.push((i, true, ex));
        }
        let ph = shared.playheads[i].load(Ordering::Relaxed);
        if ph != u32::MAX {
            let x = fx(ph as usize);
            p.line_segment([Pos2::new(x, wr.top()), Pos2::new(x, wr.bottom())], Stroke::new(1.5_f32, txt));
        }
    }

    let resp = ui.allocate_rect(wr, Sense::click_and_drag());
    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            s.marker = markers
                .iter()
                .filter(|m| (m.2 - pos.x).abs() <= 6.0)
                .min_by(|a, b| (a.2 - pos.x).abs().total_cmp(&(b.2 - pos.x).abs()))
                .map(|m| (m.0, m.1));
        }
    }
    if resp.dragged() {
        if let (Some((i, is_end)), Some(pos)) = (s.marker, resp.interact_pointer_pos()) {
            let f = xf(pos.x);
            let q = k.pads[i].clone();
            let q_end = if q.end == 0 { frames } else { q.end.min(frames) };
            if is_end {
                k.pads[i].end = f.clamp(q.start + 64, frames);
            } else {
                let f = f.min(q_end.saturating_sub(64));
                // A cut shared with the pad before moves both.
                for o in k.pads.iter_mut().filter(|o| o.source == Some(src) && o.end == q.start && o.start < f) {
                    o.end = f;
                }
                k.pads[i].start = f;
            }
        }
    }
    if resp.drag_stopped() {
        s.marker = None;
    }
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let f = xf(pos.x);
            let hit = (0..PADS)
                .filter(|&i| {
                    let q = &k.pads[i];
                    let e = if q.end == 0 { frames } else { q.end };
                    q.source == Some(src) && q.start <= f && f < e
                })
                .max_by_key(|&i| k.pads[i].start);
            if let Some(i) = hit {
                s.selected = i;
            }
        }
    }
    if resp.hovered() && s.marker.is_none() {
        resp.on_hover_text("Click a slice to select its pad. Drag a numbered line to move that cut; the line after the lit slice is where it ends.");
    }
    status_line(ui, info, k, shared, s, &pal);
}

/// The sample's name and tags, any message, and the chop buttons.
fn status_line(ui: &mut egui::Ui, r: Rect, k: &mut KitSpec, shared: &Shared, s: &mut UiState, pal: &Palette) {
    let mut row = ui.new_child(UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let pad = s.selected;
    let src = k.pads[pad].source.and_then(|i| k.sources.get(i)).cloned();
    if let Some((msg, err)) = &s.status {
        let col = if *err { c(pal.accent) } else { c(pal.muted) };
        row.add(egui::Label::new(RichText::new(msg).size(12.0).color(col)).truncate());
    } else if let Some(src) = &src {
        row.label(RichText::new(src.file_name()).size(12.0).strong());
        let tags = src.tags.summary();
        let shown = if tags.is_empty() { "reading key and tempo…".to_string() } else { tags };
        row.label(RichText::new(shown).size(12.0).color(c(pal.muted))).on_hover_text(
            "Read by the Seeing Sounds engine. The key's percentage is how closely the notes fit its profile, \
             not a probability. Tempo can read at half or double.",
        );
    }
    let Some(src_i) = k.pads[pad].source else { return };
    let right = Rect::from_min_max(Pos2::new(r.right() - 360.0, r.top()), r.max);
    let mut bar = ui.new_child(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let path = k.sources.get(src_i).map(|x| x.path.clone()).unwrap_or_default();
    let chop_with = |k: &mut KitSpec, s: &mut UiState, slices: Vec<(usize, usize)>, how: &str| {
        let n = k.assign_slices(src_i, &slices, pad);
        for i in pad..pad + n {
            k.pads[i].settings.mode = PlayMode::OneShot;
        }
        s.say(format!("{how}: {n} slices on pads {} to {}.", pad + 1, pad + n), false);
    };
    bar.menu_button(RichText::new("Split").size(12.0), |ui| {
        for n in [2, 4, 8, 16] {
            if ui.button(format!("{n} equal slices")).clicked() {
                ui.close_menu();
                let q = &k.pads[pad];
                let (a, b) = (q.start, q.end);
                if let Some(len) = b.checked_sub(a).filter(|l| *l > 0) {
                    let slices = chop::even_slices(len, n.min(PADS - pad)).into_iter().map(|(x, y)| (a + x, a + y)).collect();
                    chop_with(k, s, slices, "Split");
                }
            }
        }
    })
    .response
    .on_hover_text("Splits this pad's slice into equal parts, onto this pad and the ones after it.");
    egui::ComboBox::from_id_salt("gap")
        .width(84.0)
        .selected_text(format!("{:.0} ms", GAPS_S[s.gap] * 1000.0))
        .show_ui(&mut bar, |ui| {
            for (i, g) in GAPS_S.iter().enumerate() {
                let label = if i == 0 { format!("{:.0} ms (engine)", g * 1000.0) } else { format!("{:.0} ms", g * 1000.0) };
                ui.selectable_value(&mut s.gap, i, label);
            }
        })
        .response
        .on_hover_text("The shortest gap between two hits. 250 ms is what the Seeing Sounds engine uses; shorter catches busy hats and sixteenths.");
    let chop = bar
        .button(RichText::new("Chop on hits").size(12.0).strong())
        .on_hover_text("Cuts this pad's slice where the Seeing Sounds engine hears each hit, onto this pad and the ones after it (the strongest hits if there are more than pads).");
    if chop.clicked() {
        let q = k.pads[pad].clone();
        if let Ok(sample) = shared.sample(&path) {
            let end = if q.end == 0 { sample.frames() } else { q.end.min(sample.frames()) };
            let mono = sample.mono();
            let part = &mono[q.start.min(end)..end];
            let slices: Vec<(usize, usize)> = chop::onset_slices(part, sample.rate, GAPS_S[s.gap], PADS - pad)
                .into_iter()
                .map(|(a, b)| (q.start + a, q.start + b))
                .collect();
            chop_with(k, s, slices, "Chopped on hits");
        }
    }
}

/// Where the 640 x 360 stage lands inside `r`, and its scale.
fn stage_frame(r: Rect) -> (Rect, f32) {
    let scale = (r.width() / STAGE_W).min(r.height() / STAGE_H).max(0.1);
    let size = Vec2::new(STAGE_W, STAGE_H) * scale;
    (Rect::from_center_size(r.center(), size), scale)
}

fn stage(ui: &mut egui::Ui, r: Rect, k: &mut KitSpec, shared: &Shared, ctl: &Ctl, s: &mut UiState) {
    let pal = k.skin.palette.clone();
    let (canvas, scale) = stage_frame(r);
    let at = |p: [f32; 2], size: [f32; 2]| Rect::from_min_size(canvas.min + Vec2::new(p[0], p[1]) * scale, Vec2::new(size[0], size[1]) * scale);
    let p = ui.painter_at(r);
    p.rect_filled(canvas, 14.0, alpha(c(pal.panel), 0.35));
    if let Some(tex) = art_texture(ui.ctx(), &k.skin, s) {
        // Cover the stage, cropping the art's longer side.
        let (tw, th) = (tex.size()[0] as f32, tex.size()[1] as f32);
        let (ca, ta) = (canvas.width() / canvas.height(), tw / th);
        let uv = if ta > ca {
            let w = ca / ta;
            Rect::from_min_max(Pos2::new(0.5 - w / 2.0, 0.0), Pos2::new(0.5 + w / 2.0, 1.0))
        } else {
            let h = ta / ca;
            Rect::from_min_max(Pos2::new(0.0, 0.5 - h / 2.0), Pos2::new(1.0, 0.5 + h / 2.0))
        };
        p.image(tex.id(), canvas, uv, Color32::from_white_alpha((k.skin.art_opacity * 255.0) as u8));
    }
    p.rect_stroke(canvas, 14.0, Stroke::new(1.0_f32, alpha(c(pal.edge), 0.8)), StrokeKind::Inside);
    if s.edit {
        let grid = alpha(c(pal.muted), 0.12);
        let mut x = 0.0;
        while x <= STAGE_W {
            p.line_segment([canvas.min + Vec2::new(x * scale, 0.0), canvas.min + Vec2::new(x * scale, canvas.height())], Stroke::new(1.0_f32, grid));
            x += 32.0;
        }
        let mut y = 0.0;
        while y <= STAGE_H {
            p.line_segment([canvas.min + Vec2::new(0.0, y * scale), canvas.min + Vec2::new(canvas.width(), y * scale)], Stroke::new(1.0_f32, grid));
            y += 32.0;
        }
    }

    let active = shared.active.load(Ordering::Relaxed);
    let layout = k.skin.layout.clone();
    let ps = layout.pad_size;
    let round = k.skin.roundness * scale;
    let mut down_on = None;
    let mut tapped = None;
    for i in 0..PADS {
        let pr = at(layout.pads[i], [ps, ps]);
        let col = c(k.skin.pad_color(i));
        let pad = &k.pads[i];
        let lit = active & (1 << i) != 0;
        let filled = pad.source.is_some();
        let base = if filled { mix(c(pal.panel), col, 0.22) } else { alpha(c(pal.panel), 0.7) };
        p.rect_filled(pr, round, if lit { mix(base, col, 0.65) } else { base });
        if lit {
            glow(&p, pr.center(), pr.width() * 0.9, col, 0.25);
        }
        let selected = i == s.selected;
        let stroke = if selected { Stroke::new(2.0 * scale.max(0.75), c(pal.text)) } else { Stroke::new(1.2_f32, alpha(col, if filled { 0.9 } else { 0.35 })) };
        p.rect_stroke(pr, round, stroke, StrokeKind::Inside);
        let fs = (ps * scale * 0.15).clamp(8.0, 14.0);
        p.text(pr.left_top() + Vec2::new(6.0, 5.0) * scale.max(0.8), Align2::LEFT_TOP, format!("{}", i + 1), display(fs), alpha(c(pal.text), 0.85));
        if filled {
            let name = elide_middle(&pad.name, ((pr.width() - 10.0) / (fs * 0.85 * 0.52)) as usize);
            p.text(pr.left_bottom() + Vec2::new(6.0, -5.0) * scale.max(0.8), Align2::LEFT_BOTTOM, name, text(fs * 0.85), c(pal.text));
            if let Some(tag) = pad.source.and_then(|x| k.sources.get(x)).and_then(|x| x.tags.key.clone().or(x.tags.note.clone())) {
                p.text(pr.right_top() + Vec2::new(-6.0, 5.0) * scale.max(0.8), Align2::RIGHT_TOP, short_key(&tag), text(fs * 0.8), c(pal.muted));
            }
        }
        if i == k.keys_pad && ctl.keys(s) {
            p.text(pr.right_bottom() + Vec2::new(-6.0, -5.0), Align2::RIGHT_BOTTOM, "KEYS", text(fs * 0.7), c(pal.accent2));
        }
        let resp = ui.interact(pr, ui.id().with(("pad", i)), Sense::click_and_drag());
        if s.edit {
            edit_drag(&resp, s, Drag::Pad(i, layout.pads[i], Vec2::ZERO), scale, &mut k.skin.layout);
            if resp.clicked() {
                s.selected = i;
            }
        } else {
            if resp.is_pointer_button_down_on() {
                down_on = Some(i);
            } else if resp.clicked() && s.held_pad.is_none() {
                // A tap that pressed and let go within one frame.
                tapped = Some(i);
            }
            resp.on_hover_text(pad_hint(i));
        }
    }
    if let Some(i) = tapped {
        s.selected = i;
        shared.play(UiNote { on: true, pad: i as u8, keys: false, note: 0 });
        shared.play(UiNote { on: false, pad: i as u8, keys: false, note: 0 });
    }
    // Press a pad to play it; let go to release (gate and loop pads stop).
    if down_on != s.held_pad {
        if let Some(prev) = s.held_pad.take() {
            shared.play(UiNote { on: false, pad: prev as u8, keys: false, note: 0 });
        }
        if let Some(i) = down_on {
            s.selected = i;
            shared.play(UiNote { on: true, pad: i as u8, keys: false, note: 0 });
            s.held_pad = Some(i);
        }
    }

    let cell = layout.knob_cell();
    for j in 0..MACROS {
        let kr = at(layout.knobs[j], cell);
        let m = &k.macros[j];
        let v = ctl.macro_value(s, j);
        let dial = Rect::from_center_size(Pos2::new(kr.center().x, kr.top() + layout.knob_size * scale / 2.0), Vec2::splat(layout.knob_size * scale));
        knob_face(&p, dial, v, c(pal.accent), &pal, !m.targets.is_empty());
        let mut name: String = m.name.chars().take(16).collect();
        if s.edit && j == s.macro_sel && s.tab == EditTab::Macros {
            name = format!("› {name}");
        }
        p.text(Pos2::new(kr.center().x, dial.bottom() + 4.0), Align2::CENTER_TOP, name, text((12.0 * scale).clamp(9.0, 13.0)), c(pal.text));
        let resp = ui.interact(kr, ui.id().with(("knob", j)), Sense::click_and_drag());
        if s.edit {
            edit_drag(&resp, s, Drag::Knob(j, layout.knobs[j], Vec2::ZERO), scale, &mut k.skin.layout);
            if resp.clicked() {
                s.macro_sel = j;
                s.tab = EditTab::Macros;
            }
        } else {
            if resp.drag_started() {
                ctl.set_macro(s, j, v, -1);
            }
            if resp.dragged() {
                let d = -resp.drag_delta().y / 160.0;
                ctl.set_macro(s, j, v + d, 0);
            }
            if resp.drag_stopped() {
                ctl.set_macro(s, j, ctl.macro_value(s, j), 1);
            }
            if resp.double_clicked() {
                ctl.set_macro(s, j, 0.0, -1);
                ctl.set_macro(s, j, 0.0, 1);
            }
            let what = if m.targets.is_empty() {
                "Nothing assigned yet: set it up in Edit > Macros.".to_string()
            } else {
                m.targets.iter().map(target_text).collect::<Vec<_>>().join("\n")
            };
            resp.on_hover_text(format!("{} at {:.0}% (Macro {} in your DAW). Drag up or down; double-click for zero.\n{what}", m.name, v * 100.0, j + 1));
        }
    }
}

fn edit_drag(resp: &Response, s: &mut UiState, start: Drag, scale: f32, layout: &mut Layout) {
    if resp.drag_started() {
        s.drag = Some(start);
    }
    if resp.dragged() {
        let delta = resp.drag_delta() / scale;
        match (&mut s.drag, start) {
            (Some(Drag::Pad(i, from, acc)), Drag::Pad(j, ..)) if *i == j => {
                *acc += delta;
                layout.pads[j] = skin::snap([from[0] + acc.x, from[1] + acc.y], [layout.pad_size; 2]);
            }
            (Some(Drag::Knob(i, from, acc)), Drag::Knob(j, ..)) if *i == j => {
                *acc += delta;
                layout.knobs[j] = skin::snap([from[0] + acc.x, from[1] + acc.y], layout.knob_cell());
            }
            _ => {}
        }
    }
    if resp.drag_stopped() {
        s.drag = None;
    }
}

fn knob_face(p: &egui::Painter, r: Rect, v: f32, accent: Color32, pal: &Palette, live: bool) {
    let center = r.center();
    let rad = r.width() / 2.0;
    p.circle_filled(center, rad, mix(c(pal.panel), c(pal.bg_bottom), 0.5));
    p.circle_stroke(center, rad, Stroke::new(1.0_f32, c(pal.edge)));
    let (a0, a1) = (0.75 * std::f32::consts::PI, 2.25 * std::f32::consts::PI);
    let arc = |from: f32, to: f32, rr: f32| -> Vec<Pos2> {
        let n = 40;
        (0..=n).map(|i| {
            let t = from + (to - from) * i as f32 / n as f32;
            center + Vec2::new(t.cos(), t.sin()) * rr
        }).collect()
    };
    let w = (rad * 0.16).max(2.0);
    p.add(egui::Shape::line(arc(a0, a1, rad - w), Stroke::new(w, alpha(c(pal.muted), 0.25))));
    if v > 0.001 {
        let col = if live { accent } else { alpha(accent, 0.45) };
        p.add(egui::Shape::line(arc(a0, a0 + (a1 - a0) * v.clamp(0.0, 1.0), rad - w), Stroke::new(w, col)));
    }
    let t = a0 + (a1 - a0) * v.clamp(0.0, 1.0);
    p.line_segment([center + Vec2::new(t.cos(), t.sin()) * rad * 0.2, center + Vec2::new(t.cos(), t.sin()) * (rad - 2.0 * w)], Stroke::new(2.0_f32, c(pal.text)));
}

/// Shortens a name to `max` characters, keeping a trailing slice number
/// whole ("guilty bars… 12").
pub fn elide_middle(name: &str, max: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max {
        return name.to_string();
    }
    let tail: Vec<char> = match name.rsplit_once(' ') {
        Some((_, n)) if !n.is_empty() && n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit()) => format!(" {n}").chars().collect(),
        _ => vec![],
    };
    let head = max.saturating_sub(tail.len() + 1).max(1);
    chars[..head.min(chars.len())].iter().chain(std::iter::once(&'…')).chain(&tail).collect()
}

fn short_key(k: &str) -> String {
    k.replace(" minor", "m").replace(" major", "")
}

/// The MIDI note a pad answers to, with its name in FL Studio (where MIDI 60 is C5).
pub fn pad_note(pad: usize) -> (u8, String) {
    let n = FIRST_PAD_NOTE + pad as u8;
    (n, format!("{}{}", seeing_sounds_core::analysis::NOTES[(n % 12) as usize], n / 12))
}

fn pad_hint(pad: usize) -> String {
    let (n, fl) = pad_note(pad);
    format!("Pad {}: MIDI note {n} ({fl} in FL Studio's piano roll). Click to play; hold for gate and loop pads.", pad + 1)
}

fn target_text(t: &crate::engine::MacroTarget) -> String {
    let who = t.pad.map_or("every pad".to_string(), |p| format!("pad {}", p + 1));
    format!("{} on {who}: {:+.1} {}", t.param.label(), t.depth, t.param.depth_unit())
}

fn art_texture(ctx: &egui::Context, skin: &Skin, s: &mut UiState) -> Option<TextureHandle> {
    let path = skin.art.clone()?;
    if s.art.as_ref().map(|a| &a.0) != Some(&path) {
        let tex = std::fs::read(&path).ok().and_then(|b| decode_png(&b)).map(|img| ctx.load_texture("stage-art", img, egui::TextureOptions::LINEAR));
        s.art = Some((path, tex));
    }
    s.art.as_ref().and_then(|a| a.1.clone())
}

/// A round knob for a pad setting: drag up/down, double-click for the default.
fn setting_knob(ui: &mut egui::Ui, param: PadParam, st: &mut PadSettings, pal: &Palette) {
    let size = Vec2::new(78.0, 76.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let v = param.get(st);
    let norm = to_norm(param, v);
    let dial = Rect::from_center_size(Pos2::new(r.center().x, r.top() + 22.0), Vec2::splat(40.0));
    knob_face(ui.painter(), dial, norm, c(pal.accent2), pal, true);
    ui.painter().text(Pos2::new(r.center().x, dial.bottom() + 3.0), Align2::CENTER_TOP, param.label(), text(11.0), c(pal.muted));
    ui.painter().text(Pos2::new(r.center().x, dial.bottom() + 17.0), Align2::CENTER_TOP, value_text(param, v), text(11.5), c(pal.text));
    if resp.dragged() {
        let fine = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let n = (norm - resp.drag_delta().y / 180.0 * fine).clamp(0.0, 1.0);
        param.set(st, from_norm(param, n));
    }
    if resp.double_clicked() {
        param.set(st, param.get(&PadSettings::default()));
    }
    resp.on_hover_text(format!("{}: drag up or down (Shift for fine), double-click to reset.", param.label()));
}

/// Knob position (0 to 1) for a value: log for frequency and times.
pub fn to_norm(p: PadParam, v: f32) -> f32 {
    let (lo, hi) = p.range();
    match p {
        PadParam::Attack => (1.0 + v.max(0.0)).ln() / (1.0 + hi).ln(),
        PadParam::Decay | PadParam::Release | PadParam::Cutoff => (v.max(lo) / lo).ln() / (hi / lo).ln(),
        _ => (v - lo) / (hi - lo),
    }
    .clamp(0.0, 1.0)
}

pub fn from_norm(p: PadParam, n: f32) -> f32 {
    let (lo, hi) = p.range();
    let n = n.clamp(0.0, 1.0);
    let v = match p {
        PadParam::Attack => (n * (1.0 + hi).ln()).exp() - 1.0,
        PadParam::Decay | PadParam::Release | PadParam::Cutoff => lo * (hi / lo).powf(n),
        _ => lo + (hi - lo) * n,
    };
    // Tune snaps to whole semitones unless dragged finely.
    if p == PadParam::Tune {
        (v * 100.0).round() / 100.0
    } else {
        v
    }
}

pub fn value_text(p: PadParam, v: f32) -> String {
    let ms = |v: f32| if v >= 1000.0 { format!("{:.2} s", v / 1000.0) } else { format!("{v:.0} ms") };
    match p {
        PadParam::Gain => format!("{v:+.1} dB"),
        PadParam::Pan if v.abs() < 0.005 => "C".into(),
        PadParam::Pan => format!("{} {:.0}", if v < 0.0 { "L" } else { "R" }, v.abs() * 100.0),
        PadParam::Tune => format!("{v:+.2} st"),
        PadParam::Attack | PadParam::Decay | PadParam::Release => ms(v),
        PadParam::Cutoff if v >= 19999.0 => "Open".into(),
        PadParam::Cutoff if v >= 1000.0 => format!("{:.1} kHz", v / 1000.0),
        PadParam::Cutoff => format!("{v:.0} Hz"),
        PadParam::Sustain | PadParam::Resonance => format!("{:.0}%", v * 100.0),
    }
}

fn pad_panel(ui: &mut egui::Ui, k: &mut KitSpec, shared: &Shared, s: &mut UiState) {
    let pal = k.skin.palette.clone();
    let i = s.selected;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("PAD {}", i + 1)).font(display(15.0)).color(c(k.skin.pad_color(i))));
        ui.add(egui::TextEdit::singleline(&mut k.pads[i].name).hint_text("Name").desired_width(150.0));
    });
    let (n, fl) = pad_note(i);
    ui.label(RichText::new(format!("MIDI {n} · {fl} in FL Studio")).size(11.0).color(c(pal.muted)));
    if let Some(src) = k.pads[i].source.and_then(|x| k.sources.get(x)) {
        let tags = src.tags.summary();
        ui.label(RichText::new(format!("{}{}", src.file_name(), if tags.is_empty() { String::new() } else { format!(" · {tags}") })).size(11.0))
            .on_hover_text(&src.path);
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for m in PlayMode::ALL {
            let on = k.pads[i].settings.mode == m;
            let hint = match m {
                PlayMode::OneShot => "Plays the whole slice on every hit.",
                PlayMode::Gate => "Plays while the note is held, then releases.",
                PlayMode::Loop => "Loops the slice while the note is held.",
            };
            if ui.selectable_label(on, m.label()).on_hover_text(hint).clicked() {
                k.pads[i].settings.mode = m;
            }
        }
    });
    let st = &mut k.pads[i].settings;
    for row in [[PadParam::Gain, PadParam::Pan, PadParam::Tune], [PadParam::Attack, PadParam::Decay, PadParam::Sustain], [PadParam::Release, PadParam::Cutoff, PadParam::Resonance]] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for p in row {
                setting_knob(ui, p, st, &pal);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.checkbox(&mut st.reverse, "Reverse");
        let mut keys = k.keys_pad == i;
        if ui.checkbox(&mut keys, "Keys play this pad").on_hover_text("The pad that Keys mode and the keyboard below play.").changed() && keys {
            k.keys_pad = i;
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Clear pad").clicked() {
            k.pads[i] = Default::default();
            k.prune_sources();
        }
        if ui.button("Reset sound").on_hover_text("Settings back to default; the slice stays.").clicked() {
            k.pads[i].settings = PadSettings::default();
        }
    });
    for m in shared.missing() {
        ui.label(RichText::new(m).size(11.0).color(c(pal.accent)));
    }
}

fn edit_panel(ui: &mut egui::Ui, k: &mut KitSpec, ctl: &Ctl, s: &mut UiState) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut s.tab, EditTab::Look, "Look");
        ui.selectable_value(&mut s.tab, EditTab::Macros, "Macros");
    });
    ui.separator();
    match s.tab {
        EditTab::Look => look_panel(ui, k, s),
        EditTab::Macros => macro_panel(ui, k, ctl, s),
    }
}

fn look_panel(ui: &mut egui::Ui, k: &mut KitSpec, s: &mut UiState) {
    let muted = c(k.skin.palette.muted);
    ui.label(RichText::new("Drag pads and knobs on the stage to move them. Save pack keeps the layout and look with the sounds.").size(11.0).color(muted));
    egui::Grid::new("pack").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label("Pack");
        ui.text_edit_singleline(&mut k.name);
        ui.end_row();
        ui.label("By");
        ui.add(egui::TextEdit::singleline(&mut k.author).hint_text("Your name"));
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.label(RichText::new("THEME").size(11.0).color(muted));
    ui.horizontal_wrapped(|ui| {
        for (name, pal) in skin::presets() {
            if ui.selectable_label(k.skin.theme == name, name).clicked() {
                k.skin.theme = name.into();
                k.skin.palette = pal;
            }
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new("COLORS").size(11.0).color(muted));
    let mut changed = false;
    {
        let p = &mut k.skin.palette;
        let mut swatch = |ui: &mut egui::Ui, label: &str, rgb: &mut Rgb| {
            ui.horizontal(|ui| {
                changed |= ui.color_edit_button_srgb(&mut rgb.0).changed();
                ui.label(RichText::new(label).size(11.5));
            });
        };
        egui::Grid::new("colors").num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
            let rows: [(&str, &mut Rgb, &str, &mut Rgb); 5] = [
                ("Background", &mut p.bg_top, "Fade to", &mut p.bg_bottom),
                ("Glow 1", &mut p.glow_a, "Glow 2", &mut p.glow_b),
                ("Panels", &mut p.panel, "Edges", &mut p.edge),
                ("Text", &mut p.text, "Quiet text", &mut p.muted),
                ("Accent", &mut p.accent, "Accent 2", &mut p.accent2),
            ];
            for (a, ca, b, cb) in rows {
                swatch(ui, a, ca);
                swatch(ui, b, cb);
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pad rows").size(11.5));
            for col in p.pads.iter_mut() {
                changed |= ui.color_edit_button_srgb(&mut col.0).changed();
            }
        });
    }
    if changed {
        k.skin.theme = "Custom".into();
    }
    ui.add_space(4.0);
    ui.label(RichText::new("ART AND SHAPE").size(11.0).color(muted));
    ui.horizontal(|ui| {
        if ui.button("Background art…").on_hover_text("A PNG behind the stage, cropped to fill it. Your own artwork only.").clicked() {
            pick(Pick::Art, s);
        }
        if k.skin.art.is_some() && ui.button("Remove").clicked() {
            k.skin.art = None;
            s.art = None;
        }
    });
    ui.add(egui::Slider::new(&mut k.skin.art_opacity, 0.0..=1.0).text("Art"));
    ui.add(egui::Slider::new(&mut k.skin.roundness, 0.0..=60.0).text("Rounding"));
    let mut ps = k.skin.layout.pad_size;
    if ui.add(egui::Slider::new(&mut ps, skin::PAD_SIZES.0..=skin::PAD_SIZES.1).text("Pad size")).changed() {
        k.skin.layout.pad_size = ps;
        k.skin.layout.normalize();
    }
    let mut ks = k.skin.layout.knob_size;
    if ui.add(egui::Slider::new(&mut ks, skin::KNOB_SIZES.0..=skin::KNOB_SIZES.1).text("Knob size")).changed() {
        k.skin.layout.knob_size = ks;
        k.skin.layout.normalize();
    }
    if ui.button("Reset layout").clicked() {
        k.skin.layout = Layout::default();
    }
}

fn macro_panel(ui: &mut egui::Ui, k: &mut KitSpec, ctl: &Ctl, s: &mut UiState) {
    let muted = c(k.skin.palette.muted);
    ui.horizontal(|ui| {
        for j in 0..MACROS {
            ui.selectable_value(&mut s.macro_sel, j, format!("{}", j + 1));
        }
    });
    let j = s.macro_sel.min(MACROS - 1);
    let m: &mut MacroSpec = &mut k.macros[j];
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.text_edit_singleline(&mut m.name);
    });
    ui.label(
        RichText::new(format!(
            "Your DAW sees this knob as \"Macro {}\" (automate it there). At zero it does nothing; turned up, it moves each target by up to its depth.",
            j + 1
        ))
        .size(11.0)
        .color(muted),
    );
    ui.horizontal(|ui| {
        ui.label("Starts at");
        let mut v = m.value * 100.0;
        if ui.add(egui::DragValue::new(&mut v).range(0.0..=100.0).suffix("%").speed(0.5)).on_hover_text("Where the knob is set when the pack is opened.").changed() {
            m.value = v / 100.0;
        }
        if ui.button("Use now").on_hover_text("Takes the knob's current position.").clicked() {
            m.value = ctl.macro_value(s, j);
        }
    });
    ui.add_space(4.0);
    let mut remove = None;
    for (ti, t) in m.targets.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}", ti + 1)).size(11.0).color(muted));
            egui::ComboBox::from_id_salt(("tpad", j, ti))
                .width(80.0)
                .selected_text(t.pad.map_or("All pads".to_string(), |p| format!("Pad {}", p + 1)))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut t.pad, None, "All pads");
                    for p in 0..PADS as u8 {
                        ui.selectable_value(&mut t.pad, Some(p), format!("Pad {}", p + 1));
                    }
                });
            let before = t.param;
            egui::ComboBox::from_id_salt(("tparam", j, ti)).width(78.0).selected_text(t.param.label()).show_ui(ui, |ui| {
                for p in PadParam::ALL {
                    ui.selectable_value(&mut t.param, p, p.label());
                }
            });
            if t.param != before {
                t.depth = t.depth.clamp(-t.param.depth_limit(), t.param.depth_limit());
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new("moves it by up to").size(11.0).color(muted));
            let lim = t.param.depth_limit();
            let speed = lim / 200.0;
            ui.add(egui::DragValue::new(&mut t.depth).range(-lim..=lim).speed(speed).suffix(format!(" {}", t.param.depth_unit())).max_decimals(2));
            if ui.small_button("×").clicked() {
                remove = Some(ti);
            }
        });
    }
    if let Some(ti) = remove {
        m.targets.remove(ti);
    }
    if ui.button("+ Add target").clicked() {
        m.targets.push(crate::engine::MacroTarget { pad: None, param: PadParam::Cutoff, depth: -4.0 });
    }
}

fn keyboard(ui: &mut egui::Ui, r: Rect, k: &KitSpec, shared: &Shared, s: &mut UiState) {
    let pal = &k.skin.palette;
    let p = ui.painter_at(r);
    let is_black = |n: u8| matches!(n % 12, 1 | 3 | 6 | 8 | 10);
    let whites: Vec<u8> = (KEYBOARD.0..KEYBOARD.1).filter(|n| !is_black(*n)).collect();
    let ww = r.width() / whites.len() as f32;
    let mut rects: Vec<(u8, Rect)> = vec![];
    for (wi, &n) in whites.iter().enumerate() {
        rects.push((n, Rect::from_min_size(Pos2::new(r.left() + wi as f32 * ww, r.top()), Vec2::new(ww - 1.0, r.height()))));
    }
    let mut blacks = vec![];
    for (wi, &n) in whites.iter().enumerate() {
        if n + 1 < KEYBOARD.1 && is_black(n + 1) {
            let x = r.left() + (wi as f32 + 1.0) * ww - ww * 0.3;
            blacks.push((n + 1, Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(ww * 0.6, r.height() * 0.6))));
        }
    }
    let held = s.held_key;
    let accent = c(pal.accent2);
    for &(n, kr) in &rects {
        let on = held == Some(n);
        p.rect_filled(kr, 3.0, if on { accent } else { mix(c(pal.text), c(pal.panel), 0.08) });
        if n % 12 == 0 {
            p.text(Pos2::new(kr.left() + 3.0, kr.bottom() - 3.0), Align2::LEFT_BOTTOM, format!("C{}", n / 12), text(9.5), Color32::from_gray(70));
        }
        if n == KEYS_ROOT {
            // The pad's own pitch.
            p.circle_filled(Pos2::new(kr.center().x, kr.bottom() - 18.0), 3.0, c(pal.accent));
        }
    }
    for &(n, kr) in &blacks {
        let on = held == Some(n);
        p.rect_filled(kr, 2.0, if on { accent } else { mix(c(pal.panel), Color32::BLACK, 0.5) });
    }
    let resp = ui.interact(r, ui.id().with("keyboard"), Sense::click_and_drag());
    let pointer = if resp.is_pointer_button_down_on() { resp.interact_pointer_pos() } else { None };
    let hit = pointer.and_then(|pos| blacks.iter().chain(rects.iter()).find(|(_, kr)| kr.contains(pos)).map(|(n, _)| *n));
    if hit != s.held_key {
        if let Some(prev) = s.held_key.take() {
            shared.play(UiNote { on: false, pad: s.selected as u8, keys: true, note: prev });
        }
        if let Some(n) = hit {
            shared.play(UiNote { on: true, pad: s.selected as u8, keys: true, note: n });
            s.held_key = Some(n);
        }
    }
    if hit.is_none() && s.held_key.is_none() && resp.clicked() {
        let tap = resp.interact_pointer_pos().and_then(|pos| blacks.iter().chain(rects.iter()).find(|(_, kr)| kr.contains(pos)).map(|(n, _)| *n));
        if let Some(n) = tap {
            shared.play(UiNote { on: true, pad: s.selected as u8, keys: true, note: n });
            shared.play(UiNote { on: false, pad: s.selected as u8, keys: true, note: n });
        }
    }
    if hit.is_none() {
        resp.on_hover_text(format!("Plays pad {} chromatically; the dot (C5 in FL Studio, MIDI 60) is its own pitch.", s.selected + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knob_mappings_round_trip() {
        for p in PadParam::ALL {
            let (lo, hi) = p.range();
            for v in [lo, (lo + hi) / 2.0, hi] {
                let back = from_norm(p, to_norm(p, v));
                assert!((back - v).abs() <= (hi - lo) * 1e-3 + 0.01, "{p:?} {v} -> {back}");
            }
        }
        // 1 kHz sits about 60% of the way up a 40 Hz to 20 kHz cutoff knob.
        assert!((to_norm(PadParam::Cutoff, 1000.0) - 0.518).abs() < 0.01);
    }

    #[test]
    fn value_labels() {
        assert_eq!(value_text(PadParam::Pan, 0.0), "C");
        assert_eq!(value_text(PadParam::Pan, -0.3), "L 30");
        assert_eq!(value_text(PadParam::Cutoff, 20000.0), "Open");
        assert_eq!(value_text(PadParam::Cutoff, 2400.0), "2.4 kHz");
        assert_eq!(value_text(PadParam::Release, 1500.0), "1.50 s");
        assert_eq!(value_text(PadParam::Tune, 7.0), "+7.00 st");
    }

    #[test]
    fn long_names_keep_their_ends() {
        assert_eq!(elide_middle("guilty bars 17-20 12", 14), "guilty bar… 12");
        assert_eq!(elide_middle("A very long sample name", 10), "A very lo…");
        assert_eq!(elide_middle("Kick", 14), "Kick");
    }

    #[test]
    fn pad_notes_in_fl_studio_names() {
        assert_eq!(pad_note(0), (36, "C3".to_string()));
        assert_eq!(pad_note(15), (51, "D#4".to_string()));
    }

    #[test]
    fn stage_keeps_its_shape() {
        let (r, s) = stage_frame(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 360.0)));
        assert_eq!(s, 1.0);
        assert_eq!(r.width(), 640.0);
        let (r, s) = stage_frame(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 720.0)));
        assert_eq!((s, r.height()), (0.5, 180.0));
    }

    #[test]
    fn decodes_rgb_and_gray_pngs() {
        for (ct, ch) in [(png::ColorType::Rgb, 3), (png::ColorType::Grayscale, 1), (png::ColorType::Rgba, 4)] {
            let mut bytes = vec![];
            {
                let mut e = png::Encoder::new(&mut bytes, 2, 2);
                e.set_color(ct);
                e.set_depth(png::BitDepth::Eight);
                // Opaque pixels of 200 (alpha 255 for RGBA).
                let px: Vec<u8> = (0..4 * ch).map(|i| if ch == 4 && i % 4 == 3 { 255 } else { 200 }).collect();
                e.write_header().unwrap().write_image_data(&px).unwrap();
            }
            let img = decode_png(&bytes).expect("decoded");
            assert_eq!(img.size, [2, 2]);
            assert_eq!(img.pixels[0].r(), 200);
        }
        assert!(decode_png(b"nope").is_none());
    }

    /// Drives the real window headless: clicks each button that asks for a
    /// file, the way a user would, and checks that no file window opens
    /// inside a frame (what crashed FL Studio on Mac in 0.3.0), only once the
    /// frame is done, and that chosen samples land on the pads.
    mod file_windows {
        use super::*;
        use crate::audio_file::write_wav;
        use crate::picker::tests::{in_frame, reset, run_loop, IN_FRAME, LATER, QUEUE, SHOWN};
        use egui::epaint::ClippedShape;
        use egui::{Event, PointerButton, RawInput, Shape};

        struct Window {
            ctx: egui::Context,
            params: Arc<SamplerParams>,
            shared: Arc<Shared>,
            s: UiState,
            events: Vec<Event>,
            shapes: Vec<ClippedShape>,
        }

        impl Window {
            fn new() -> Self {
                let (params, shared) = crate::Sampler::default().parts();
                let mut s = UiState { picker: Picker::new(Some(LATER)), ..UiState::default() };
                let ctx = egui::Context::default();
                setup(&ctx, &mut s);
                let mut w = Self { ctx, params, shared, s, events: vec![], shapes: vec![] };
                w.frame();
                w
            }

            /// One frame, inside baseview's borrow as in the plug-in.
            fn frame(&mut self) {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 1600.0))),
                    events: std::mem::take(&mut self.events),
                    ..RawInput::default()
                };
                let (ctx, params, shared, s) = (&self.ctx, &self.params, &self.shared, &mut self.s);
                let out = in_frame(|| ctx.run(input, |ctx| draw(ctx, params, shared, None, s, None)));
                self.shapes = out.shapes;
            }

            /// Where a label was drawn last frame.
            fn find(&self, label: &str) -> Option<Rect> {
                fn walk(shape: &Shape, label: &str) -> Option<Rect> {
                    match shape {
                        Shape::Text(t) if t.galley.text() == label => Some(t.galley.rect.translate(t.pos.to_vec2())),
                        Shape::Vec(v) => v.iter().find_map(|x| walk(x, label)),
                        _ => None,
                    }
                }
                self.shapes.iter().find_map(|c| walk(&c.shape, label))
            }

            fn click(&mut self, label: &str) {
                let at = self.find(label).unwrap_or_else(|| panic!("\"{label}\" isn't on screen")).center();
                let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
                self.events.extend([Event::PointerMoved(at), press(true)]);
                self.frame();
                self.events.push(press(false));
                self.frame();
                // What the click opened (a menu, say) is drawn on the next one.
                self.frame();
            }
        }

        fn shown() -> (usize, usize) {
            (SHOWN.with(|n| n.get()), IN_FRAME.with(|n| n.get()))
        }

        fn queued() -> usize {
            QUEUE.with(|q| q.borrow().len())
        }

        #[test]
        fn load_samples_opens_after_the_frame_and_fills_pads() {
            let dir = std::env::temp_dir().join(format!("ss-sampler-pick-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let files: Vec<PathBuf> = ["kick", "snare"].iter().map(|n| dir.join(format!("{n}.wav"))).collect();
            for f in &files {
                write_wav(f, 44100, &[vec![0.25; 4410]]).unwrap();
            }
            reset(files.clone());
            let mut w = Window::new();
            w.click("Load samples…");
            assert_eq!(queued(), 1, "the click asks for a file window");
            assert_eq!(shown(), (0, 0), "and none opens inside the frame");
            w.click("Load samples…");
            assert_eq!(queued(), 1, "a second click doesn't ask again");
            run_loop();
            assert_eq!(shown(), (1, 0), "it opens after the frame, with nothing borrowed");
            w.frame();
            let k = w.shared.kit.lock().unwrap().clone();
            let on = |pad: usize| k.pads[pad].source.and_then(|i| k.sources.get(i)).map(|x| PathBuf::from(&x.path));
            assert_eq!((on(0), on(1)), (Some(files[0].clone()), Some(files[1].clone())));
            assert!(w.s.prompt.is_none());
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn open_pack_and_background_art_wait_for_the_frame_too() {
            reset(vec![]);
            let mut w = Window::new();
            w.click("Kit");
            w.click("Open pack…");
            assert_eq!((queued(), shown()), (1, (0, 0)));
            run_loop();
            assert_eq!(shown(), (1, 0));
            w.frame();

            w.click("Edit");
            w.click("Background art…");
            assert_eq!((queued(), shown()), (1, (1, 0)));
            run_loop();
            assert_eq!(shown(), (2, 0));
            w.frame();
            assert!(w.shared.kit.lock().unwrap().skin.art.is_none(), "cancelled: nothing changes");
        }
    }
}
