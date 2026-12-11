//! How the sampler looks: a palette, optional background art, and where the
//! pads and macro knobs sit on the stage. Saved with the kit and in packs.
//!
//! The stage is laid out on a fixed 640 x 360 canvas that's scaled to fit
//! the window, so a pack's layout looks the same at any window size.
//! Every built-in look is drawn from flat colors and gradients in code: no
//! images ship with the plug-in.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const STAGE_W: f32 = 640.0;
pub const STAGE_H: f32 = 360.0;
/// Edit mode snaps positions to this grid.
pub const GRID: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const fn hex(v: u32) -> Self {
        Rgb([(v >> 16) as u8, (v >> 8) as u8, v as u8])
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0[0], self.0[1], self.0[2])
    }

    pub fn parse(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 {
            return None;
        }
        u32::from_str_radix(h, 16).ok().map(Rgb::hex)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("not a #rrggbb color: {s}")))
    }
}

/// A look's colors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    /// The background, top to bottom.
    pub bg_top: Rgb,
    pub bg_bottom: Rgb,
    /// Two soft glows behind the stage (upper left, upper right).
    pub glow_a: Rgb,
    pub glow_b: Rgb,
    pub panel: Rgb,
    pub edge: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
    /// Pad colors, one per row of the default grid (cycled).
    pub pads: Vec<Rgb>,
}

impl Default for Palette {
    fn default() -> Self {
        vice_city()
    }
}

/// Midnight purple, hot pink neon and a sunset: the Seeing Sounds app's look.
pub fn vice_city() -> Palette {
    Palette {
        bg_top: Rgb::hex(0x0a0418),
        bg_bottom: Rgb::hex(0x1c0838),
        glow_a: Rgb::hex(0xff2d95),
        glow_b: Rgb::hex(0x9b5cff),
        panel: Rgb::hex(0x140a26),
        edge: Rgb::hex(0x3a2360),
        text: Rgb::hex(0xf7f5f6),
        muted: Rgb::hex(0xa99bc4),
        accent: Rgb::hex(0xff2d95),
        accent2: Rgb::hex(0x2de2e6),
        pads: vec![Rgb::hex(0xff2d95), Rgb::hex(0xc43bff), Rgb::hex(0xff9f43), Rgb::hex(0x2de2e6)],
    }
}

