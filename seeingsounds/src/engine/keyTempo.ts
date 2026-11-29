// Key and tempo measurements that need finer resolution than the engine's
// 50 ms frames. Mirrors key_chroma and estimate_tempo in math_engine.py; the
// parity tests compare the two engines on the same audio.
import { createRfftPlan, hanning, rfftMagnitude } from './fft.ts';
import type { RfftPlan } from './fft.ts';

// --- Key: tonal peaks from long windows, with 808 and harmonic overtones removed.
// A 50 ms frame can't tell semitones apart below ~170 Hz and counts noise as
// pitch, so key detection reads its own spectra: a ~0.3 s window for
// 180-4186 Hz and one 4x longer for the bass (27.5-180 Hz). Only spectral peaks
// count, and a peak that sits on an overtone of a lower note, and is weak enough
// to be one (an 808's 3rd and 5th harmonics, a piano's fifth), is dropped, so it
// can't pass for a chord tone.
const KEY_UP_LO = 180.0;
const KEY_UP_HI = 4186.0;
const KEY_BASS_LO = 27.5;
const KEY_PEAK_FLOOR = 0.05;
const KEY_HARM_TOL = 0.025;
const KEY_HARM_RATIO = 0.36;
export const KEY_BASS_WEIGHT = 0.5;
/** A note must recur within ~1/6 semitone in the next window. */
const KEY_HOLD_TOL = 0.01;
// Octave multiples (2, 4, 8) keep the note's pitch class, so only the others are checked.
const BASS_HARMS = [3, 5, 6];
const UP_OVER_BASS = [3, 5, 6, 7, 9, 10, 11, 12, 13, 14, 15];
const UP_SELF = [3, 5, 6, 7];

type Peak = [freq: number, mag: number];

function spectrum(x: ArrayLike<number>, center: number, plan: RfftPlan, w: Float64Array, buf: Float64Array): Float64Array {
  const L = buf.length;
  const a = center - Math.floor(L / 2);
  for (let j = 0; j < L; j++) {
    const i = a + j;
    buf[j] = i >= 0 && i < x.length ? x[i] * w[j] : 0;
  }
  return rfftMagnitude(buf, plan);
}

function peaks(m: Float64Array, df: number, fmin: number, fmax: number): Peak[] {
  const k0 = Math.max(1, Math.ceil(fmin / df));
  const k1 = Math.min(m.length - 2, Math.floor(fmax / df));
  if (k1 < k0) return [];
  let max = -Infinity;
  for (let k = k0; k <= k1; k++) if (m[k] > max) max = m[k];
  const thr = max * KEY_PEAK_FLOOR;
  const out: Peak[] = [];
  for (let k = k0; k <= k1; k++) {
    const A = m[k - 1];
    const B = m[k];
    const C = m[k + 1];
    if (!(B > A && B >= C && B > thr)) continue;
    const den = A - 2 * B + C;
    const d = den !== 0 ? (0.5 * (A - C)) / den : 0;
    out.push([(k + d) * df, B]);
  }
  return out;
}

function isOvertone(f: number, mg: number, base: Peak[], harms: number[]): boolean {
  for (const [g, gm] of base) {
    if (mg > KEY_HARM_RATIO * gm) continue; // too strong to be an overtone of g
    for (const h of harms) if (Math.abs(f / (h * g) - 1) < KEY_HARM_TOL) return true;
  }
  return false;
}

function fundamentals(pk: Peak[], base: Peak[], baseHarms: number[], selfHarms: number[]): Peak[] {
  const kept: Peak[] = [];
  for (const p of pk) {
    if (isOvertone(p[0], p[1], base, baseHarms) || isOvertone(p[0], p[1], kept, selfHarms)) continue;
    kept.push(p);
  }
  return kept;
}

/** Peaks that were also there in the previous window: notes hold, while hat
 * and snare noise puts its peaks somewhere new each time. */
function sustained(pk: Peak[], prev: Peak[]): Peak[] {
  if (prev.length === 0) return [];
  return pk.filter(([f]) => {
    let best = Infinity;
    for (const [g] of prev) best = Math.min(best, Math.abs(g / f - 1));
    return best < KEY_HOLD_TOL;
  });
}

function pitchClasses(pk: Peak[]): Float64Array {
  const fc = new Float64Array(12);
  for (const [f, mg] of pk) {
    const midi = Math.round(69 + 12 * Math.log2(f / 440));
    fc[((midi % 12) + 12) % 12] += mg;
  }
  return fc;
}

