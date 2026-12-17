"""Detailed song feedback from Gemini or Claude, grounded in the math engine's numbers.

Everything that talks to the AI model lives here, so the provider can change
without touching the server or the engines. The model listens to the song
itself (uploaded through the Gemini Files API, then deleted) and gets the
measured tempo, key, sections and energy as facts it must not contradict.

Seeing Sounds' creative AI policy (Mel, Dec 12 and 14, 2026) is built into the
instructions below: the model never writes the artist's lyrics word for word
and never offers to change the artist's voice to sound like someone else. It
may give quick suggestions (schemes, wordplay ideas, timing, emphasis,
conviction, enunciation). Feedback is words only; AI-made audio, where offered,
is a separate feature the artist turns on, labeled and approved by them. The
artist has the final say.

Two providers, picked by AI_PROVIDER:
  gemini  listens to the song itself (Gemini Files API), plus the measurements.
  claude  Claude on Google Cloud (Anthropic managed), billed through the Google
          Cloud project. Claude reads the measurements, title, lyrics and
          notes but does not hear the audio, so delivery and clarity notes say
          so instead of guessing.

Configuration (environment):
  AI_PROVIDER      "gemini", "claude" or "auto" (default): auto uses Gemini when
                   its key is set, otherwise Claude when it is set up
  GEMINI_API_KEY   turns Gemini on
  GEMINI_MODEL     Gemini model id, default below
  ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID   turns Claude on (starts with wrkspc_)
  ANTHROPIC_GOOGLE_CLOUD_PROJECT        Google Cloud project (falls back to
                   GOOGLE_CLOUD_PROJECT, then the service's own project)
  CLAUDE_MODEL     Claude model id, default below
Claude signs in with the server's Google credentials (on Cloud Run, the
service account; it needs roles/claude.user). There is no API key.
"""
import json
import os
import time

DEFAULT_MODEL = "gemini-3.8-flash"
DEFAULT_CLAUDE_MODEL = "claude-sonnet-5-5"

CLAUDE_TEXT_ONLY = """
You are reading this song, not hearing it: you get the measurements, the title,
the artist's lyrics and notes, but no audio. Never describe how anything sounds
as if you heard it. For delivery.enunciation and delivery.flow, say plainly
that they need a listen and give what you can from the lyrics on the page
(syllable density, where the rhymes land against the measured bars). Leave
delivery.clarity_notes empty. Base mix notes only on the measurements (energy,
brightness, density by section) and say so. If no lyrics were given, say that
lyric feedback needs the lyrics pasted in."""

SYSTEM_INSTRUCTION = """You are a senior A&R and mix engineer giving an independent artist detailed,
honest, useful feedback on one of their songs. You are listening to the actual
audio. You also get measurements from a deterministic analysis engine; treat
them as facts (tempo, key, section times, energy) and never contradict them. If
what you hear seems to disagree, say so in measurement_notes instead of
changing the numbers.

Rules:
- Be specific: point to timestamps (m:ss) whenever you can.
- Quote lyrics only as you actually hear them. If a word is unclear, write
  [unclear] rather than guessing, and say so in clarity notes.
- Comparable lanes describe a style or a scene ("melodic Atlanta trap",
  "Detroit street rap"), with artists only as reference points for that lane,
  never as claims that the song copies or sounds identical to anyone.
- Mainstream appeal is an opinion with reasons, not a prediction of sales.
- Be encouraging but direct; every weakness gets a concrete fix.
- Write for the artist, in plain language.

Creative line (Seeing Sounds policy, never cross it):
- Never write lyrics for the artist: no new, finished or rewritten lines, bars,
  hooks or verses, anywhere in your answer. Quoting their own words is fine.
- Never suggest changing the artist's voice to sound like another person.
  This feedback is words only: don't offer to make songs, beats or audio here.
- Suggestions are quick pointers, one or two sentences each: rhyme or
  structure schemes, wordplay directions (name the idea or the sound, at most a
  word or two as an example, never a finished line), timing and pocket,
  emphasis, conviction, and enunciation. Tie each one to a timestamp when you can.
- The artist decides what they write, record, produce and release. Offer
  ideas; never tell them what they must do."""

# The kinds of quick suggestion the model may give (see the creative line above).
SUGGESTION_KINDS = ("scheme", "wordplay", "timing", "emphasis", "conviction", "enunciation")

