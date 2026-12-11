# Seeing Sounds plug-in

Seeing Sounds inside a DAW. A CLAP and VST3 effect that:

- passes audio through untouched;
- reads the track's **key** and **tempo** live, from the last 12 seconds it heard,
  updated about once a second;
- shows the session tempo from the host next to the detected tempo, and says
  when the track is in half or double time against it;
- shows the **chord now** (from the last 2 seconds, twice a second) and its
  **roman numeral** in the key;
- while the song plays, files each chord and the loudness under the bar it was
  heard in, and shows the bars as a strip (brighter = louder), each with its
  chord and roman numeral;
- **Save chords as MIDI** writes the mapped bars, one chord per bar at the
  session tempo with the key's signature, to `Music/Seeing Sounds` in your home
  folder, named with the bar it starts at, ready to drag into the DAW.

You decide what the reading can't:

- **Key:** click the key card to lock the key; click the runner-up under it
  ("or B major") to use that instead; right-click to pick any of the 24 keys.
  The piano, the roman numerals and the MIDI files follow your choice, and the
  lock is saved with the project. Click again to follow the reading.
- **Chords:** click a bar to fix its chord: pick from what was heard in that
  bar (with each chord's share of the readings), the key's seven chords, any
  root and chord type, or a rest. A pink dot marks bars you set; "Back to what
  was heard" undoes it. Corrections last until **Clear bars**.
- **Selecting:** drag across bars (or shift-click) to select them, then **Save
  bars 9–12 as MIDI** saves just those, starting exactly at the first one.
- **Going back:** scroll over the strip (or use ‹ ›) to see older bars, up to
  the last 256; **Back to now** follows the playhead again.
- **Hints:** hover the key card for what the confidence number means and the
  notes that decide between the key and its runner-up; hover a bar or the chord
  card for its roman numeral and what that chord does in the key.
- **Size:** drag the window's bottom-right corner to resize it; wider shows up
  to 16 bars.

The confidence is how closely the notes heard line up with the key's profile
(a Pearson correlation, shown as a percentage), not a probability. Two keys a few
points apart, like D# minor at 73% and B major at 66%, share most of their
notes; the hint names the ones that differ (here F against E).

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

Each zip holds the plug-in as both `Seeing Sounds.vst3` and `Seeing Sounds.clap`
(the same plug-in; install either or both) and an `INSTALL.txt` with these steps.

To publish a new release, raise `version` in `Cargo.toml`, merge, then run the
"Seeing Sounds plug-in" workflow on `main` from the Actions tab with **Publish a
release** ticked. Every other change to `plugin/` also builds both zips as run
artifacts (download needs a GitHub sign-in).

- **Windows:** unzip and put `Seeing Sounds.vst3` in
  `C:\Program Files\Common Files\VST3` and/or `Seeing Sounds.clap` in
  `C:\Program Files\Common Files\CLAP`.
- **macOS:** unzip, put `Seeing Sounds.vst3` in `~/Library/Audio/Plug-Ins/VST3`
  and/or `Seeing Sounds.clap` in `~/Library/Audio/Plug-Ins/CLAP`, then clear the
  download quarantine (the build is not notarized yet):

  ```bash
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/Seeing\ Sounds.vst3
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/Seeing\ Sounds.clap
  ```

Pro Tools loads only AAX plug-ins, so it can't load either format yet.

### FL Studio

Any FL Studio from 20 loads the VST3; FL Studio 2024 and newer also load the
CLAP. Open **Options > Manage plugins**, make sure the VST3 (or CLAP) folder above
is in the search paths, and click **Find installed plugins**. Seeing Sounds is then under **Effects**: put it on a mixer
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

The plug-in is written to `target/bundled/Seeing Sounds.vst3` and
`target/bundled/Seeing Sounds.clap` (one build, two bundles). Copy them to your
VST3 and CLAP folders (macOS `~/Library/Audio/Plug-Ins/VST3` and `.../CLAP`,
Windows `C:\Program Files\Common Files\VST3` and `...\CLAP`, Linux `~/.vst3`
and `~/.clap`) and rescan in your DAW. Add `--no-default-features` for a
CLAP-only build.

Tests:

```bash
cargo test --release
```

To see the window outside a DAW, filled with sample readings (it's interactive:
lock the key, fix chords, select and scroll):

```bash
cargo run --example preview
```

`SS_PREVIEW_LOCK=11` starts with B major locked, `SS_PREVIEW_SELECT=9-12`
with bars selected, `SS_PREVIEW_PICK=6` with bar 6's chord picker open, and
`SS_PREVIEW_SIZE=760x640` at another size.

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
| CLAP | Default build. Passes `clap-validator`. |
| VST3 | Default build (the `vst3` feature). Passes Steinberg's VST 3 SDK validator. NIH-plug's VST3 bindings (`vst3-sys`) are GPLv3, which the plug-in's AGPLv3 allows combining with (section 13 of both); Steinberg's VST 3 SDK is MIT since 3.8. |
| AU (Logic) | Not yet. Needs an AU wrapper and an Apple Developer account for signing. |
| AAX (Pro Tools) | Not yet. Needs Avid's AAX SDK and a signing agreement with Avid. |

The plug-in is free software under the GNU AGPL v3 or later, like the rest of
Seeing Sounds (see `../LICENSE`).

Release builds for macOS and Windows also need code signing (and macOS
notarization) before other people can load them without warnings.
