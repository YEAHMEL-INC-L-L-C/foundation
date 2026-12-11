//! Roman numerals, diatonic chords and key comparisons for the window's hints.
//! Keys are packed like everywhere else in the plug-in: tonic 0-11, +12 for minor.

use crate::analysis::{label, Chord, NOTES};

const MAJOR_STEPS: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR_STEPS: [usize; 7] = [0, 2, 3, 5, 7, 8, 10];
/// Triad qualities on each degree (index into `QUALITIES`: 0 major, 1 minor, 2 dim).
const MAJOR_TRIADS: [usize; 7] = [0, 1, 1, 0, 0, 1, 2];
const MINOR_TRIADS: [usize; 7] = [1, 2, 0, 1, 1, 0, 0];

fn unpack(key: i32) -> Option<(usize, bool)> {
    (0..24).contains(&key).then_some(((key % 12) as usize, key >= 12))
}

/// "D# minor" for a packed key.
pub fn key_name(key: i32) -> Option<String> {
    unpack(key).map(|(t, m)| label(t, m))
}

/// Pitch classes of a key's natural scale, tonic first.
pub fn scale(key: i32) -> Vec<usize> {
    match unpack(key) {
        Some((t, m)) => (if m { MINOR_STEPS } else { MAJOR_STEPS }).iter().map(|s| (t + s) % 12).collect(),
        None => vec![],
    }
}

/// The seven triads built on a key's scale.
pub fn diatonic_triads(key: i32) -> Vec<Chord> {
    let Some((_, m)) = unpack(key) else { return vec![] };
    let q = if m { MINOR_TRIADS } else { MAJOR_TRIADS };
    scale(key).into_iter().zip(q).map(|(root, quality)| Chord { root, quality }).collect()
}

/// The degree name of a root `semis` above the tonic, before case and suffix.
/// Minor keys count from the natural minor scale (VI and VII without flats),
/// as most hip-hop and R&B charts write them.
fn degree(semis: usize, minor: bool) -> &'static str {
    const MAJOR: [&str; 12] = ["I", "bII", "II", "bIII", "III", "IV", "#IV", "V", "bVI", "VI", "bVII", "VII"];
    const MINOR: [&str; 12] = ["I", "bII", "II", "III", "#III", "IV", "#IV", "V", "VI", "#VI", "VII", "#VII"];
    (if minor { MINOR } else { MAJOR })[semis % 12]
}

/// The chord as a roman numeral in a key: upper case for major chords, lower
/// case for minor and diminished, ° for diminished, and the 7th or sus kept.
pub fn numeral(c: &Chord, key: i32) -> Option<String> {
    let (tonic, minor) = unpack(key)?;
    let semis = (c.root + 12 - tonic) % 12;
    let mut d = degree(semis, minor).to_string();
    // The raised 7th's diminished chord is the leading-tone chord: plain vii°.
    if minor && semis == 11 && c.quality == 2 {
        d = "VII".into();
    }
    let lower = matches!(c.quality, 1 | 2 | 6);
    if lower {
        d = d.to_lowercase();
    }
    let suffix = match c.quality {
        2 => "°",
        3 => "sus4",
        4 | 6 => "7",
        5 => "maj7",
        _ => "",
    };
    Some(format!("{d}{suffix}"))
}

/// What a chord's root does in the key, in a sentence.
pub fn function_hint(c: &Chord, key: i32) -> Option<&'static str> {
    let (tonic, minor) = unpack(key)?;
    let semis = (c.root + 12 - tonic) % 12;
    Some(match (semis, minor) {
        (0, _) => "The home chord (tonic): where the song feels at rest.",
        (1, _) => "A half step above home (the Neapolitan / Phrygian chord): dark and dramatic.",
        (2, false) => "A whole step above home: usually leads on to the V chord (the ii–V move).",
        (2, true) => "A whole step above home: tense in minor, usually leads on to V.",
        (3, false) => "Borrowed from the parallel minor: a darker, soulful colour.",
        (3, true) => "The relative major: the key's own notes, brighter colour.",
        (4, false) => "Shares two notes with home: a softer stand-in for it.",
        (4, true) => "Outside the natural minor scale: a borrowed, brighter colour.",
        (5, _) => "The IV chord (subdominant): moves away from home without much tension.",
        (6, _) => "A tritone from home, the farthest root there is: usually a passing chord.",
        (7, false) => "The V chord (dominant): the strongest pull back home.",
        (7, true) if matches!(c.quality, 0 | 4) => "The major V (from harmonic minor): the strongest pull back home.",
        (7, true) => "The minor v: the natural-minor dominant, a softer pull home than a major V.",
        (8, false) => "Borrowed from the parallel minor: a cinematic, darker lift.",
        (8, true) => "The VI chord: the classic lift in minor-key rap and R&B, two notes shared with home.",
        (9, false) => "The relative minor: the key's own notes, darker colour.",
        (9, true) => "Outside the natural minor scale (a Dorian colour): brighter than VI.",
        (10, false) => "Borrowed from the parallel minor (the Mixolydian chord): steps up to home.",
        (10, true) => "Built on the flat seventh: steps back up to home (the i–VI–VII climb).",
        (11, false) => "The leading-tone chord: very unstable, pushes up to home.",
        (11, true) => "Built on the raised seventh (harmonic minor): pushes hard up to home.",
        _ => return None,
    })
}

