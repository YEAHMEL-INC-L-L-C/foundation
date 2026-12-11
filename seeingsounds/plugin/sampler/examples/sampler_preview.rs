//! Opens the Sampler's window outside a DAW, to check the design:
//!
//!     cargo run -p seeing_sounds_sampler --example sampler_preview
//!
//! SS_PREVIEW_LOAD=a.wav;b.wav loads samples onto pads 1, 2, ...;
//! SS_PREVIEW_CHOP=1 then chops pad 1 on its hits; SS_PREVIEW_EDIT=look or
//! =macros opens edit mode; SS_PREVIEW_THEME=Tide picks a look;
//! SS_PREVIEW_SIZE=1000x680 sets the window size. Nothing plays: there's no
//! audio thread here.

use eframe::egui;
use seeing_sounds_sampler::editor::{self, draw, setup, EditTab, UiState, DEFAULT_SIZE};
use seeing_sounds_sampler::{chop, skin, Sampler};
use std::path::PathBuf;

fn main() -> eframe::Result {
    let plugin = Sampler::default();
    let (params, shared) = plugin.parts();
    let mut s = UiState::default();
    if let Ok(list) = std::env::var("SS_PREVIEW_LOAD") {
        let paths: Vec<PathBuf> = list.split(';').filter(|p| !p.is_empty()).map(PathBuf::from).collect();
        let mut k = shared.kit.lock().unwrap().clone();
        editor::load_samples(&paths, &mut k, &shared, &mut s);
        // Read tags here, so the first frame shows them.
        for src in &mut k.sources {
            if let Ok(x) = shared.sample(&src.path) {
                src.tags = chop::tag(&x.mono(), x.rate);
            }
        }
        if std::env::var("SS_PREVIEW_CHOP").is_ok() {
            if let Some(x) = k.pads[0].source.and_then(|i| k.sources.get(i)).and_then(|src| shared.sample(&src.path).ok()) {
                let slices = chop::onset_slices(&x.mono(), x.rate, chop::ENGINE_GAP_S, 16);
                k.assign_slices(k.pads[0].source.unwrap(), &slices, 0);
            }
        }
        *shared.kit.lock().unwrap() = k;
        shared.publish();
    }
    if let Ok(theme) = std::env::var("SS_PREVIEW_THEME") {
        if let Some((name, pal)) = skin::presets().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(&theme)) {
            let mut k = shared.kit.lock().unwrap();
            k.skin.theme = name.into();
            k.skin.palette = pal;
        }
    }
    match std::env::var("SS_PREVIEW_EDIT").as_deref() {
        Ok("look") => s.edit = true,
        Ok("macros") => {
            s.edit = true;
            s.tab = EditTab::Macros;
        }
        _ => {}
    }
    s.preview_macros[0] = 0.35;
    s.preview_macros[3] = 0.7;
    s.say("Preview: no audio here. Load the plug-in in a DAW to hear it.", false);
    let (w, h) = std::env::var("SS_PREVIEW_SIZE")
        .ok()
        .and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
        })
        .unwrap_or((DEFAULT_SIZE.0 as f32, DEFAULT_SIZE.1 as f32));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([w, h]).with_title("Seeing Sounds Sampler (preview)"),
        ..Default::default()
    };
    let mut ready = false;
    eframe::run_simple_native("Seeing Sounds Sampler", options, move |ctx, _frame| {
        if !ready {
            // Fonts set here take effect from the next frame.
            setup(ctx, &mut s);
            ready = true;
            ctx.request_repaint();
            return;
        }
        draw(ctx, &params, &shared, None, &mut s, None);
    })
}