/// The built-in looks, by name. "Vice City" is the default.
pub fn presets() -> Vec<(&'static str, Palette)> {
    vec![
        ("Vice City", vice_city()),
        (
            // The analyzer's look: black with the SS mark's red and pink.
            "Mark",
            Palette {
                bg_top: Rgb::hex(0x050506),
                bg_bottom: Rgb::hex(0x0f0e10),
                glow_a: Rgb::hex(0xfc0111),
                glow_b: Rgb::hex(0xfb046e),
                panel: Rgb::hex(0x0f0e10),
                edge: Rgb::hex(0x242226),
                text: Rgb::hex(0xf7f5f6),
                muted: Rgb::hex(0x8e888c),
                accent: Rgb::hex(0xfb046e),
                accent2: Rgb::hex(0xfc0111),
                pads: vec![Rgb::hex(0xfc0111), Rgb::hex(0xfb046e), Rgb::hex(0xf7f5f6), Rgb::hex(0x8e888c)],
            },
        ),
        (
            // Off-white paper and ink.
            "Paper",
            Palette {
                bg_top: Rgb::hex(0xf1ece2),
                bg_bottom: Rgb::hex(0xe2d9c8),
                glow_a: Rgb::hex(0xffffff),
                glow_b: Rgb::hex(0xd8cdb8),
                panel: Rgb::hex(0xfaf7f0),
                edge: Rgb::hex(0xc9bea9),
                text: Rgb::hex(0x1b1918),
                muted: Rgb::hex(0x6f675c),
                accent: Rgb::hex(0xd6262f),
                accent2: Rgb::hex(0x1b1918),
                pads: vec![Rgb::hex(0x1b1918), Rgb::hex(0xd6262f), Rgb::hex(0x6f675c), Rgb::hex(0xa8946f)],
            },
        ),
        (
            // Deep water with cyan and mint.
            "Tide",
            Palette {
                bg_top: Rgb::hex(0x02121a),
                bg_bottom: Rgb::hex(0x06262e),
                glow_a: Rgb::hex(0x2de2e6),
                glow_b: Rgb::hex(0x1f6fff),
                panel: Rgb::hex(0x0a1d26),
                edge: Rgb::hex(0x1d4450),
                text: Rgb::hex(0xeafcff),
                muted: Rgb::hex(0x86aab3),
                accent: Rgb::hex(0x2de2e6),
                accent2: Rgb::hex(0x7cf5c8),
                pads: vec![Rgb::hex(0x2de2e6), Rgb::hex(0x7cf5c8), Rgb::hex(0x1f6fff), Rgb::hex(0xb3f0ff)],
            },
        ),
        (
            // Embers: dark brown, orange and red.
            "Ember",
            Palette {
                bg_top: Rgb::hex(0x120604),
                bg_bottom: Rgb::hex(0x2a0d06),
                glow_a: Rgb::hex(0xff9f43),
                glow_b: Rgb::hex(0xff3b1f),
                panel: Rgb::hex(0x1e0b07),
                edge: Rgb::hex(0x4a2216),
                text: Rgb::hex(0xfff3e8),
                muted: Rgb::hex(0xc29a85),
                accent: Rgb::hex(0xff9f43),
                accent2: Rgb::hex(0xff3b1f),
                pads: vec![Rgb::hex(0xff3b1f), Rgb::hex(0xff9f43), Rgb::hex(0xffd166), Rgb::hex(0xfff3e8)],
            },
        ),
    ]
}

/// Where things sit on the 640 x 360 stage: each pad's and knob's top-left
/// corner, and their sizes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub pads: Vec<[f32; 2]>,
    pub knobs: Vec<[f32; 2]>,
    pub pad_size: f32,
    pub knob_size: f32,
}

pub const PAD_SIZES: (f32, f32) = (40.0, 120.0);
pub const KNOB_SIZES: (f32, f32) = (32.0, 96.0);

impl Default for Layout {
    fn default() -> Self {
        // A 4 x 4 grid on the left (pad 1 bottom left, like a drum machine)
        // and the eight knobs in two columns on the right.
        let (size, gap) = (76.0, 8.0);
        let mut pads = Vec::with_capacity(16);
        for i in 0..16 {
            let (row, col) = (i / 4, i % 4);
            pads.push([16.0 + col as f32 * (size + gap), 16.0 + (3 - row) as f32 * (size + gap)]);
        }
        let knobs = (0..8).map(|i| [384.0 + (i % 2) as f32 * 128.0, 16.0 + (i / 2) as f32 * 84.0]).collect();
        Self { pads, knobs, pad_size: size, knob_size: 56.0 }
    }
}

impl Layout {
    /// Fills in missing positions from the default and keeps everything on the stage.
    pub fn normalize(&mut self) {
        let d = Layout::default();
        self.pad_size = finite_or(self.pad_size, d.pad_size).clamp(PAD_SIZES.0, PAD_SIZES.1);
        self.knob_size = finite_or(self.knob_size, d.knob_size).clamp(KNOB_SIZES.0, KNOB_SIZES.1);
        self.pads.truncate(16);
        self.pads.extend_from_slice(&d.pads[self.pads.len()..]);
        self.knobs.truncate(8);
        self.knobs.extend_from_slice(&d.knobs[self.knobs.len()..]);
        let (ps, ks) = (self.pad_size, self.knob_cell());
        for p in &mut self.pads {
            *p = clamp_on_stage(*p, [ps, ps]);
        }
        for k in &mut self.knobs {
            *k = clamp_on_stage(*k, ks);
        }
    }

