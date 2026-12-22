"""Tests for /api/feedback with the AI provider replaced by a fake (no network)."""
import io

import numpy as np
import pytest
import soundfile as sf
from fastapi.testclient import TestClient

from api import ai_provider, main


@pytest.fixture
def client():
    return TestClient(main.app)


def wav_bytes(seconds=4.0, sr=22050):
    t = np.arange(int(seconds * sr)) / sr
    x = 0.3 * np.sin(2 * np.pi * 220 * t) * (1 + np.sign(np.sin(2 * np.pi * 2 * t))) / 2
    buf = io.BytesIO()
    sf.write(buf, x.astype(np.float32), sr, format="WAV", subtype="PCM_16")
    return buf.getvalue()


FAKE = {"summary": "ok", "next_steps": ["one"]}


@pytest.fixture
def enabled(monkeypatch):
    monkeypatch.setenv("GEMINI_API_KEY", "test-key")
    calls = []

    def fake(path, mime, facts, title, lyrics, notes):
        with open(path, "rb") as f:
            calls.append({"bytes": len(f.read()), "mime": mime, "facts": facts, "title": title, "lyrics": lyrics, "notes": notes})
        return FAKE

    monkeypatch.setattr(ai_provider, "song_feedback", fake)
    monkeypatch.setattr(main, "_feedback_day", {"day": "", "count": 0})
    return calls


def test_status_off_without_key(client, monkeypatch):
    monkeypatch.delenv("GEMINI_API_KEY", raising=False)
    assert client.get("/api/feedback/status").json()["enabled"] is False
    r = client.post("/api/feedback", files={"audio": ("a.wav", wav_bytes(), "audio/wav")})
    assert r.status_code == 503


def test_feedback_sends_audio_text_and_measurements(client, enabled):
    body = wav_bytes()
    r = client.post(
        "/api/feedback",
        files={"audio": ("My Song.wav", body, "audio/wav")},
        data={"lyrics": "line one\nline two", "notes": "is the hook strong?"},
    )
    assert r.status_code == 200, r.text
    out = r.json()
    assert out["feedback"] == FAKE
    call = enabled[0]
    assert call["bytes"] == len(body) and call["mime"] == "audio/wav"
    assert call["title"] == "My Song" and call["lyrics"].startswith("line one") and call["notes"]
    # The model is grounded in the engine's own numbers.
    assert call["facts"] == out["measured"]
    assert {"bpm", "key", "sections", "duration"} <= set(call["facts"])


def test_feedback_rejects_missing_audio_and_long_songs(client, enabled, monkeypatch):
    assert client.post("/api/feedback", data={"lyrics": "x"}).status_code == 400
    monkeypatch.setattr(main, "FEEDBACK_MAX_SECONDS", 2.0)
    r = client.post("/api/feedback", files={"audio": ("a.wav", wav_bytes(4.0), "audio/wav")})
    assert r.status_code == 413
    assert not enabled


def test_feedback_daily_limit(client, enabled, monkeypatch):
    monkeypatch.setattr(main, "FEEDBACK_DAILY_LIMIT", 1)
    send = lambda: client.post("/api/feedback", files={"audio": ("a.wav", wav_bytes(), "audio/wav")})
    assert send().status_code == 200
    assert send().status_code == 429
    assert len(enabled) == 1


def test_provider_failure_is_a_clean_error(client, monkeypatch):
    monkeypatch.setenv("GEMINI_API_KEY", "test-key")
    monkeypatch.setattr(main, "_feedback_day", {"day": "", "count": 0})

    def boom(*a):
        raise ai_provider.FeedbackUnavailable("The AI service failed: Timeout.")

    monkeypatch.setattr(ai_provider, "song_feedback", boom)
    r = client.post("/api/feedback", files={"audio": ("a.wav", wav_bytes(), "audio/wav")})
    assert r.status_code == 502 and "AI service" in r.json()["error"]


def test_schema_requires_every_section():
    req = set(ai_provider.FEEDBACK_SCHEMA["required"])
    assert {"feeling", "lyrics", "delivery", "mainstream", "mix", "next_steps"} <= req


