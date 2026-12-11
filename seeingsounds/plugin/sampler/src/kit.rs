//! The kit as saved: which sample and slice each pad plays, its settings,
//! the macros, and the skin. It's saved with the DAW project (with file
//! paths; the audio itself stays in your files) and, as `pack.json`, inside
//! packs.
//!
//! A pack is a zip: `pack.json`, the samples under `samples/`, and any
//! background art under `art/`. Opening one copies it into
//! `Music/Seeing Sounds/Packs/<name>/` so the project can find the files again.

use crate::chop::Tags;
use crate::engine::{Kit, MacroTarget, PadParam, PadRt, PadSettings, SampleData, MACROS, PADS};
use crate::skin::Skin;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const PACK_FORMAT: &str = "seeing-sounds-pack";
pub const PACK_VERSION: u32 = 1;
/// The most a pack may unpack to.
pub const MAX_PACK_BYTES: u64 = 1 << 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceSpec {
    /// An absolute path in a project; `samples/<file>` inside a pack.
    pub path: String,
    pub tags: Tags,
}

impl SourceSpec {
    pub fn file_name(&self) -> String {
        Path::new(&self.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.path.clone())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PadSpec {
    pub name: String,
    /// Index into `sources`.
    pub source: Option<usize>,
    /// The slice, in the sample's frames. `end` 0 means to the end.
    pub start: usize,
    pub end: usize,
    pub settings: PadSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroSpec {
    pub name: String,
    /// Where the knob starts when the pack is opened (0 to 1).
    pub value: f32,
    pub targets: Vec<MacroTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KitSpec {
    pub format: String,
    pub version: u32,
    pub name: String,
    pub author: String,
    pub sources: Vec<SourceSpec>,
    pub pads: Vec<PadSpec>,
    pub macros: Vec<MacroSpec>,
    /// The pad that keys mode (and the window's keyboard) plays.
    pub keys_pad: usize,
    pub skin: Skin,
}

/// The macros a new kit starts with: four that do something useful at once,
/// and four free ones. All do nothing at zero.
pub fn default_macros() -> Vec<MacroSpec> {
    let all = |param, depth| MacroTarget { pad: None, param, depth };
    let mut m = vec![
        MacroSpec { name: "Darken".into(), value: 0.0, targets: vec![all(PadParam::Cutoff, -6.0)] },
        MacroSpec { name: "Drop".into(), value: 0.0, targets: vec![all(PadParam::Tune, -12.0)] },
        MacroSpec { name: "Swell".into(), value: 0.0, targets: vec![all(PadParam::Attack, 300.0)] },
        MacroSpec {
            name: "Tail".into(),
            value: 0.0,
            targets: vec![all(PadParam::Release, 3.0), all(PadParam::Decay, 2.0)],
        },
    ];
    m.extend((m.len()..MACROS).map(|i| MacroSpec { name: format!("Macro {}", i + 1), ..Default::default() }));
    m
}

impl Default for KitSpec {
    fn default() -> Self {
        let mut k = Self {
            format: PACK_FORMAT.into(),
            version: PACK_VERSION,
            name: "New kit".into(),
            author: String::new(),
            sources: vec![],
            pads: vec![],
            macros: default_macros(),
            keys_pad: 0,
            skin: Skin::default(),
        };
        k.normalize();
        k
    }
}

impl KitSpec {
    /// 16 pads, 8 macros, valid indices and ranges, whatever was loaded.
    pub fn normalize(&mut self) {
        self.pads.truncate(PADS);
        while self.pads.len() < PADS {
            self.pads.push(PadSpec::default());
        }
        let n = self.sources.len();
        for p in &mut self.pads {
            if p.source.is_some_and(|s| s >= n) {
                p.source = None;
            }
            for param in PadParam::ALL {
                let v = param.get(&p.settings);
                param.set(&mut p.settings, v);
            }
        }
        self.macros.truncate(MACROS);
        while self.macros.len() < MACROS {
            let i = self.macros.len();
            self.macros.push(MacroSpec { name: format!("Macro {}", i + 1), ..Default::default() });
        }
        for m in &mut self.macros {
            m.value = if m.value.is_finite() { m.value.clamp(0.0, 1.0) } else { 0.0 };
            m.targets.retain(|t| t.pad.map_or(true, |p| (p as usize) < PADS) && t.depth.is_finite());
            for t in &mut m.targets {
                let lim = t.param.depth_limit();
                t.depth = t.depth.clamp(-lim, lim);
            }
        }
        self.keys_pad = self.keys_pad.min(PADS - 1);
        self.skin.normalize();
    }

    /// Adds a source (or finds it, by path) and returns its index.
    pub fn add_source(&mut self, path: &str, tags: Tags) -> usize {
        if let Some(i) = self.sources.iter().position(|s| s.path == path) {
            self.sources[i].tags = tags;
            return i;
        }
        self.sources.push(SourceSpec { path: path.into(), tags });
        self.sources.len() - 1
    }

    /// Drops sources no pad uses, renumbering the pads'.
    pub fn prune_sources(&mut self) {
        let used: Vec<bool> = (0..self.sources.len()).map(|i| self.pads.iter().any(|p| p.source == Some(i))).collect();
        let mut map = vec![None; self.sources.len()];
        let mut kept = vec![];
        for (i, s) in std::mem::take(&mut self.sources).into_iter().enumerate() {
            if used[i] {
                map[i] = Some(kept.len());
                kept.push(s);
            }
        }
        self.sources = kept;
        for p in &mut self.pads {
            p.source = p.source.and_then(|s| map[s]);
        }
    }

    /// Puts slices of source `src` on pads `first..`, one per slice (as many
    /// as fit), named after the source.
    pub fn assign_slices(&mut self, src: usize, slices: &[(usize, usize)], first: usize) -> usize {
        let base = self.sources.get(src).map(|s| s.file_name()).unwrap_or_default();
        let stem = base.rsplit_once('.').map_or(base.as_str(), |(a, _)| a).to_string();
        let mut n = 0;
        for (k, &(a, b)) in slices.iter().enumerate() {
            let Some(p) = self.pads.get_mut(first + k) else { break };
            p.source = Some(src);
            p.start = a;
            p.end = b;
            p.name = if slices.len() > 1 { format!("{stem} {}", k + 1) } else { stem.clone() };
            n += 1;
        }
        self.prune_sources();
        n
    }

    /// The kit for the audio thread, with samples from `samples` (by path).
    pub fn build(&self, samples: &HashMap<String, Arc<SampleData>>) -> Kit {
        let mut kit = Kit { keys_pad: self.keys_pad.min(PADS - 1), ..Default::default() };
        for (rt, p) in kit.pads.iter_mut().zip(&self.pads) {
            rt.settings = p.settings;
            let Some(sample) = p.source.and_then(|s| self.sources.get(s)).and_then(|s| samples.get(&s.path)) else {
                continue;
            };
            let frames = sample.frames();
            let end = if p.end == 0 { frames } else { p.end.min(frames) };
            let start = p.start.min(end);
            if end > start {
                *rt = PadRt { sample: Some(sample.clone()), start, end, settings: p.settings };
            }
        }
        for (dst, m) in kit.macros.iter_mut().zip(&self.macros) {
            dst.clone_from(&m.targets);
        }
        kit
    }
}

/// A name that's safe as a file name on every system.
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.()&'+,".contains(c) { c } else { '_' })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string();
    let t: String = t.chars().take(80).collect();
    if t.is_empty() {
        "Untitled".into()
    } else {
        t
    }
}

/// Where packs are saved and opened into: Music/Seeing Sounds/Packs.
pub fn packs_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join("Music").join("Seeing Sounds").join("Packs"))
}

/// Writes the kit as a pack: the samples its pads use, its art, and
/// `pack.json`. Returns the number of samples.
pub fn save_pack(spec: &KitSpec, dest: &Path) -> Result<usize, String> {
    let mut out = spec.clone();
    out.prune_sources();
    out.format = PACK_FORMAT.into();
    out.version = PACK_VERSION;
    let file = std::fs::File::create(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut used = std::collections::HashSet::new();
    let mut unique = |prefix: &str, name: &str| {
        let name = safe_name(name);
        let mut entry = format!("{prefix}/{name}");
        let mut k = 2;
        while !used.insert(entry.to_lowercase()) {
            let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
            entry = format!("{prefix}/{stem} {k}.{ext}");
            k += 1;
        }
        entry
    };
    for s in &mut out.sources {
        let bytes = std::fs::read(&s.path).map_err(|e| format!("{}: {e}", s.file_name()))?;
        let entry = unique("samples", &s.file_name());
        zip.start_file(&entry, opts).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
        s.path = entry;
    }
    if let Some(art) = out.skin.art.clone() {
        match std::fs::read(&art) {
            Ok(bytes) => {
                let name = Path::new(&art).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("art.png".into());
                let entry = unique("art", &name);
                zip.start_file(&entry, opts).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
                out.skin.art = Some(entry);
            }
            Err(_) => out.skin.art = None,
        }
    }
    let json = serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?;
    zip.start_file("pack.json", opts).map_err(|e| e.to_string())?;
    zip.write_all(&json).map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(out.sources.len())
}

/// Opens a pack into `packs/<pack name>/` and returns its kit, with paths
/// pointing at the copied files.
pub fn open_pack(zip_path: &Path, packs: &Path) -> Result<KitSpec, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| "That isn't a zip file.".to_string())?;
    let mut spec: KitSpec = {
        let mut f = zip.by_name("pack.json").map_err(|_| "No pack.json in the zip: it isn't a Seeing Sounds pack.".to_string())?;
        let mut s = String::new();
        f.by_ref().take(4 << 20).read_to_string(&mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| format!("pack.json: {e}"))?
    };
    if spec.format != PACK_FORMAT {
        return Err("pack.json isn't a Seeing Sounds pack.".into());
    }
    if spec.version > PACK_VERSION {
        return Err(format!("This pack needs a newer Sampler (pack version {}).", spec.version));
    }
    let dir = packs.join(safe_name(&spec.name));
    let mut total = 0u64;
    let mut extract = |entry: &str, sub: &str| -> Result<String, String> {
        // Only plain names under samples/ or art/: never a path out of the folder.
        let name = entry.strip_prefix(sub).and_then(|n| n.strip_prefix('/')).filter(|n| !n.is_empty() && *n == safe_name(n));
        let Some(name) = name else {
            return Err(format!("Unexpected file in the pack: {entry}"));
        };
        let mut f = zip.by_name(entry).map_err(|_| format!("The pack is missing {entry}"))?;
        total += f.size();
        if total > MAX_PACK_BYTES {
            return Err("The pack is larger than 1 GB unpacked.".into());
        }
        let to = dir.join(sub).join(name);
        std::fs::create_dir_all(to.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
        let mut out = std::fs::File::create(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        std::io::copy(&mut f.by_ref().take(MAX_PACK_BYTES), &mut out).map_err(|e| e.to_string())?;
        Ok(to.to_string_lossy().into_owned())
    };
    for s in &mut spec.sources {
        s.path = extract(&s.path, "samples")?;
    }
    if let Some(art) = spec.skin.art.clone() {
        spec.skin.art = Some(extract(&art, "art")?);
    }
    spec.normalize();
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_file::write_wav;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ss-sampler-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn normalize_fills_and_clamps() {
        let mut k: KitSpec = serde_json::from_str(
            r#"{"pads": [{"source": 3, "settings": {"sustain": 9}}], "macros": [{"name": "Only", "value": 4,
               "targets": [{"pad": 40, "param": "gain", "depth": 1}, {"pad": null, "param": "tune", "depth": 99}]}],
               "keys_pad": 99}"#,
        )
        .unwrap();
        k.normalize();
        assert_eq!((k.pads.len(), k.macros.len(), k.keys_pad), (16, 8, 15));
        assert_eq!(k.pads[0].source, None);
        assert_eq!(k.pads[0].settings.sustain, 1.0);
        assert_eq!(k.macros[0].value, 1.0);
        assert_eq!(k.macros[0].targets.len(), 1);
        assert_eq!(k.macros[0].targets[0].depth, 24.0);
        assert_eq!(k.macros[7].name, "Macro 8");
    }

    #[test]
    fn slices_go_on_pads_and_unused_sources_go() {
        let mut k = KitSpec::default();
        let a = k.add_source("/x/Loop.wav", Tags::default());
        k.assign_slices(a, &[(0, 10), (10, 20), (20, 30)], 14);
        assert_eq!(k.pads[14].name, "Loop 1");
        assert_eq!((k.pads[15].start, k.pads[15].end), (10, 20));
        let b = k.add_source("/x/Kick.wav", Tags::default());
        k.assign_slices(b, &[(0, 5)], 14);
        k.assign_slices(b, &[(0, 5)], 15);
        assert_eq!(k.sources.len(), 1);
        assert_eq!(k.pads[15].source, Some(0));
        assert_eq!(k.pads[15].name, "Kick");
    }

    #[test]
    fn builds_the_audio_kit() {
        let mut k = KitSpec::default();
        let s = k.add_source("a.wav", Tags::default());
        k.assign_slices(s, &[(100, 0)], 0);
        k.pads[0].end = 0; // to the end
        k.pads[1] = PadSpec { source: Some(s), start: 50, end: 10_000, ..Default::default() };
        let mut samples = HashMap::new();
        samples.insert("a.wav".to_string(), Arc::new(SampleData::new("a".into(), 48000.0, vec![vec![0.0; 1000]])));
        let kit = k.build(&samples);
        assert_eq!((kit.pads[0].start, kit.pads[0].end), (100, 1000));
        assert_eq!((kit.pads[1].start, kit.pads[1].end), (50, 1000));
        assert!(kit.pads[2].sample.is_none());
        assert_eq!(kit.macros[0].len(), 1);
    }

    #[test]
    fn packs_round_trip_with_samples_and_art() {
        let d = temp("pack");
        let wav = d.join("My Loop.wav");
        write_wav(&wav, 48000, &[vec![0.25; 4800], vec![-0.25; 4800]]).unwrap();
        let art = d.join("cover art.png");
        std::fs::write(&art, b"\x89PNG not really").unwrap();
        let mut k = KitSpec { name: "Late Night/Pack".into(), author: "YeahMel".into(), ..Default::default() };
        let tags = Tags { key: Some("D# minor".into()), key_confidence: Some(0.73), bpm: Some(140.0), note: None };
        let s = k.add_source(&wav.to_string_lossy(), tags.clone());
        k.assign_slices(s, &[(0, 2400), (2400, 4800)], 0);
        k.skin.art = Some(art.to_string_lossy().into_owned());
        k.skin.theme = "Tide".into();
        k.skin.layout.pads[3] = [200.0, 200.0];
        let zip = d.join("pack.zip");
        assert_eq!(save_pack(&k, &zip).unwrap(), 1);

        let packs = d.join("Packs");
        let back = open_pack(&zip, &packs).unwrap();
        let dir = packs.join("Late Night_Pack");
        assert_eq!(back.name, "Late Night/Pack");
        assert_eq!(back.sources[0].path, dir.join("samples").join("My Loop.wav").to_string_lossy());
        assert_eq!(back.sources[0].tags, tags);
        assert_eq!(back.skin.art.as_deref(), Some(&*dir.join("art").join("cover art.png").to_string_lossy()));
        assert_eq!(back.skin.layout.pads[3], [200.0, 200.0]);
        assert_eq!(back.pads, k.pads);
        assert_eq!(back.macros, k.macros);
        let s = crate::audio_file::load(Path::new(&back.sources[0].path)).unwrap();
        assert_eq!((s.frames(), s.channels[1][0]), (4800, -0.25));
    }

    #[test]
    fn refuses_zips_that_reach_outside_their_folder() {
        let d = temp("evil");
        let zip_path = d.join("evil.zip");
        let mut k = KitSpec::default();
        k.sources.push(SourceSpec { path: "samples/../../escape.wav".into(), tags: Tags::default() });
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("samples/../../escape.wav", opts).unwrap();
        zip.write_all(b"x").unwrap();
        zip.start_file("pack.json", opts).unwrap();
        zip.write_all(&serde_json::to_vec(&k).unwrap()).unwrap();
        zip.finish().unwrap();
        let err = open_pack(&zip_path, &d.join("Packs")).unwrap_err();
        assert!(err.contains("Unexpected file"), "{err}");
        assert!(!d.join("escape.wav").exists());
        assert!(open_pack(&d.join("missing.zip"), &d).is_err());
        std::fs::write(d.join("plain.zip"), b"PK nope").unwrap();
        assert!(open_pack(&d.join("plain.zip"), &d).is_err());
    }

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name("  "), "Untitled");
        assert_eq!(safe_name("Kick (Hard).wav"), "Kick (Hard).wav");
    }
}
