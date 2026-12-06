# Seeing Sounds plug-in

Seeing Sounds inside a DAW. A CLAP effect that:

- passes audio through untouched;
- reads the track's **key** and **tempo** live, from the last 12 seconds it heard,
  updated about once a second;
- shows the session tempo from the host next to the detected tempo, and says
  when the track is in half or double time against it;
- shows the **chord now** (from the last 2 seconds, twice a second);
- while the song plays, files each chord and the loudness under the bar it was
  heard in, and shows the last 8 bars as a strip (brighter = louder);
- **Save chords as MIDI** writes the mapped bars, one chord per bar at the
  session tempo, to `Music/Seeing Sounds` in your home folder, named with the
  bar it starts at, ready to drag into the DAW;
- **Song feedback** (second tab): records a take of the song as it plays and,
  when you press **Get detailed feedback**, sends it with any title, lyrics and
  notes to the Seeing Sounds server (`app.yeahmel.com/api/feedback`, the same
  AI feedback as the web app). The answer covers feeling, lyrics, delivery,
  mainstream appeal, mix notes and next steps, and can be copied or saved as
  text next to the MIDI files.

Key and tempo reset each time playback starts; the bar map builds up over
plays until you press **Clear bars**. Chord reading on full mixes is a guide,
not a transcription: vocals, melodies and 808 overtones can add notes.

## Get it without building

Download the latest release (no GitHub account needed):

- **Mac** (Apple silicon and Intel):
  <https://github.com/YEAHMEL-INC-L-L-C/foundation/releases/latest/download/Seeing-Sounds-macOS.zip>
- **Windows** (64-bit):
  <https://github.com/YEAHMEL-INC-L-L-C/foundation/releases/latest/download/Seeing-Sounds-Windows.zip>

Each zip holds the plug-in and an `INSTALL.txt` with these steps.

To publish a new release, raise `version` in `Cargo.toml`, merge, then run the
"Seeing Sounds plug-in" workflow on `main` from the Actions tab with **Publish a
release** ticked. Every other change to `plugin/` also builds both zips as run
artifacts (download needs a GitHub sign-in).

- **Windows:** unzip and put `Seeing Sounds.clap` in
  `C:\Program Files\Common Files\CLAP`.
- **macOS:** unzip, put `Seeing Sounds.clap` in `~/Library/Audio/Plug-Ins/CLAP`,
  then clear the download quarantine (the build is not notarized yet):

  ```bash
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/Seeing\ Sounds.clap
  ```

### FL Studio

FL Studio 2024 and newer load CLAP plug-ins. Open **Options > Manage plugins**,
make sure the CLAP folder above is in the search paths, and click **Find
installed plugins**. Seeing Sounds is then under **Effects**: put it on a mixer
insert (the master to read the whole beat, or one track), open it, and press
play. FL's playlist bars match the bar numbers in the strip, so a saved MIDI file
"from bar 9" goes at bar 9.

For feedback, put it on the **master**, open **Song feedback**, press
**Record a take**, play the song from the top, and stop at the end (or press
**Stop**). The take is mono at about 22 kHz, up to 15 minutes, and stays in
memory until you send it. Nothing is uploaded until you press **Get detailed
feedback**; see the [privacy policy](https://app.yeahmel.com/privacy/#ai-song-feedback).
Set `SEEING_SOUNDS_SERVER` to point the plug-in at another server for testing.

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

To see the window outside a DAW, filled with sample readings:

```bash
cargo run --example preview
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
| VST3 | `--features vst3`. NIH-plug's VST3 bindings are GPLv3, which the plug-in's AGPLv3 license allows combining with. Not shipped yet. |
| AU (Logic) | Not yet. Needs an AU wrapper and an Apple Developer account for signing. |

The plug-in is free software under the GNU AGPL v3 or later, like the rest of
Seeing Sounds (see `../LICENSE`).

Release builds for macOS and Windows also need code signing (and macOS
notarization) before other people can load them without warnings.
