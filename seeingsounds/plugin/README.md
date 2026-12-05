# Seeing Sounds plug-in

Seeing Sounds inside a DAW. This first stage is a CLAP effect that:

- passes audio through untouched;
- reads the track's **key** and **tempo** live, from the last 12 seconds it heard,
  updated about once a second;
- shows the session tempo from the host next to the detected tempo, and says
  when the track is in half or double time against it;
- starts a fresh reading each time playback starts.

The tempo and key code (`src/analysis.rs`) is a port of `estimate_tempo`,
`key_chroma` and `estimate_key` in `../math_engine.py`, with the same constants
and steps, so the plug-in, the web app and the server agree. Analysis runs on its
own thread; the audio thread only copies samples into a lock-free ring buffer. A
reading takes about 0.1 s of one CPU core.

## Build

You need Rust 1.80 or newer. On Linux, install the X11 and OpenGL headers first
(Debian/Ubuntu: `libx11-xcb-dev libxcb-dri2-0-dev libgl1-mesa-dev libxcursor-dev`).

```bash
cargo xtask bundle seeing_sounds_plugin --release
```

The plug-in is written to `target/bundled/Seeing Sounds.clap`. Copy it to your
CLAP folder (macOS `~/Library/Audio/Plug-Ins/CLAP`, Windows
`C:\Program Files\Common Files\CLAP`, Linux `~/.clap`) and rescan in a CLAP host
(Bitwig, Reaper, FL Studio 2024+, Studio One 6.5+).

Tests:

```bash
cargo test --release
```

To compare the port with the Python engine on your own files:

```bash
cargo run --release --example analyze -- song.wav
```

```bash
python3 ../math_engine.py song.wav
```

## Formats and licensing

| Format | Status |
|---|---|
| CLAP | Default build. |
| VST3 | `--features vst3`. NIH-plug's VST3 bindings are GPLv3, so a VST3 binary must be distributed under the GPLv3 (with its source). Not shipped yet. |
| AU (Logic) | Not yet. Needs an AU wrapper and an Apple Developer account for signing. |

Release builds for macOS and Windows also need code signing (and macOS
notarization) before other people can load them without warnings.
