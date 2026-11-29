// Three demo grooves for the presets on the landing page. Each is generated
// in code (no samples, no recordings), deterministic, and analyzed by the
// same engine as an uploaded track, so the numbers shown are measured, not
// typed in.

export type PresetId = 'pulse-grid' | 'glass-drift' | 'signal-bloom';

export interface PresetSpec {
  id: PresetId;
  name: string;
  /** What it was made at; the analysis then measures it independently. */
  madeAt: string;
  blurb: string;
  bpm: number;
  bars: number;
  /** Chord per bar as MIDI notes, root first. */
  progression: number[][];
  /** 16-step patterns per bar. */
  kick: string;
  snare: string;
  hat: string;
  /** Arpeggio steps per bar (1 = play next chord tone), or '' for none. */
  arp: string;
  pad: number;
  bass: number;
  arpGain: number;
  arpTimbre: Timbre;
  seed: number;
}

// Timbres use only octave overtones, so every note adds only its own pitch
// class to the chroma and the key reads cleanly.
type Timbre = 'pluck' | 'sine' | 'organ' | 'glass';

export const PRESETS: PresetSpec[] = [
  {
    id: 'pulse-grid',
    name: 'Pulse Grid',
    madeAt: '100 BPM, A minor',
    blurb: 'Hard kick and snare over a tight bass line, with plucked chords on the off-beats.',
    bpm: 100,
    bars: 8,
    progression: [
      [45, 57, 60, 64],
      [45, 57, 60, 64],
      [41, 57, 60, 65],
      [43, 55, 59, 62],
      [45, 57, 60, 64],
      [38, 57, 62, 65],
      [40, 55, 59, 64],
      [45, 57, 60, 64],
    ],
    kick: 'x-------x-------',
    snare: '----x-------x---',
    hat: 'x-x-x-x-x-x-x-x-',
    arp: '--x---x---x---x-',
    pad: 0.06,
    bass: 0.3,
    arpGain: 0.12,
    arpTimbre: 'pluck',
    seed: 11,
  },
  {
    id: 'glass-drift',
    name: 'Glass Drift',
    madeAt: '75 BPM, D major',
    blurb: 'Slow, warm chord swells and a bell melody, with a soft kick and no snare.',
    bpm: 75,
    bars: 8,
    progression: [
      [50, 62, 66, 69],
      [43, 59, 62, 67],
      [45, 61, 64, 69],
      [50, 62, 66, 69],
      [50, 62, 66, 69],
      [43, 59, 62, 67],
      [45, 61, 64, 69],
      [50, 62, 66, 74],
    ],
    kick: 'x---x---x---x---',
    snare: '----------------',
    // Hats on the beat: off-beat eighths would make the groove read as 150.
    hat: 'x---x---x---x---',
    arp: 'x---x---x---x---',
    pad: 0.14,
    bass: 0.22,
    arpGain: 0.12,
    arpTimbre: 'glass',
    seed: 23,
  },
  {
    id: 'signal-bloom',
    name: 'Signal Bloom',
    madeAt: '120 BPM, E minor',
    blurb: 'Four-on-the-floor kick, claps and open hats driving a fast, bright arpeggio.',
    bpm: 120,
    bars: 8,
    progression: [
      [40, 64, 67, 71],
      [40, 64, 67, 71],
      [36, 64, 67, 72],
      [38, 62, 66, 69],
      [40, 64, 67, 71],
      [45, 64, 69, 72],
      [38, 62, 66, 69],
      [40, 64, 67, 71],
    ],
    kick: 'x---x---x---x---',
    snare: '----x-------x---',
    hat: '--x---x---x---x-',
    arp: 'xxxxxxxxxxxxxxxx',
    pad: 0.12,
    bass: 0.1,
    arpGain: 0.08,
    arpTimbre: 'organ',
    seed: 37,
  },
];

const midiHz = (m: number) => 440 * Math.pow(2, (m - 69) / 12);

function wave(timbre: Timbre, phase: number): number {
  const s = (k: number) => Math.sin(phase * k);
  switch (timbre) {
    case 'sine':
      return s(1);
    case 'organ':
      return s(1) + 0.5 * s(2) + 0.25 * s(4);
    case 'glass':
      return s(1) + 0.3 * s(2) + 0.18 * s(4) + 0.08 * s(8);
    case 'pluck':
    default:
      return s(1) + 0.6 * s(2) + 0.3 * s(4);
  }
}

