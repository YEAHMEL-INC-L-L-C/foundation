//! Detailed song feedback from the Seeing Sounds server (`POST /api/feedback`,
//! the same service the web app uses): the recorded take goes up with any
//! lyrics and notes, and the server's AI feedback comes back. Runs on its own
//! thread; nothing is sent unless the artist has ticked the box in Mel's note
//! (see `consent`) and presses the button.

use crate::recorder::Take;
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The server; `SEEING_SOUNDS_SERVER` overrides it (for testing).
pub const DEFAULT_SERVER: &str = "https://app.yeahmel.com";

pub fn server() -> String {
    std::env::var("SEEING_SOUNDS_SERVER").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_SERVER.to_string())
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Timed {
    pub time: String,
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Feeling {
    pub mood: String,
    pub atmosphere: String,
    pub energy_arc: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Section {
    pub start: String,
    pub end: String,
    pub section: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Standout {
    pub time: String,
    pub line: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    pub themes: Vec<String>,
    pub story: String,
    pub breakdown: Vec<Section>,
    pub standout_lines: Vec<Standout>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Delivery {
    pub enunciation: String,
    pub flow: String,
    pub clarity_notes: Vec<Timed>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Mainstream {
    pub appeal: String,
    pub hook_strength: String,
    pub comparable_lanes: Vec<String>,
    pub playlist_fit: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct MixNote {
    pub area: String,
    pub time: String,
    pub note: String,
    pub fix: String,
}

/// A quick writing idea (scheme, wordplay, timing, emphasis, conviction or
/// enunciation). Never finished lyrics: the artist writes every word.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Suggestion {
    pub kind: String,
    pub time: String,
    pub idea: String,
}

impl Suggestion {
    /// The kind as a label, like the web app shows it.
    pub fn label(&self) -> String {
        match self.kind.as_str() {
            "scheme" => "Scheme",
            "wordplay" => "Wordplay",
            "timing" => "Timing",
            "emphasis" => "Emphasis",
            "conviction" => "Conviction",
            "enunciation" => "Enunciation",
            other => other,
        }
        .to_string()
    }
}

/// The feedback, as `api/ai_provider.py`'s FEEDBACK_SCHEMA defines it. Every
/// field defaults, so a partial answer still shows what it has.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Feedback {
    pub summary: String,
    pub feeling: Feeling,
    pub lyrics: Lyrics,
    pub delivery: Delivery,
    pub suggestions: Vec<Suggestion>,
    pub mainstream: Mainstream,
    pub mix: Vec<MixNote>,
    pub next_steps: Vec<String>,
    pub measurement_notes: String,
}

#[derive(Deserialize)]
struct Reply {
    feedback: Option<Feedback>,
    error: Option<String>,
}

/// Adds a titled list to the text, skipping empty lines and empty sections.
fn section(t: &mut String, name: &str, intro: &[&str], lines: Vec<String>) {
    let lines: Vec<String> = lines.into_iter().filter(|l| !l.trim().is_empty()).collect();
    if !lines.is_empty() {
        t.push_str(&format!("\n{name}\n"));
        for i in intro {
            t.push_str(&format!("{i}\n"));
        }
        for l in lines {
            t.push_str(&format!("- {l}\n"));
        }
    }
}

impl Feedback {
    /// Plain text, for copying or saving.
    pub fn to_text(&self, title: &str) -> String {
        let mut t = format!("Seeing Sounds song feedback: {title}\n\n{}\n", self.summary);
        let f = &self.feeling;
        section(&mut t, "FEELING", &[], vec![format!("Mood: {}", f.mood), format!("Atmosphere: {}", f.atmosphere), format!("Energy: {}", f.energy_arc)]);
        let l = &self.lyrics;
        let mut ly = vec![format!("Themes: {}", l.themes.join(", ")), format!("Story: {}", l.story)];
        ly.extend(l.breakdown.iter().map(|b| format!("{}–{} {}: {}", b.start, b.end, b.section, b.notes)));
        ly.extend(l.standout_lines.iter().map(|s| format!("{} \"{}\" — {}", s.time, s.line, s.why)));
        section(&mut t, "LYRICS", &[], ly);
        let d = &self.delivery;
        let mut dl = vec![format!("Enunciation: {}", d.enunciation), format!("Flow: {}", d.flow)];
        dl.extend(d.clarity_notes.iter().map(|c| format!("{} {}", c.time, c.note)));
        section(&mut t, "DELIVERY", &[], dl);
        // Mel's reminder comes before the ideas here too.
        section(
            &mut t,
            "QUICK WRITING IDEAS",
            &[crate::consent::FOCUS_REMINDER, "Ideas, not lyrics. Every word is yours to write."],
            self.suggestions
                .iter()
                .filter(|g| !g.idea.trim().is_empty())
                .map(|g| match g.time.trim() {
                    "" => format!("{}: {}", g.label(), g.idea),
                    time => format!("{} {time}: {}", g.label(), g.idea),
                })
                .collect(),
        );
        let m = &self.mainstream;
        section(&mut t, "MAINSTREAM APPEAL", &[], vec![
            format!("Appeal: {}", m.appeal),
            format!("Hook: {}", m.hook_strength),
            format!("Lanes: {}", m.comparable_lanes.join(", ")),
            format!("Playlists: {}", m.playlist_fit.join(", ")),
        ]);
        section(&mut t, "MIX", &[], self.mix.iter().map(|x| format!("{} ({}): {} Fix: {}", x.area, x.time, x.note, x.fix)).collect());
        section(&mut t, "NEXT STEPS", &[], self.next_steps.clone());
        section(&mut t, "ABOUT THE MEASUREMENTS", &[], vec![self.measurement_notes.clone()]);
        t
    }
}

/// Where a request stands, shared between the GUI and the request thread.
#[derive(Clone, Debug, Default)]
pub enum Status {
    #[default]
    Idle,
    Sending(Instant),
    Done(Box<Feedback>),
    Failed(String),
}

/// The body of a multipart form with the take and the text fields.
pub fn multipart(take: &Take, title: &str, lyrics: &str, notes: &str, boundary: &str) -> Vec<u8> {
    let mut b = Vec::new();
    for (name, value) in [("title", title), ("lyrics", lyrics), ("notes", notes)] {
        if !value.trim().is_empty() {
            b.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
        }
    }
    b.extend(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"take.wav\"\r\nContent-Type: audio/wav\r\n\r\n")
            .as_bytes(),
    );
    b.extend(take.wav());
    b.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    b
}

fn request(take: &Take, title: &str, lyrics: &str, notes: &str) -> Result<Feedback, String> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let boundary = format!("----seeingsounds{nanos:x}");
    let body = multipart(take, title, lyrics, notes, &boundary);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(360)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .post(&format!("{}/api/feedback", server()))
        .header("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send(&body[..])
        .map_err(|e| format!("Couldn't reach Seeing Sounds ({e}). Check your internet connection."))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().with_config().limit(10 * 1024 * 1024).read_to_string().map_err(|e| format!("The answer was cut off ({e})."))?;
    let reply: Reply = serde_json::from_str(&text).map_err(|_| format!("Unexpected answer from the server (HTTP {status})."))?;
    match (status, reply.feedback, reply.error) {
        (200, Some(f), _) => Ok(f),
        (_, _, Some(e)) => Err(e),
        _ => Err(format!("Feedback failed (HTTP {status}). Try again.")),
    }
}

/// Sends the take on a new thread; `status` follows it to Done or Failed.
pub fn send(take: Take, title: String, lyrics: String, notes: String, status: Arc<Mutex<Status>>) {
    if let Ok(mut s) = status.lock() {
        *s = Status::Sending(Instant::now());
    }
    let spawned = std::thread::Builder::new().name("seeing-sounds-feedback".into()).spawn({
        let status = status.clone();
        move || {
            let result = request(&take, &title, &lyrics, &notes);
            if let Ok(mut s) = status.lock() {
                *s = match result {
                    Ok(f) => Status::Done(Box::new(f)),
                    Err(e) => Status::Failed(e),
                };
            }
        }
    });
    if spawned.is_err() {
        if let Ok(mut s) = status.lock() {
            *s = Status::Failed("Couldn't start the request.".into());
        }
    }
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    let _ = r;
}

/// Saves feedback as a text file in Music/Seeing Sounds; returns its path.
pub fn save_text(fb: &Feedback, title: &str) -> Result<std::path::PathBuf, String> {
    let dir = crate::midi::out_dir().ok_or("Couldn't find your home folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let clean: String = title.chars().filter(|c| c.is_alphanumeric() || " -_'".contains(*c)).collect();
    let stem = format!("Feedback {}", if clean.trim().is_empty() { "take" } else { clean.trim() });
    let mut path = dir.join(format!("{stem}.txt"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}).txt"));
        n += 1;
    }
    std::fs::write(&path, fb.to_text(title)).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_feedback_parses() {
        let f: Feedback = serde_json::from_str(r#"{"summary":"ok","next_steps":["one"],"mix":[{"area":"808","note":"boomy"}]}"#).unwrap();
        assert_eq!(f.summary, "ok");
        assert_eq!(f.mix[0].area, "808");
        assert!(f.lyrics.themes.is_empty());
        assert!(f.suggestions.is_empty());
        let text = f.to_text("Song");
        assert!(text.contains("NEXT STEPS\n- one"));
        assert!(!text.contains("QUICK WRITING IDEAS"), "no ideas, no section");
    }

    #[test]
    fn writing_ideas_come_after_mels_reminder() {
        let f: Feedback = serde_json::from_str(
            r#"{"summary":"ok","suggestions":[{"kind":"wordplay","time":"1:02","idea":"Play on the double meaning of the hook's last word."},{"kind":"new-kind","time":"","idea":"Something else."}]}"#,
        )
        .unwrap();
        assert_eq!(f.suggestions[0].label(), "Wordplay");
        assert_eq!(f.suggestions[1].label(), "new-kind");
        let text = f.to_text("Song");
        let reminder = text.find(crate::consent::FOCUS_REMINDER).expect("the reminder is in the text");
        let idea = text.find("- Wordplay 1:02: Play on the double meaning").expect("the idea is in the text");
        assert!(text.find("QUICK WRITING IDEAS").unwrap() < reminder && reminder < idea);
        assert!(text.contains("- new-kind: Something else."));
    }

    #[test]
    fn multipart_has_the_fields_and_the_wav() {
        let take = Take { samples: vec![1, 2, 3], sample_rate: 22050 };
        let b = multipart(&take, "My Song", "line one", "", "XYZ");
        let s = String::from_utf8_lossy(&b);
        assert!(s.contains("name=\"title\"\r\n\r\nMy Song\r\n"));
        assert!(s.contains("name=\"lyrics\"\r\n\r\nline one\r\n"));
        assert!(!s.contains("name=\"notes\""));
        assert!(s.contains("filename=\"take.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFF"));
        assert!(s.ends_with("\r\n--XYZ--\r\n"));
    }
}