FEEDBACK_SCHEMA = {
    "type": "object",
    "properties": {
        "summary": {"type": "string", "description": "Two or three sentences on the song as a whole."},
        "feeling": {
            "type": "object",
            "properties": {
                "mood": {"type": "string"},
                "atmosphere": {"type": "string"},
                "energy_arc": {"type": "string", "description": "How energy moves across the song, with timestamps."},
            },
            "required": ["mood", "atmosphere", "energy_arc"],
        },
        "lyrics": {
            "type": "object",
            "properties": {
                "themes": {"type": "array", "items": {"type": "string"}},
                "story": {"type": "string"},
                "breakdown": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "start": {"type": "string", "description": "m:ss"},
                            "end": {"type": "string", "description": "m:ss"},
                            "section": {"type": "string", "description": "intro, verse 1, hook, bridge, outro..."},
                            "notes": {"type": "string"},
                        },
                        "required": ["start", "end", "section", "notes"],
                    },
                },
                "standout_lines": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {"time": {"type": "string"}, "line": {"type": "string"}, "why": {"type": "string"}},
                        "required": ["time", "line", "why"],
                    },
                },
            },
            "required": ["themes", "story", "breakdown", "standout_lines"],
        },
        "delivery": {
            "type": "object",
            "properties": {
                "enunciation": {"type": "string"},
                "flow": {"type": "string"},
                "clarity_notes": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {"time": {"type": "string"}, "note": {"type": "string"}},
                        "required": ["time", "note"],
                    },
                },
            },
            "required": ["enunciation", "flow", "clarity_notes"],
        },
        "suggestions": {
            "type": "array",
            "description": "Quick writing ideas, never finished lyrics. Three to eight, most useful first.",
            "items": {
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "enum": list(SUGGESTION_KINDS)},
                    "time": {"type": "string", "description": "m:ss, or 'throughout'"},
                    "idea": {"type": "string", "description": "One or two sentences. No new or rewritten lyric lines."},
                },
                "required": ["kind", "time", "idea"],
            },
        },
        "mainstream": {
            "type": "object",
            "properties": {
                "appeal": {"type": "string"},
                "hook_strength": {"type": "string"},
                "comparable_lanes": {"type": "array", "items": {"type": "string"}},
                "playlist_fit": {"type": "array", "items": {"type": "string"}},
            },
            "required": ["appeal", "hook_strength", "comparable_lanes", "playlist_fit"],
        },
        "mix": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "area": {"type": "string", "description": "vocals, 808/low end, drums, stereo image, loudness..."},
                    "time": {"type": "string", "description": "m:ss, or 'throughout'"},
                    "note": {"type": "string"},
                    "fix": {"type": "string"},
                },
                "required": ["area", "time", "note", "fix"],
            },
        },
        "next_steps": {"type": "array", "items": {"type": "string"}, "description": "The three to five most valuable changes, in order."},
        "measurement_notes": {"type": "string", "description": "Anything heard that seems to disagree with the measurements; empty if none."},
    },
    "required": ["summary", "feeling", "lyrics", "delivery", "suggestions", "mainstream", "mix", "next_steps", "measurement_notes"],
}


class FeedbackUnavailable(RuntimeError):
    """The feature is off (no key) or the provider failed; the message is safe to show."""


def _gemini_ready() -> bool:
    return bool(os.environ.get("GEMINI_API_KEY"))


def _claude_ready() -> bool:
    return bool(os.environ.get("ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID"))


def provider() -> str | None:
    """Which model answers: "gemini", "claude", or None when neither is set up."""
    choice = (os.environ.get("AI_PROVIDER") or "auto").strip().lower()
    if choice == "gemini":
        return "gemini" if _gemini_ready() else None
    if choice == "claude":
        return "claude" if _claude_ready() else None
    if _gemini_ready():
        return "gemini"
    if _claude_ready():
        return "claude"
    return None


def configured() -> bool:
    return provider() is not None


def model_name() -> str:
    if provider() == "claude":
        return os.environ.get("CLAUDE_MODEL") or DEFAULT_CLAUDE_MODEL
    return os.environ.get("GEMINI_MODEL") or DEFAULT_MODEL


def hears_audio() -> bool:
    """Gemini listens to the song; Claude works from the measurements and text."""
    return provider() == "gemini"


def _mmss(sec) -> str:
    sec = max(0, int(round(float(sec))))
    return f"{sec // 60}:{sec % 60:02d}"


def measured_facts(report: dict) -> dict:
    """The parts of a math_engine report the model should rely on, compactly."""
    vm, det = report["verified_math"], report["detailed"]
    key = det.get("key") or {}
    bg = det.get("beat_grid") or {}
    return {
        "duration": _mmss(report["track"]["duration_sec"]),
        "bpm": vm["bpm"],
        "key": key.get("label"),
        "key_confidence": key.get("confidence"),
        "key_runner_up": key.get("runner_up"),
        "bars": bg.get("bars"),
        "on_beat_percent": bg.get("on_beat_pct"),
        "sections": [
            {"from": _mmss(s["start_sec"]), "to": _mmss(s["end_sec"]), "energy": d["energy"], "brightness": d["brightness"],
             "onsets_per_sec": d["onsets_per_sec"]}
            for s, d in zip(vm["sections"], det["sections"])
        ],
        "phrases": [
            {"from": _mmss(p["start_sec"]), "to": _mmss(p["end_sec"]), "shape": p["shape"], "peak": _mmss(p["peak_sec"])}
            for p in det.get("phrases", [])
        ],
        "tension_peak": _mmss(det["tension"]["peak_sec"]),
        "tension_low": _mmss(det["tension"]["low_sec"]),
    }


