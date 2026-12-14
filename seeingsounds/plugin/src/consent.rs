//! Mel's creative AI policy in the plug-in (Dec 12 and 14, 2026). Before any
//! AI suggestions, a yellow note reminds the artist that pushing through
//! writer's block with pure creative focus comes first, and asks them to agree
//! to the updated Terms of Service and Privacy Policy. Song feedback stays
//! locked until they tick the box. The tick is saved in a small file on this
//! computer (the web app keeps it in the browser), never sent anywhere, and
//! asked for again when the policy changes.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Mel's reminder, word for word as the web app shows it.
pub const FOCUS_REMINDER: &str =
    "Although these features are always available, Mel believes in pushing through any writer's block with pure creative focus.";

/// What Seeing Sounds will and won't do with the artist's words and voice.
pub const PROMISE: &str = "Seeing Sounds never writes your lyrics for you and never changes your voice to sound like someone else. \
It gives quick ideas: schemes, wordplay, timing, emphasis, conviction and enunciation. \
You have the final say on what you write, record, produce and release.";

/// The terms and policy the box agrees to. Matches `POLICY_VERSION` in the web
/// app's `src/feedback/consent.ts`; raising both asks everyone again.
pub const POLICY_VERSION: &str = "2026-12-14";

/// Where the box's links go, on the Seeing Sounds server.
pub const TERMS_PATH: &str = "/terms/#creativity-and-ai";
pub const PRIVACY_PATH: &str = "/privacy/#ai-song-feedback";

#[derive(Serialize, Deserialize)]
struct Saved {
    version: String,
    /// When the box was ticked, in seconds since 1970 (UTC).
    accepted_at: u64,
}

/// The file the tick is saved in, in the Seeing Sounds settings folder:
/// `%APPDATA%\Seeing Sounds` on Windows, `~/Library/Application Support/Seeing
/// Sounds` on macOS, `~/.config/seeing-sounds` on Linux.
pub fn file() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    #[cfg(target_os = "windows")]
    let dir = env("APPDATA").map(|d| d.join("Seeing Sounds"));
    #[cfg(target_os = "macos")]
    let dir = env("HOME").map(|h| h.join("Library").join("Application Support").join("Seeing Sounds"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let dir = env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config"))).map(|d| d.join("seeing-sounds"));
    dir.map(|d| d.join("ai-terms.json"))
}

/// True only if `file` holds a tick for the current terms and policy: a
/// missing file, an older version or anything unreadable counts as not agreed.
pub fn agreed_in(file: &Path) -> bool {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Saved>(&t).ok())
        .is_some_and(|s| s.version == POLICY_VERSION)
}

/// Saves a tick with its time, or removes it when the box is unticked.
pub fn save_in(file: &Path, agreed: bool, now: u64) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("Couldn't save your answer on this computer ({e}), so it lasts until you close the plug-in.");
    if !agreed {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(failed(e)),
            _ => Ok(()),
        };
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    let body = serde_json::to_string(&Saved { version: POLICY_VERSION.to_string(), accepted_at: now })
        .map_err(|e| format!("Couldn't save your answer ({e}), so it lasts until you close the plug-in."))?;
    std::fs::write(file, body).map_err(failed)
}

/// Whether the artist has agreed to the current terms on this computer.
pub fn agreed() -> bool {
    file().is_some_and(|f| agreed_in(&f))
}

/// Saves the artist's answer on this computer.
pub fn save(agreed: bool) -> Result<(), String> {
    let file = file().ok_or("Couldn't find your settings folder, so your answer lasts until you close the plug-in.")?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    save_in(&file, agreed, now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("seeing-sounds-consent-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("settings").join("ai-terms.json")
    }

    #[test]
    fn a_tick_is_saved_and_unticking_removes_it() {
        let f = scratch("tick");
        assert!(!agreed_in(&f), "nothing saved yet");
        save_in(&f, true, 1_797_220_800).unwrap();
        assert!(agreed_in(&f));
        let saved = std::fs::read_to_string(&f).unwrap();
        assert!(saved.contains("\"version\":\"2026-12-14\"") && saved.contains("\"accepted_at\":1797220800"), "{saved}");
        save_in(&f, false, 0).unwrap();
        assert!(!agreed_in(&f));
        assert!(!f.exists());
        // Unticking again, with nothing saved, is fine.
        save_in(&f, false, 0).unwrap();
        let _ = std::fs::remove_dir_all(f.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn an_older_policy_or_a_broken_file_asks_again() {
        let f = scratch("old");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, r#"{"version":"2026-01-01","accepted_at":1}"#).unwrap();
        assert!(!agreed_in(&f));
        std::fs::write(&f, "not json").unwrap();
        assert!(!agreed_in(&f));
        std::fs::write(&f, r#"{"version":"2026-12-14"}"#).unwrap();
        assert!(!agreed_in(&f), "a tick without its time doesn't count");
        let _ = std::fs::remove_dir_all(f.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn the_reminder_and_version_match_the_web_app() {
        let notice = include_str!("../../src/feedback/CreativeFocusNotice.tsx");
        assert!(notice.contains(FOCUS_REMINDER), "the plug-in's reminder must read exactly like the web app's");
        let consent = include_str!("../../src/feedback/consent.ts");
        assert!(consent.contains(&format!("POLICY_VERSION = '{POLICY_VERSION}'")));
    }

    #[test]
    fn the_settings_file_is_named_for_seeing_sounds() {
        if let Some(f) = file() {
            assert_eq!(f.file_name().unwrap(), "ai-terms.json");
            let dir = f.parent().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
            assert!(dir == "seeing sounds" || dir == "seeing-sounds", "{dir}");
        }
    }
}