/** Render a preset to mono samples at `sr`. */
export function renderPreset(spec: PresetSpec, sr = 22050): { mono: Float32Array; sr: number } {
  const stepSec = 60 / spec.bpm / 4;
  const barSec = stepSec * 16;
  const dur = barSec * spec.bars;
  const n = Math.floor(dur * sr);
  const out = new Float32Array(n);
  let seed = spec.seed;
  const rand = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return (seed / 0xffffffff) * 2 - 1;
  };

  const addEvent = (t0: number, len: number, fn: (lt: number) => number) => {
    const i0 = Math.floor(t0 * sr);
    const i1 = Math.min(n, Math.floor((t0 + len) * sr));
    for (let i = Math.max(0, i0); i < i1; i++) out[i] += fn(i / sr - t0);
  };
  const note = (t0: number, len: number, hz: number, gain: number, timbre: Timbre, attack: number, decay: number) =>
    addEvent(t0, len, (lt) => {
      const env = Math.min(1, lt / attack) * Math.exp(-lt / decay);
      return gain * env * wave(timbre, 2 * Math.PI * hz * lt);
    });

  for (let bar = 0; bar < spec.bars; bar++) {
    const chord = spec.progression[bar % spec.progression.length];
    const tb = bar * barSec;

    // Pad: the chord held for the bar, swelling in.
    if (spec.pad > 0) {
      for (const m of chord.slice(1)) note(tb, barSec, midiHz(m), spec.pad / 3, 'sine', barSec * 0.25, barSec * 1.5);
    }
    // Bass: root on the beats where the kick lands, and on beat 1.
    for (let st = 0; st < 16; st++) {
      const t = tb + st * stepSec;
      if (spec.kick[st] === 'x') {
        addEvent(t, 0.35, (lt) => {
          // A sub thump kept under 55 Hz (below the key detector's range) plus a
          // short noise click for the attack, so the kick adds no pitch class.
          // (The engine's 10 Hz bin spacing also smears very low energy into
          // nearby bins, so the thump is kept deep and short.)
          const f = 32 + 10 * Math.exp(-lt * 45);
          const click = lt < 0.012 ? rand() * 0.5 * (1 - lt / 0.012) : 0;
          return 0.9 * Math.exp(-lt * 20) * Math.sin(2 * Math.PI * f * lt) + click;
        });
        note(t, stepSec * 3.5, midiHz(chord[0]), spec.bass, 'organ', 0.004, stepSec * 2.2);
      }
      if (spec.snare[st] === 'x') {
        // Noise only: a pitched snare body would add its own note to the key.
        addEvent(t, 0.25, (lt) => Math.exp(-lt * 20) * rand() * 0.55);
      }
      if (spec.hat[st] === 'x') {
        const open = spec.id === 'signal-bloom';
        addEvent(t, open ? 0.12 : 0.06, (lt) => Math.exp(-lt * (open ? 32 : 70)) * rand() * (open ? 0.09 : 0.14));
      }
    }
    // Arpeggio or chord plucks.
    if (spec.arp) {
      let k = 0;
      for (let st = 0; st < 16; st++) {
        if (spec.arp[st] !== 'x') continue;
        const t = tb + st * stepSec;
        const tones = chord.slice(1);
        const m = spec.id === 'pulse-grid' ? null : tones[k % tones.length] + (spec.id === 'glass-drift' ? 12 : 0);
        if (m === null) for (const c of tones) note(t, stepSec * 2, midiHz(c), spec.arpGain / 2, spec.arpTimbre, 0.003, stepSec * 0.8);
        else note(t, stepSec * (spec.id === 'glass-drift' ? 6 : 1.6), midiHz(m), spec.arpGain, spec.arpTimbre, 0.004, stepSec * (spec.id === 'glass-drift' ? 3 : 0.9));
        k++;
      }
    }
  }

  // Gentle limiting to a safe peak.
  let peak = 0;
  for (let i = 0; i < n; i++) peak = Math.max(peak, Math.abs(out[i]));
  const g = peak > 0 ? 0.9 / peak : 1;
  for (let i = 0; i < n; i++) out[i] = Math.tanh(out[i] * g * 1.1) / Math.tanh(1.1);
  return { mono: out, sr };
}