def build_prompt(facts: dict, title: str, lyrics: str, notes: str) -> str:
    parts = [
        f"Song title: {title or 'untitled'}",
        "Measured by the analysis engine (facts):",
        json.dumps(facts, indent=1),
    ]
    if lyrics.strip():
        parts += ["The artist's lyrics (use them to check what you hear; the audio is the source of truth for delivery):", lyrics.strip()]
    if notes.strip():
        parts += ["What the artist wants feedback on:", notes.strip()]
    parts.append("Give your detailed feedback on this song in the required JSON format.")
    return "\n\n".join(parts)


def song_feedback(audio_path: str, mime_type: str, facts: dict, title: str = "", lyrics: str = "", notes: str = "") -> dict:
    """Ask the configured model for feedback and return it as a FEEDBACK_SCHEMA dict."""
    which = provider()
    if which is None:
        raise FeedbackUnavailable("Song feedback isn't turned on for this server yet.")
    if which == "claude":
        return _claude_feedback(facts, title, lyrics, notes)
    return _gemini_feedback(audio_path, mime_type, facts, title, lyrics, notes)


def _claude_feedback(facts: dict, title: str, lyrics: str, notes: str) -> dict:
    """Claude on Google Cloud (Anthropic managed). Text only: the audio stays on the server.

    The answer comes back through a forced tool call whose input schema is
    FEEDBACK_SCHEMA, so it has the same shape as Gemini's.
    """
    try:
        from anthropic import AnthropicGoogleCloud
    except ImportError as exc:
        raise FeedbackUnavailable("Claude isn't installed on this server.") from exc
    try:
        client = AnthropicGoogleCloud(project=os.environ.get("ANTHROPIC_GOOGLE_CLOUD_PROJECT") or os.environ.get("GOOGLE_CLOUD_PROJECT") or None)
        res = client.messages.create(
            model=model_name(),
            max_tokens=8000,
            temperature=0.6,
            system=SYSTEM_INSTRUCTION.replace("You are listening to the actual\naudio. ", "") + "\n" + CLAUDE_TEXT_ONLY,
            tools=[{"name": "song_feedback", "description": "Return the detailed feedback for this song.", "input_schema": FEEDBACK_SCHEMA}],
            tool_choice={"type": "tool", "name": "song_feedback"},
            messages=[{"role": "user", "content": build_prompt(facts, title, lyrics, notes)}],
        )
    except Exception as exc:  # credentials, permissions, quota, network, model errors
        raise FeedbackUnavailable(f"The AI service failed: {type(exc).__name__}.") from exc
    for block in res.content:
        if getattr(block, "type", None) == "tool_use" and isinstance(block.input, dict):
            return block.input
    raise FeedbackUnavailable("The AI service returned an unreadable answer; try again.")


def _gemini_feedback(audio_path: str, mime_type: str, facts: dict, title: str, lyrics: str, notes: str) -> dict:
    """Upload the audio, ask Gemini, delete the upload, return the parsed feedback."""
    from google import genai
    from google.genai import types

    client = genai.Client(api_key=os.environ["GEMINI_API_KEY"])
    uploaded = None
    try:
        uploaded = client.files.upload(file=audio_path, config=types.UploadFileConfig(mime_type=mime_type))
        # Large files are processed before they can be used.
        deadline = time.time() + 300
        while getattr(uploaded.state, "name", str(uploaded.state)) == "PROCESSING" and time.time() < deadline:
            time.sleep(2)
            uploaded = client.files.get(name=uploaded.name)
        if getattr(uploaded.state, "name", str(uploaded.state)) == "FAILED":
            raise FeedbackUnavailable("The AI service couldn't read this audio file.")
        res = client.models.generate_content(
            model=model_name(),
            contents=[uploaded, build_prompt(facts, title, lyrics, notes)],
            config=types.GenerateContentConfig(
                system_instruction=SYSTEM_INSTRUCTION,
                response_mime_type="application/json",
                response_json_schema=FEEDBACK_SCHEMA,
                temperature=0.6,
            ),
        )
        try:
            return json.loads(res.text)
        except (TypeError, ValueError) as exc:
            raise FeedbackUnavailable("The AI service returned an unreadable answer; try again.") from exc
    except FeedbackUnavailable:
        raise
    except Exception as exc:  # network, quota, invalid key, model errors
        raise FeedbackUnavailable(f"The AI service failed: {type(exc).__name__}.") from exc
    finally:
        if uploaded is not None:
            try:
                client.files.delete(name=uploaded.name)
            except Exception:
                pass