/// How two keys' scales overlap: the number of shared notes and the notes
/// only in `a` and only in `b`.
pub fn compare_keys(a: i32, b: i32) -> Option<(usize, Vec<usize>, Vec<usize>)> {
    let (sa, sb) = (scale(a), scale(b));
    if sa.is_empty() || sb.is_empty() {
        return None;
    }
    let shared = sa.iter().filter(|p| sb.contains(p)).count();
    let only_a = sa.iter().copied().filter(|p| !sb.contains(p)).collect();
    let only_b = sb.iter().copied().filter(|p| !sa.contains(p)).collect();
    Some((shared, only_a, only_b))
}

/// The hover hint for the key card: what the confidence number is, how the
/// runner-up differs, and what clicking does.
pub fn key_hint(detected: i32, confidence: f32, runner_up: i32, runner_up_confidence: f32, lock: i32) -> String {
    let mut out = vec![];
    if let Some(d) = key_name(detected) {
        out.push(format!(
            "{:.0}% is how closely the notes in the last 12 seconds line up with the {d} key profile \
             (a correlation, 100% = a perfect match). It is not a probability.",
            confidence * 100.0
        ));
        if let Some(r) = key_name(runner_up) {
            let gap = (confidence - runner_up_confidence) * 100.0;
            out.push(format!("Runner-up: {r} at {:.0}%, {gap:.0} points behind.", runner_up_confidence * 100.0));
            if let Some((shared, only_d, only_r)) = compare_keys(detected, runner_up) {
                let names = |v: &[usize]| v.iter().map(|&p| NOTES[p]).collect::<Vec<_>>().join(", ");
                if shared == 7 {
                    out.push("The two share all 7 notes (relative keys): the home chord the song keeps landing on decides it.".into());
                } else {
                    out.push(format!(
                        "They share {shared} of 7 notes; {} in {d} vs {} in {r} decides it. Listen for which one the bass and melody lean on.",
                        names(&only_d),
                        names(&only_r)
                    ));
                }
            }
            if gap < 10.0 {
                out.push("Under 10 points apart: a close call, your ear decides.".into());
            }
        }
    } else {
        out.push("The key appears after 6 seconds of audio.".into());
    }
    out.push(if (0..24).contains(&lock) {
        "Locked: the piano, roman numerals and MIDI files use your key. Click to follow the reading again; right-click to pick any key.".into()
    } else {
        "Click to lock this key; click the runner-up to use it instead; right-click to pick any key. The piano, roman numerals and MIDI files follow your choice.".into()
    });
    out.join("\n\n")
}

/// The general hint on reading roman numerals.
pub const NUMERAL_HINT: &str = "Roman numerals count up the key's scale from home: I is the home chord, \
IV the 4th, V the 5th. Upper case = major chord, lower case = minor, ° = diminished; \
b and # mark a root outside the key's scale.";

