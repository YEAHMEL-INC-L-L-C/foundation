//! The bar map as a MIDI file: one chord per bar (root in the bass, chord tones
//! around middle C) at the session tempo, saved where it can be dragged into a DAW.

use crate::analysis::Chord;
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

/// A format-0 MIDI file with `chords[i]` held for bar i (None is a rest).
pub fn chords_to_smf(chords: &[Option<Chord>], bpm: f64, beats_per_bar: u32) -> Vec<u8> {
    let mut t = vec![];
    // Track name, tempo, time signature.
    let name = b"Seeing Sounds chords";
    t.extend([0x00, 0xff, 0x03, name.len() as u8]);
    t.extend(name);
    let us = (60_000_000.0 / bpm.max(1.0)).round() as u32;
    t.extend([0x00, 0xff, 0x51, 0x03, (us >> 16) as u8, (us >> 8) as u8, us as u8]);
    t.extend([0x00, 0xff, 0x58, 0x04, beats_per_bar as u8, 0x02, 0x18, 0x08]);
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

/// Saves the mapped bars from the first to the last bar with a chord. Returns
/// the file and the host bar number (1-based) the file starts at.
pub fn save(bars: &[(i64, Option<Chord>, f64)], bpm: f64, beats_per_bar: u32, key: Option<&str>) -> Result<(PathBuf, i64), String> {
    let with: Vec<&(i64, Option<Chord>, f64)> = bars.iter().filter(|b| b.1.is_some()).collect();
    let (first, last) = match (with.first(), with.last()) {
        (Some(f), Some(l)) => (f.0, l.0),
        _ => return Err("No chords mapped yet. Play the song with the plug-in open.".into()),
    };
    let chords: Vec<Option<Chord>> =
        (first..=last).map(|i| bars.iter().find(|b| b.0 == i).and_then(|b| b.1)).collect();
    let dir = out_dir().ok_or("Couldn't find your home folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let stem = format!(
        "Chords{} {:.0} BPM from bar {}",
        key.map(|k| format!(" {k}")).unwrap_or_default(),
        bpm,
        first + 1
    );
    let mut path = dir.join(format!("{stem}.mid"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).mid"));
        n += 1;
    }
    std::fs::write(&path, chords_to_smf(&chords, bpm, beats_per_bar))
        .map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    Ok((path, first + 1))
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
        let f = chords_to_smf(&[Some(am()), None, Some(am())], 140.0, 4);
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
}
