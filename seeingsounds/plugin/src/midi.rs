//! The bar map as a MIDI file: one chord per bar (root in the bass, chord tones
//! around middle C) at the session tempo, with the chosen key's signature,
//! saved where it can be dragged into a DAW.

use crate::analysis::Chord;
use crate::live::BarInfo;
use crate::theory;
use std::path::PathBuf;

const PPQ: u32 = 480;
const VELOCITY: u8 = 90;

fn vlq(mut v: u32, out: &mut Vec<u8>) {
    let mut bytes = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        bytes.push(((v & 0x7f) as u8) | 0x80);
        v >>= 7;
    }
    out.extend(bytes.iter().rev());
}

/// MIDI notes for a chord: the root in octave 2 and the chord stacked upward
/// from a root near middle C.
pub fn voicing(c: &Chord) -> Vec<u8> {
    let root = (if c.root <= 6 { 60 } else { 48 }) + c.root as u8;
    let mut notes = vec![36 + c.root as u8];
    let mut last = root - 1;
    for pc in c.pitch_classes() {
        let mut n = root - c.root as u8 + pc as u8;
        while n <= last {
            n += 12;
        }
        notes.push(n);
        last = n;
    }
    notes
}

/// A format-0 MIDI file with `chords[i]` held for bar i (None is a rest), and
/// the key's signature when there is one.
pub fn chords_to_smf(chords: &[Option<Chord>], bpm: f64, beats_per_bar: u32, key: Option<i32>) -> Vec<u8> {
    let mut t = vec![];
    // Track name, tempo, time signature.
    let name = b"Seeing Sounds chords";
    t.extend([0x00, 0xff, 0x03, name.len() as u8]);
    t.extend(name);
    let us = (60_000_000.0 / bpm.max(1.0)).round() as u32;
    t.extend([0x00, 0xff, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
    t.extend([0x00, 0xff, 0x58, 0x04, beats_per_bar as u8, 0x02, 0x18, 0x08]);
    if let Some((sf, minor)) = key.and_then(theory::key_signature) {
        t.extend([0x00, 0xff, 0x59, 0x02, sf as u8, minor as u8]);
    }
    let bar_ticks = PPQ * beats_per_bar;
    let mut wait = 0u32; // ticks since the last event
    for c in chords {
        match c {
            Some(c) => {
                let notes = voicing(c);
                for (i, &n) in notes.iter().enumerate() {
                    vlq(if i == 0 { wait } else { 0 }, &mut t);
                    t.extend([0x90, n, VELOCITY]);
                }
                for (i, &n) in notes.iter().enumerate() {
                    vlq(if i == 0 { bar_ticks } else { 0 }, &mut t);
                    t.extend([0x80, n, 0]);
                }
                wait = 0;
            }
            None => wait += bar_ticks,
        }
    }
    vlq(wait, &mut t);
    t.extend([0xff, 0x2f, 0x00]);

    let mut f = b"MThd".to_vec();
    f.extend(6u32.to_be_bytes());
    f.extend(0u16.to_be_bytes()); // format 0
    f.extend(1u16.to_be_bytes()); // one track
    f.extend((PPQ as u16).to_be_bytes());
    f.extend(b"MTrk");
    f.extend((t.len() as u32).to_be_bytes());
    f.extend(t);
    f
}

/// Where saved MIDI goes: Music/Seeing Sounds in the user's home folder.
pub fn out_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join("Music").join("Seeing Sounds"))
}

/// The bars to export: with a selection (first and last bar index), exactly
/// those bars, rests included, so the file lines up with the first selected
/// bar; without, the first to the last bar with a chord. Returns the first bar
/// index and one entry per bar.
pub fn chords_in(bars: &[BarInfo], selection: Option<(i64, i64)>) -> Result<(i64, Vec<Option<Chord>>), String> {
    let chord_at = |i: i64| bars.iter().find(|b| b.index == i).and_then(|b| b.chord);
    let (first, last) = match selection {
        Some((a, b)) => (a.min(b), a.max(b)),
        None => {
            let with: Vec<i64> = bars.iter().filter(|b| b.chord.is_some()).map(|b| b.index).collect();
            match (with.first(), with.last()) {
                (Some(f), Some(l)) => (*f, *l),
                _ => return Err("No chords mapped yet. Play the song with the plug-in open.".into()),
            }
        }
    };
    let chords: Vec<Option<Chord>> = (first..=last).map(chord_at).collect();
    if chords.iter().all(|c| c.is_none()) {
        return Err(format!("No chords in bars {}–{} yet.", first + 1, last + 1));
    }
    Ok((first, chords))
}