/// A MIDI key signature (sharps > 0, flats < 0; minor flag) for a packed key,
/// spelled with at most 6 sharps or 5 flats.
pub fn key_signature(key: i32) -> Option<(i8, bool)> {
    let (tonic, minor) = unpack(key)?;
    let major_tonic = if minor { (tonic + 3) % 12 } else { tonic };
    let fifths = (major_tonic * 7 % 12) as i8;
    Some((if fifths > 6 { fifths - 12 } else { fifths }, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DS_MINOR: i32 = 3 + 12;
    const B_MAJOR: i32 = 11;
    const C_MAJOR: i32 = 0;
    const A_MINOR: i32 = 9 + 12;

    fn ch(root: usize, quality: usize) -> Chord {
        Chord { root, quality }
    }

    #[test]
    fn numerals_in_major() {
        let n = |c| numeral(&c, C_MAJOR).unwrap();
        assert_eq!(n(ch(0, 0)), "I");
        assert_eq!(n(ch(2, 1)), "ii");
        assert_eq!(n(ch(7, 4)), "V7");
        assert_eq!(n(ch(9, 6)), "vi7");
        assert_eq!(n(ch(11, 2)), "vii°");
        assert_eq!(n(ch(5, 5)), "IVmaj7");
        assert_eq!(n(ch(10, 0)), "bVII");
        assert_eq!(n(ch(8, 0)), "bVI");
        assert_eq!(n(ch(7, 3)), "Vsus4");
    }

    #[test]
    fn numerals_in_minor_use_the_natural_minor_scale() {
        // D# minor: D#m F#  B  C#  G#m A#m
        let n = |c| numeral(&c, DS_MINOR).unwrap();
        assert_eq!(n(ch(3, 1)), "i");
        assert_eq!(n(ch(11, 0)), "VI");
        assert_eq!(n(ch(6, 0)), "III");
        assert_eq!(n(ch(1, 0)), "VII");
        assert_eq!(n(ch(8, 1)), "iv");
        assert_eq!(n(ch(10, 1)), "v");
        assert_eq!(n(ch(10, 4)), "V7");
        // A minor's G#dim is the leading-tone chord.
        assert_eq!(numeral(&ch(8, 2), A_MINOR).unwrap(), "vii°");
        assert_eq!(numeral(&ch(5, 0), A_MINOR).unwrap(), "VI");
        assert_eq!(numeral(&ch(0, 0), -1), None);
    }

    #[test]
    fn diatonic_triads_follow_the_scale() {
        let labels = |k| diatonic_triads(k).iter().map(|c| c.label()).collect::<Vec<_>>();
        assert_eq!(labels(C_MAJOR), ["C", "Dm", "Em", "F", "G", "Am", "Bdim"]);
        assert_eq!(labels(A_MINOR), ["Am", "Bdim", "C", "Dm", "Em", "F", "G"]);
        assert_eq!(labels(DS_MINOR), ["D#m", "Fdim", "F#", "G#m", "A#m", "B", "C#"]);
        assert!(diatonic_triads(-1).is_empty());
    }

    #[test]
    fn every_root_has_a_hint() {
        for key in [C_MAJOR, A_MINOR] {
            for root in 0..12 {
                for quality in 0..7 {
                    assert!(function_hint(&ch(root, quality), key).is_some());
                }
            }
        }
    }

    #[test]
    fn d_sharp_minor_against_b_major() {
        // Mel's BEENKNEW3.0 reading: the scales differ on one note, F (E#) vs E.
        let (shared, only_a, only_b) = compare_keys(DS_MINOR, B_MAJOR).unwrap();
        assert_eq!((shared, only_a, only_b), (6, vec![5], vec![4]));
        let h = key_hint(DS_MINOR, 0.73, B_MAJOR, 0.66, -1);
        assert!(h.contains("73%"), "{h}");
        assert!(h.contains("B major at 66%, 7 points behind"), "{h}");
        assert!(h.contains("F in D# minor vs E in B major"), "{h}");
        assert!(h.contains("close call"), "{h}");
        // Relative keys share every note.
        assert_eq!(compare_keys(A_MINOR, C_MAJOR).unwrap().0, 7);
        assert!(key_hint(A_MINOR, 0.9, C_MAJOR, 0.7, A_MINOR).contains("Locked"));
    }

    #[test]
    fn key_signatures() {
        assert_eq!(key_signature(C_MAJOR), Some((0, false)));
        assert_eq!(key_signature(A_MINOR), Some((0, true)));
        assert_eq!(key_signature(DS_MINOR), Some((6, true))); // 6 sharps
        assert_eq!(key_signature(B_MAJOR), Some((5, false)));
        assert_eq!(key_signature(5), Some((-1, false))); // F major
        assert_eq!(key_signature(10 + 12), Some((-5, true))); // A# = Bb minor
        assert_eq!(key_signature(1), Some((-5, false))); // C# = Db major
        assert_eq!(key_signature(-1), None);
    }
}