def test_feedback_follows_the_creative_ai_policy():
    """Mel's Dec 12 and 14, 2026 policy: quick ideas are fine; finished lyrics
    and voice changes are not, and feedback never turns into making audio. The
    model is told so, and the answer has a place for the ideas."""
    rules = ai_provider.SYSTEM_INSTRUCTION
    assert "Never write lyrics for the artist" in rules
    assert "sound like another person" in rules
    assert "don't offer to make songs, beats or audio here" in rules
    assert "decides what they write, record, produce and release" in rules

    schema = ai_provider.FEEDBACK_SCHEMA
    assert "suggestions" in schema["required"]
    item = schema["properties"]["suggestions"]["items"]
    assert set(item["properties"]["kind"]["enum"]) == {"scheme", "wordplay", "timing", "emphasis", "conviction", "enunciation"}
    assert set(item["required"]) == {"kind", "time", "idea"}


# ---- Claude on Google Cloud (Anthropic managed) as the second provider ----

def _clear_providers(monkeypatch):
    for k in ("AI_PROVIDER", "GEMINI_API_KEY", "ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID", "CLAUDE_MODEL"):
        monkeypatch.delenv(k, raising=False)


def test_provider_choice(monkeypatch):
    _clear_providers(monkeypatch)
    assert ai_provider.provider() is None and not ai_provider.configured()
    monkeypatch.setenv("ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID", "wrkspc_test")
    assert ai_provider.provider() == "claude" and ai_provider.model_name() == ai_provider.DEFAULT_CLAUDE_MODEL
    assert not ai_provider.hears_audio()
    monkeypatch.setenv("GEMINI_API_KEY", "k")
    assert ai_provider.provider() == "gemini"  # auto prefers Gemini, which hears the audio
    monkeypatch.setenv("AI_PROVIDER", "claude")
    assert ai_provider.provider() == "claude"
    monkeypatch.setenv("CLAUDE_MODEL", "claude-haiku-5-5")
    assert ai_provider.model_name() == "claude-haiku-5-5"
    monkeypatch.delenv("ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID")
    assert ai_provider.provider() is None  # asked for Claude, Claude isn't set up


def test_claude_feedback_uses_a_forced_tool_and_never_sends_audio(monkeypatch):
    import anthropic, types as t
    _clear_providers(monkeypatch)
    monkeypatch.setenv("AI_PROVIDER", "claude")
    monkeypatch.setenv("ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID", "wrkspc_test")
    sent = {}

    class FakeClient:
        def __init__(self, **kw):
            self.messages = self

        def create(self, **kw):
            sent.update(kw)
            return t.SimpleNamespace(content=[t.SimpleNamespace(type="tool_use", input={"summary": "ok"})])

    monkeypatch.setattr(anthropic, "AnthropicGoogleCloud", FakeClient)
    out = ai_provider.song_feedback("/no/such/file.wav", "audio/wav", {"bpm": 92}, "Song", "my lyrics", "")
    assert out == {"summary": "ok"}
    assert sent["tool_choice"] == {"type": "tool", "name": "song_feedback"}
    assert sent["tools"][0]["input_schema"] is ai_provider.FEEDBACK_SCHEMA
    assert "not hearing it" in sent["system"] and "Never write lyrics" in sent["system"]
    assert "listening to the actual" not in sent["system"]
    assert sent["messages"][0]["content"].count("my lyrics") == 1


def test_claude_failure_is_reported_safely(monkeypatch):
    import anthropic
    _clear_providers(monkeypatch)
    monkeypatch.setenv("ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID", "wrkspc_test")

    def boom(**kw):
        raise PermissionError("no role")

    monkeypatch.setattr(anthropic, "AnthropicGoogleCloud", boom)
    with pytest.raises(ai_provider.FeedbackUnavailable, match="PermissionError"):
        ai_provider.song_feedback("x.wav", "audio/wav", {}, "", "", "")