/// Saves the mapped bars (or the selected ones) in the chosen key. Returns
/// the file and the host bar number (1-based) the file starts at.
pub fn save(
    bars: &[BarInfo],
    selection: Option<(i64, i64)>,
    bpm: f64,
    beats_per_bar: u32,
    key: Option<i32>,
) -> Result<(PathBuf, i64), String> {
    let (first, chords) = chords_in(bars, selection)?;
    let dir = out_dir().ok_or("Couldn't find your home folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let stem = file_stem(key, bpm, first, selection.map(|_| first + chords.len() as i64 - 1));
    let mut path = dir.join(format!("{stem}.mid"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).mid"));
        n += 1;
    }
    std::fs::write(&path, chords_to_smf(&chords, bpm, beats_per_bar, key))
        .map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    Ok((path, first + 1))
}

/// "Chords D# minor 140 BPM from bar 9", or "... bars 9-12" for a selection.
pub fn file_stem(key: Option<i32>, bpm: f64, first: i64, last: Option<i64>) -> String {
    let key = key.and_then(theory::key_name).map(|k| format!(" {k}")).unwrap_or_default();
    match last {
        Some(l) if l > first => format!("Chords{key} {bpm:.0} BPM bars {}-{}", first + 1, l + 1),
        Some(_) => format!("Chords{key} {bpm:.0} BPM bar {}", first + 1),
        None => format!("Chords{key} {bpm:.0} BPM from bar {}", first + 1),
    }
}

/// Shows a saved file in Finder / Explorer / the file manager.
pub fn reveal(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
    let _ = r;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn am() -> Chord {
        Chord { root: 9, quality: 1 }
    }

    #[test]
    fn voicing_puts_the_root_in_the_bass_and_stacks_upward() {
        assert_eq!(voicing(&am()), vec![45, 57, 60, 64]); // A2 | A3 C4 E4
        assert_eq!(voicing(&Chord { root: 0, quality: 0 }), vec![36, 60, 64, 67]); // C2 | C4 E4 G4
    }

    #[test]
    fn writes_a_valid_file_with_a_rest() {
        let f = chords_to_smf(&[Some(am()), None, Some(am())], 140.0, 4, None);
        assert_eq!(&f[..4], b"MThd");
        assert_eq!(&f[14..18], b"MTrk");
        let len = u32::from_be_bytes([f[18], f[19], f[20], f[21]]) as usize;
        assert_eq!(f.len(), 22 + len);
        assert_eq!(&f[f.len() - 3..], &[0xff, 0x2f, 0x00]);
        let ons = f.windows(3).filter(|w| w[0] == 0x90 && w[2] == VELOCITY).count();
        assert_eq!(ons, 8);
        // The second chord starts after a bar of rest: delta 1920 ticks = 0x8f 0x00.
        assert!(f.windows(4).any(|w| w == [0x8f, 0x00, 0x90, 45]));
    }

    #[test]
    fn vlq_encodes_like_the_spec() {
        for (v, want) in [(0u32, vec![0x00]), (0x7f, vec![0x7f]), (0x80, vec![0x81, 0x00]), (0x3fff, vec![0xff, 0x7f])] {
            let mut out = vec![];
            vlq(v, &mut out);
            assert_eq!(out, want);
        }
    }

    fn bar(index: i64, chord: Option<Chord>) -> BarInfo {
        BarInfo { index, chord, energy: 0.1, heard: chord, edited: false }
    }

    #[test]
    fn the_key_signature_follows_the_chosen_key() {
        // D# minor: six sharps, minor.
        let f = chords_to_smf(&[Some(am())], 140.0, 4, Some(3 + 12));
        assert!(f.windows(6).any(|w| w == [0xff, 0x59, 0x02, 6, 1, 0x00]));
        // B major: five sharps.
        let f = chords_to_smf(&[Some(am())], 140.0, 4, Some(11));
        assert!(f.windows(5).any(|w| w == [0xff, 0x59, 0x02, 5, 0]));
        // F major: one flat (0xff as a signed byte).
        let f = chords_to_smf(&[Some(am())], 140.0, 4, Some(5));
        assert!(f.windows(5).any(|w| w == [0xff, 0x59, 0x02, 0xff, 0]));
        let f = chords_to_smf(&[Some(am())], 140.0, 4, None);
        assert!(!f.windows(2).any(|w| w == [0xff, 0x59]));
        let len = u32::from_be_bytes([f[18], f[19], f[20], f[21]]) as usize;
        assert_eq!(f.len(), 22 + len);
    }

    #[test]
    fn a_selection_exports_exactly_its_bars() {
        let c = Chord { root: 0, quality: 0 };
        let bars = vec![bar(2, Some(am())), bar(3, None), bar(5, Some(c)), bar(8, Some(am()))];
        // No selection: first to last bar with a chord.
        let (first, chords) = chords_in(&bars, None).unwrap();
        assert_eq!((first, chords.len()), (2, 7));
        // A selection keeps its leading rest so it lines up with bar 4 (index 3).
        let (first, chords) = chords_in(&bars, Some((5, 3))).unwrap();
        assert_eq!((first, chords), (3, vec![None, None, Some(c)]));
        assert!(chords_in(&bars, Some((9, 12))).unwrap_err().contains("bars 10–13"));
        assert!(chords_in(&[], None).is_err());
    }

    #[test]
    fn file_names_say_where_to_drop_them() {
        assert_eq!(file_stem(Some(3 + 12), 140.0, 8, None), "Chords D# minor 140 BPM from bar 9");
        assert_eq!(file_stem(Some(11), 140.0, 8, Some(11)), "Chords B major 140 BPM bars 9-12");
        assert_eq!(file_stem(None, 92.4, 0, Some(0)), "Chords 92 BPM bar 1");
    }
}
