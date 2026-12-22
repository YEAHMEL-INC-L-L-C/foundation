"""Seeing Sounds web server for Google Cloud Run.

GET  /             the React app (built into dist/ by `npm run build`)
POST /api/analyze  math_engine.py report for the uploaded audio
POST /api/visual   visual_engine.py color and motion frames for the uploaded audio
POST /api/feedback detailed song feedback from Gemini (ai_provider.py), grounded
                   in the math engine's measurements; multipart form with the
                   audio plus optional title, lyrics and notes
GET  /api/feedback/status  whether feedback is turned on
GET  /api/health   liveness check

Audio is sent as the raw request body (WAV, FLAC, OGG or MP3), of any size.
The upload is written to a temporary file, read once as mono audio, and the
file is deleted before the math runs. Nothing is kept after the response.

Cloud Run caps HTTP/1 request bodies at 32 MiB, so deploy with --use-http2
(the container serves HTTP/2 cleartext through Hypercorn). See docs/cloud-run.md.
"""
import asyncio
import mimetypes
import os
import shutil
import sys
import tempfile
import threading
import time
from pathlib import Path

from fastapi import FastAPI, Query, Request
from fastapi.concurrency import run_in_threadpool
from fastapi.responses import JSONResponse
from fastapi.staticfiles import StaticFiles

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

import math_engine  # noqa: E402
import visual_engine  # noqa: E402
from api import ai_provider  # noqa: E402
from api import store  # noqa: E402

# The slim Python image has no system MIME table, so without these the ZEAL
# songs and art go out as application/octet-stream, which Safari won't play.
for _type, _ext in (("audio/mp4", ".m4a"), ("audio/mpeg", ".mp3"), ("audio/wav", ".wav"), ("image/webp", ".webp")):
    mimetypes.add_type(_type, _ext)

# Optional upload cap in bytes; 0 (the default) means no limit.
MAX_BODY_BYTES = int(os.environ.get("MAX_BODY_BYTES", "0"))
DIST_DIR = Path(os.environ.get("DIST_DIR", ROOT / "dist"))
# Songs decoded and measured at the same time on one instance; the rest wait
# their turn. Cloud Run sends an instance many requests at once so that pages
# load quickly (--concurrency), and this keeps the memory and CPU use of the
# audio work where it was. Uploading doesn't take a turn.
MAX_MEASURING = int(os.environ.get("MAX_MEASURING", "4"))
_measuring = asyncio.Semaphore(MAX_MEASURING)

app = FastAPI(title="Seeing Sounds", docs_url="/api/docs", openapi_url="/api/openapi.json")


def _error(status, message):
    return JSONResponse({"error": message}, status_code=status)


def _too_large():
    return _error(413, f"This file is larger than this server allows ({MAX_BODY_BYTES:,} bytes).")


async def _measure(request: Request, work):
    """Stream the body to a temporary file, read it as mono audio and return
    work(mono, sample_rate), or an error response.
    """
    declared = request.headers.get("content-length")
    if MAX_BODY_BYTES and declared and declared.isdigit() and int(declared) > MAX_BODY_BYTES:
        return _too_large()
    with tempfile.NamedTemporaryFile(suffix=".audio") as tmp:
        size = 0
        async for chunk in request.stream():
            size += len(chunk)
            if MAX_BODY_BYTES and size > MAX_BODY_BYTES:
                return _too_large()
            tmp.write(chunk)
        if not size:
            return _error(400, "Send the audio file as the request body.")
        tmp.flush()
        async with _measuring:
            try:
                mono, sr = await run_in_threadpool(math_engine.read_mono, tmp.name)
            except Exception as exc:  # soundfile raises several types for unreadable audio
                return _error(400, f"Could not read this audio: {exc}")
            tmp.close()  # deletes the upload before the math runs
            return await run_in_threadpool(work, mono, sr)


app.include_router(store.router)


@app.get("/api/health")
def health():
    return {"ok": True, "service": "seeing-sounds", "runtime": "python"}


@app.post("/api/analyze")
async def analyze(
    request: Request,
    filename: str = Query("uploaded.wav", max_length=255),
    hop_ms: float = Query(50, gt=5, le=500),
    include_series: bool = False,
    include_visual: bool = Query(False, description="Also return the /api/visual frames, so one upload does both."),
    fps: int = Query(visual_engine.DEFAULT_FPS, ge=10, le=60),
):
    def work(mono, sr):
        report = math_engine.analyze_samples(mono, sr, filename, hop_ms, include_series)
        if include_visual:
            report["visual"] = visual_engine.visual_report(mono, sr, fps)
        return report

    return await _measure(request, work)


@app.post("/api/visual")
async def visual(request: Request, fps: int = Query(visual_engine.DEFAULT_FPS, ge=10, le=60)):
    return await _measure(request, lambda mono, sr: visual_engine.visual_report(mono, sr, fps))