    /// A knob's whole cell: the dial and its name underneath.
    pub fn knob_cell(&self) -> [f32; 2] {
        [self.knob_size + 48.0, self.knob_size + 22.0]
    }
}

fn finite_or(v: f32, d: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        d
    }
}

/// Snaps a dragged position to the grid and keeps a `size` box on the stage.
pub fn snap(p: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    clamp_on_stage([(p[0] / GRID).round() * GRID, (p[1] / GRID).round() * GRID], size)
}

fn clamp_on_stage(p: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let x = finite_or(p[0], 0.0).clamp(0.0, (STAGE_W - size[0]).max(0.0));
    let y = finite_or(p[1], 0.0).clamp(0.0, (STAGE_H - size[1]).max(0.0));
    [x, y]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Skin {
    /// The preset it started from ("Vice City", ...), or "Custom".
    pub theme: String,
    pub palette: Palette,
    /// Background art for the stage: a PNG, by path (in a pack, by its name
    /// in the zip).
    pub art: Option<String>,
    /// 0 to 1.
    pub art_opacity: f32,
    /// Pad corner rounding, in stage units.
    pub roundness: f32,
    pub layout: Layout,
}

impl Default for Skin {
    fn default() -> Self {
        Self { theme: "Vice City".into(), palette: vice_city(), art: None, art_opacity: 0.6, roundness: 10.0, layout: Layout::default() }
    }
}

impl Skin {
    pub fn normalize(&mut self) {
        self.layout.normalize();
        if self.palette.pads.is_empty() {
            self.palette.pads = vice_city().pads;
        }
        self.art_opacity = finite_or(self.art_opacity, 0.6).clamp(0.0, 1.0);
        self.roundness = finite_or(self.roundness, 10.0).clamp(0.0, 60.0);
    }

    pub fn pad_color(&self, pad: usize) -> Rgb {
        let p = &self.palette.pads;
        p[(pad / 4) % p.len().max(1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_round_trip_as_hex() {
        let c = Rgb::hex(0xff2d95);
        assert_eq!(c.to_hex(), "#ff2d95");
        assert_eq!(Rgb::parse("#FF2D95"), Some(c));
        assert_eq!(Rgb::parse("pink"), None);
        let json = serde_json::to_string(&vice_city()).unwrap();
        assert!(json.contains("\"accent\":\"#ff2d95\""));
        let back: Palette = serde_json::from_str(&json).unwrap();
        assert_eq!(back, vice_city());
    }

    #[test]
    fn default_layout_fits_and_does_not_overlap() {
        let l = Layout::default();
        let mut boxes: Vec<[f32; 4]> = l.pads.iter().map(|p| [p[0], p[1], l.pad_size, l.pad_size]).collect();
        let k = l.knob_cell();
        boxes.extend(l.knobs.iter().map(|p| [p[0], p[1], k[0], k[1]]));
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[0] + a[2] <= STAGE_W && a[1] + a[3] <= STAGE_H, "box {i} {a:?}");
            for b in &boxes[i + 1..] {
                let apart = a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        // Pad 1 sits bottom left.
        assert!(l.pads[0][1] > l.pads[12][1]);
    }

    #[test]
    fn normalize_repairs_a_hand_edited_layout() {
        let mut l: Layout = serde_json::from_str(r#"{"pads": [[-50, 9000]], "pad_size": 500}"#).unwrap();
        l.normalize();
        assert_eq!(l.pads.len(), 16);
        assert_eq!(l.knobs.len(), 8);
        assert_eq!(l.pad_size, PAD_SIZES.1);
        assert_eq!(l.pads[0], [0.0, STAGE_H - PAD_SIZES.1]);
        assert_eq!(snap([13.0, 21.0], [10.0, 10.0]), [16.0, 24.0]);
    }
}
