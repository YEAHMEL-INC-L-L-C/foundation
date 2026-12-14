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
  mainstream appeal, quick writing ideas (schemes, wordplay, timing, emphasis,
  conviction, enunciation: ideas, never lyrics), mix notes and next steps, and
  can be copied or saved as text next to the MIDI files.

  The tab opens with **Mel's note**, red on yellow like the web app's: his
  reminder ("Although these features are always available, Mel believes in
  pushing through any writer's block with pure creative focus."), what Seeing
  Sounds won't do (write your lyrics, or change your voice to sound like
  someone else), and a box to tick to agree to the updated
  [Terms of Service](https://app.yeahmel.com/terms/#creativity-and-ai) and
  [Privacy Policy](https://app.yeahmel.com/privacy/#ai-song-feedback).
  **Get detailed feedback** stays off, and earlier feedback stays hidden, until
  the box is ticked. The tick is saved on your computer only, in
  `ai-terms.json` in the Seeing Sounds settings folder
  (`%APPDATA%\Seeing Sounds` on Windows,
  `~/Library/Application Support/Seeing Sounds` on macOS,
  `~/.config/seeing-sounds` on Linux), and asked for again when the terms
  change. Unticking the box deletes it.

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
(the same plug-in; install either or both), the Sampler as
`Seeing Sounds Sampler.vst3` and `.clap` (see below), and an `INSTALL.txt` with
these steps.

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

The tempo and key code (`core/src/analysis.rs`, shared by both plug-ins) is a
port of `estimate_tempo`, `key_chroma` and `estimate_key` in `../math_engine.py`, with the same constants
and steps, so the plug-in, the web app and the server agree. Analysis runs on its
own thread; the audio thread only copies samples into a lock-free ring buffer. A
reading takes about 0.1 s of one CPU core.

## Seeing Sounds Sampler (beta)

A second plug-in in the same download: an **instrument** with 16 pads and
chromatic keys, for your own samples. Its code is in `sampler/`.

- **Load samples…** opens WAVs (16/24/32-bit, mono or stereo, any rate, up to
  10 minutes) onto the selected pad and the pads after it, one file per pad.
- **Chop on hits** cuts the selected pad's sample where the Seeing Sounds
  engine hears each hit, onto that pad and the ones after it. It uses the
  engine's onset envelope (the one tempo reads) and the engine's own onset rule
  (hits at least 250 ms apart, standing out by 0.75 standard deviations); pick
  125 or 60 ms for busy hats and sixteenths. Each cut is then moved to the
  sample, just before the transient, at a zero crossing. With more hits than
  pads it keeps the strongest. **Split** cuts into 2, 4, 8 or 16 equal parts.
- Every sample is **tagged** with its key (and how well it fits, as on the
  analyzer) and tempo; one-shots too short for a key get their strongest note.
  Tags are saved with the project and in packs.
- The waveform shows every pad's cut on the selected sample. Drag a numbered
  line to move a cut (the pad before follows); drag the line after the lit
  slice to move where it ends. Click a slice to select its pad.
- **Pads:** MIDI notes 36 to 51 play pads 1 to 16 (C3 to D#4 in FL Studio's
  piano roll, pad 1 bottom left). Each pad has one-shot, gate or loop play,
  an attack/decay/sustain/release envelope, gain, pan, tune, a low-pass filter
  with resonance, and reverse. A new hit on a pad cuts its last one off.
- **Keys:** with **Keys** on, every MIDI note plays the pad ticked "Keys play
  this pad" chromatically; MIDI 60 (C5 in FL Studio) is its own pitch. The
  keyboard at the bottom always plays the selected pad that way.
- **Macros:** eight knobs, which your DAW sees as **Macro 1** to **Macro 8**
  (automate them there), plus **Gain** and **Keys mode**. A new kit's first
  four are Darken (cutoff down 6 octaves), Drop (an octave down), Swell (slower
  attack) and Tail (longer decay and release). At zero a macro does nothing, so
  pad settings still work under it. In **Edit > Macros**, name each knob and
  choose what it moves: any pad setting on one pad or every pad, by how much.
- **Packs:** **Kit > Save pack** writes the samples the pads use, their cuts and
  settings, the macros and the look as one zip in `Music/Seeing Sounds/Packs`.
  **Kit > Open pack…** opens one, copying its files into
  `Music/Seeing Sounds/Packs/<pack name>/` so the project finds them later.
  Inside: `pack.json`, `samples/` and `art/`. Only plain file names inside
  those folders are unpacked, up to 1 GB.
- **Looks:** **Edit** turns the stage into a layout editor (drag pads and knobs;
  they snap to a grid), and **Edit > Look** has five built-in themes (Vice City,
  the default; Mark, the analyzer's black, red and pink; Paper; Tide; Ember),
  every color, background art (your own PNG), rounding, and pad and knob size.
  The layout is drawn on a fixed 640 x 360 stage scaled to the window, so a
  pack looks the same at any size. Saved with the project and in packs.

The project saves file paths, not audio: if a sample moves, the pad says it
can't find it.

### FL Studio

Rescan as above (**Options > Manage plugins > Find installed plugins**).
Seeing Sounds Sampler is under **Generators**: add it to the Channel rack,
open it, and **Load samples…**. Click a pad to hear it. Draw notes in the
piano roll on C3 to D#4 for the pads, or turn on **Keys** and play melodies
around C5. To chop a loop: load it onto pad 1, press **Chop on hits**, and the
slices land on pads 1, 2, 3 and on. The macro knobs show up in **Browse
parameters** and can be linked to a controller or automated.

To try the window outside a DAW (it can't play sound there):

```bash
cargo run --release -p seeing_sounds_sampler --example sampler_preview
```

`SS_PREVIEW_LOAD="loop.wav;kick.wav"` loads samples onto pads 1 and 2,
`SS_PREVIEW_CHOP=1` then chops pad 1 on its hits, `SS_PREVIEW_EDIT=look` or
`=macros` opens edit mode, and `SS_PREVIEW_THEME=Tide` picks a look. On Linux,
where there's no file dialog in the plug-in, the buttons ask for a typed path.

Not in this version: drag and drop onto pads, formats other than WAV, time
stretching, per-pad effects beyond the filter, choke groups, stem separation,
and sending bars from the analyzer to the Sampler.

## Build

You need Rust 1.80 or newer. On Linux, install the X11 and OpenGL headers first
(Debian/Ubuntu: `libx11-xcb-dev libxcb-dri2-0-dev libgl1-mesa-dev libxcursor-dev`).

```bash
cargo xtask bundle -p seeing_sounds_plugin -p seeing_sounds_sampler --release
```

The plug-ins are written to `target/bundled/Seeing Sounds.vst3` and
`target/bundled/Seeing Sounds.clap`, and `target/bundled/Seeing Sounds Sampler.vst3`
and `.clap` (one build, four bundles). Copy them to your
VST3 and CLAP folders (macOS `~/Library/Audio/Plug-Ins/VST3` and `.../CLAP`,
Windows `C:\Program Files\Common Files\VST3` and `...\CLAP`, Linux `~/.vst3`
and `~/.clap`) and rescan in your DAW. Add `--no-default-features` for a
CLAP-only build.

Tests (the analyzer, the shared engine in `core/`, and the Sampler):

```bash
cargo test --release --workspace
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
| CLAP | Default build. Both plug-ins pass `clap-validator`. |
| VST3 | Default build (the `vst3` feature). Both plug-ins pass Steinberg's VST 3 SDK validator. NIH-plug's VST3 bindings (`vst3-sys`) are GPLv3, which the plug-in's AGPLv3 allows combining with (section 13 of both); Steinberg's VST 3 SDK is MIT since 3.8. |
| AU (Logic) | Not yet. Needs an AU wrapper and an Apple Developer account for signing. |
| AAX (Pro Tools) | Not yet. Needs Avid's AAX SDK and a signing agreement with Avid. |

The plug-in is free software under the GNU AGPL v3 or later, like the rest of
Seeing Sounds (see `../LICENSE`).

Release builds for macOS and Windows also need code signing (and macOS
notarization) before other people can load them without warnings.