/** Per-frame chroma for key detection (see above); sums to the track chroma. */
export function keyChroma(x: ArrayLike<number>, sr: number, hop: number, win: number, nframes: number): Float64Array[] {
  const Lu = 1 << Math.ceil(Math.log2(sr * 0.3));
  const Lb = 4 * Lu;
  const pu = createRfftPlan(Lu);
  const pb = createRfftPlan(Lb);
  const wu = hanning(Lu);
  const wb = hanning(Lb);
  const bu = new Float64Array(Lu);
  const bb = new Float64Array(Lb);
  const su = Math.max(1, Math.floor(Math.floor(Lu / 2) / hop));
  const sb = 4 * su;
  const ups: Float64Array[] = [];
  const bss: Float64Array[] = [];
  let bpk: Peak[] = [];
  let prev: Peak[] = [];
  for (let i = 0; i < nframes; i += su) {
    const c = i * hop + Math.floor(win / 2);
    if (i % sb === 0) {
      bpk = fundamentals(peaks(spectrum(x, c, pb, wb, bb), sr / Lb, KEY_BASS_LO, KEY_UP_LO), [], [], BASS_HARMS);
      bss.push(pitchClasses(bpk));
    } else bss.push(new Float64Array(12));
    const base: Peak[] = bpk.map(([f, g]) => [f, (g * Lu) / Lb]);
    const pk = fundamentals(peaks(spectrum(x, c, pu, wu, bu), sr / Lu, KEY_UP_LO, KEY_UP_HI), base, UP_OVER_BASS, UP_SELF);
    ups.push(pitchClasses(sustained(pk, prev)));
    prev = pk;
  }
  let tu = 0;
  let tb = 0;
  for (const u of ups) for (let p = 0; p < 12; p++) tu += u[p];
  for (const b of bss) for (let p = 0; p < 12; p++) tb += b[p];
  const blocks = ups.map((u, j) => {
    const fc = new Float64Array(12);
    for (let p = 0; p < 12; p++) fc[p] = u[p] / (tu + 1e-12) + (KEY_BASS_WEIGHT * bss[j][p]) / (tb + 1e-12);
    return fc;
  });
  const out: Float64Array[] = [];
  for (let i = 0; i < nframes; i++) out.push(blocks[Math.floor(i / su)]);
  return out;
}

// --- Tempo: a fine (~12 ms) onset envelope scanned in the frequency domain.
// Beat periods measured in 50 ms frames can only land on 1200/k BPM; here the
// envelope's strength at each candidate tempo (and its 2x and 4x subdivisions)
// is measured directly, on a 0.05 BPM grid with a parabolic refinement.
const TEMPO_LO = 65.0;
const TEMPO_HI = 180.0;
const TEMPO_STEP = 0.05;
const TEMPO_CENTER = 100.0;

export function onsetEnvelope(x: ArrayLike<number>, sr: number): { env: Float64Array; hopSec: number } {
  const th = 1 << Math.round(Math.log2(sr * 0.01));
  const n2 = 2 * th;
  const plan = createRfftPlan(n2);
  const w = hanning(n2);
  const buf = new Float64Array(n2);
  const raw: number[] = [];
  let prev: Float64Array | null = null;
  for (let s = 0; s + n2 <= x.length; s += th) {
    for (let j = 0; j < n2; j++) buf[j] = x[s + j] * w[j];
    const mag = rfftMagnitude(buf, plan);
    const m = new Float64Array(mag.length);
    for (let k = 0; k < mag.length; k++) m[k] = Math.log1p(100 * mag[k]);
    let flux = 0;
    if (prev) for (let k = 0; k < m.length; k++) flux += Math.max(0, m[k] - prev[k]);
    raw.push(flux);
    prev = m;
  }
  const hopSec = th / sr;
  const n = raw.length;
  const r = Math.max(1, Math.round(0.5 / hopSec));
  const cs = new Float64Array(n + 1);
  for (let i = 0; i < n; i++) cs[i + 1] = cs[i] + raw[i];
  const env = new Float64Array(n);
  for (let i = 0; i < n; i++) {
    const lo = Math.max(0, i - r);
    const hi = Math.min(n, i + r + 1);
    env[i] = Math.max(0, raw[i] - (cs[hi] - cs[lo]) / (hi - lo));
  }
  return { env, hopSec };
}

/** Strength of the envelope at one frequency (Hz): |sum e[n] exp(-2 pi i f n hs)|. */
function strengthAt(env: Float64Array, hopSec: number, f: number): number {
  const theta = -2 * Math.PI * f * hopSec;
  const wr = Math.cos(theta);
  const wi = Math.sin(theta);
  let zr = 1;
  let zi = 0;
  let re = 0;
  let im = 0;
  for (let n = 0; n < env.length; n++) {
    const e = env[n];
    re += e * zr;
    im += e * zi;
    const t = zr * wr - zi * wi;
    zi = zr * wi + zi * wr;
    zr = t;
  }
  return Math.hypot(re, im);
}

export function estimateTempo(x: ArrayLike<number>, sr: number): number {
  const { env, hopSec } = onsetEnvelope(x, sr);
  if (env.length < 8 || !env.some((v) => v > 0)) return 0;
  const count = Math.round((TEMPO_HI - TEMPO_LO) / TEMPO_STEP) + 1;
  const sc = new Float64Array(count);
  const weighted = new Float64Array(count);
  for (let k = 0; k < count; k++) {
    const bpm = TEMPO_LO + TEMPO_STEP * k;
    let s = 0;
    for (const m of [1, 2, 4]) s += strengthAt(env, hopSec, (bpm * m) / 60);
    const l = Math.log2(bpm / TEMPO_CENTER);
    sc[k] = s;
    weighted[k] = s * Math.exp(-0.5 * l * l);
  }
  // The preference toward TEMPO_CENTER picks the peak; the refinement uses the
  // raw strengths, so the preference doesn't drag the reading toward it.
  let k = 0;
  for (let i = 1; i < count; i++) if (weighted[i] > weighted[k]) k = i;
  let bpm = TEMPO_LO + TEMPO_STEP * k;
  if (k > 0 && k < count - 1) {
    const A = sc[k - 1];
    const B = sc[k];
    const C = sc[k + 1];
    const den = A - 2 * B + C;
    if (den !== 0) bpm += (TEMPO_STEP * 0.5 * (A - C)) / den;
  }
  return Math.round((bpm + Number.EPSILON) * 100) / 100;
}