# Feedback costs money per song, so each instance caps it: songs longer than
# FEEDBACK_MAX_SECONDS are refused, and at most FEEDBACK_DAILY_LIMIT requests
# run per instance per UTC day (0 turns the cap off).
FEEDBACK_MAX_SECONDS = float(os.environ.get("FEEDBACK_MAX_SECONDS", "900"))
FEEDBACK_DAILY_LIMIT = int(os.environ.get("FEEDBACK_DAILY_LIMIT", "100"))
FEEDBACK_TEXT_LIMIT = 20000
_feedback_lock = threading.Lock()
_feedback_day = {"day": "", "count": 0}
AUDIO_TYPES = {".wav": "audio/wav", ".mp3": "audio/mpeg", ".m4a": "audio/mp4", ".aac": "audio/aac",
               ".flac": "audio/flac", ".ogg": "audio/ogg", ".aiff": "audio/aiff", ".aif": "audio/aiff"}


def _take_feedback_slot():
    if not FEEDBACK_DAILY_LIMIT:
        return True
    today = time.strftime("%Y-%m-%d", time.gmtime())
    with _feedback_lock:
        if _feedback_day["day"] != today:
            _feedback_day.update(day=today, count=0)
        if _feedback_day["count"] >= FEEDBACK_DAILY_LIMIT:
            return False
        _feedback_day["count"] += 1
        return True


@app.get("/api/feedback/status")
def feedback_status():
    on = ai_provider.configured()
    return {"enabled": on, "model": ai_provider.model_name() if on else None,
            "provider": ai_provider.provider(), "hears_audio": ai_provider.hears_audio(),
            "max_seconds": FEEDBACK_MAX_SECONDS}


@app.post("/api/feedback")
async def feedback(request: Request):
    if not ai_provider.configured():
        return _error(503, "Song feedback isn't turned on for this server yet.")
    try:
        form = await request.form(max_files=1, max_fields=4)
    except Exception:
        return _error(400, "Send a form with the audio file in the 'audio' field.")
    upload = form.get("audio")
    if upload is None or isinstance(upload, str):
        return _error(400, "Send the audio file in the 'audio' field.")
    text = {k: str(form.get(k) or "")[:FEEDBACK_TEXT_LIMIT] for k in ("title", "lyrics", "notes")}
    name = upload.filename or "song.wav"
    suffix = Path(name).suffix.lower()
    mime = AUDIO_TYPES.get(suffix) or (upload.content_type if (upload.content_type or "").startswith("audio/") else "audio/wav")
    with tempfile.NamedTemporaryFile(suffix=suffix or ".audio") as tmp:
        await run_in_threadpool(shutil.copyfileobj, upload.file, tmp)
        tmp.flush()
        await upload.close()
        if MAX_BODY_BYTES and tmp.tell() > MAX_BODY_BYTES:
            return _too_large()
        async with _measuring:  # not held while the AI writes the feedback
            try:
                mono, sr = await run_in_threadpool(math_engine.read_mono, tmp.name)
            except Exception as exc:
                return _error(400, f"Could not read this audio: {exc}")
            if len(mono) / sr > FEEDBACK_MAX_SECONDS:
                return _error(413, f"Feedback takes songs up to {int(FEEDBACK_MAX_SECONDS // 60)} minutes.")
            if not _take_feedback_slot():
                return _error(429, "Today's song feedback limit is reached. Try again tomorrow.")
            report = await run_in_threadpool(math_engine.analyze_samples, mono, sr, name)
            del mono
        facts = ai_provider.measured_facts(report)
        try:
            result = await run_in_threadpool(
                ai_provider.song_feedback, tmp.name, mime, facts, text["title"] or Path(name).stem, text["lyrics"], text["notes"]
            )
        except ai_provider.FeedbackUnavailable as exc:
            return _error(502, str(exc))
    return {"feedback": result, "measured": facts, "model": ai_provider.model_name(),
            "provider": ai_provider.provider(), "hears_audio": ai_provider.hears_audio()}


ART_EXTENSIONS = {".png", ".webp", ".jpg", ".jpeg"}


@app.get("/zeal/art/manifest.json")
def zeal_art_manifest():
    """List the ZEAL cover images present (including Cropped/ and Full_Canvas/),
    as paths relative to the art folder, so the page requests only those."""
    folder = DIST_DIR / "zeal" / "art"
    files = []
    if folder.is_dir():
        for path in folder.rglob("*"):
            rel = path.relative_to(folder)
            if (
                path.is_file()
                and path.suffix.lower() in ART_EXTENSIONS
                and len(rel.parts) <= 2
                and not any(part.startswith(".") for part in rel.parts)
            ):
                files.append(rel.as_posix())
    return JSONResponse({"files": sorted(files)}, headers={"Cache-Control": "no-cache"})


@app.api_route("/api/{rest:path}", methods=["GET", "POST", "PUT", "DELETE", "PATCH"])
def api_not_found(rest: str):
    return _error(404, "Not found.")


if DIST_DIR.is_dir():
    app.mount("/", StaticFiles(directory=DIST_DIR, html=True), name="app")
