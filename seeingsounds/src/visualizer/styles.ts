// INFINITY's visual styles, drawn from a report's measured spectrum instead of
// a live analyser. Where INFINITY remembers past frames or rolls dice, these
// read the past from the report and hash the time, so the same moment always
// draws the same picture.
import type { StyleId } from '../design/settings.ts';
import type { VisualSource } from '../engine/visualizerMath.ts';
import { mixRgb, rgba } from './color.ts';
import type { RGB } from './color.ts';
import type { FrameState } from './render.ts';

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface StyleColors {
  /** Bass, vocals, highs: left to right across the picture. */
  colors: [RGB, RGB, RGB];
  /** Hot tips and sparks. */
  hit: RGB;
  /** The haze behind everything. */
  base: RGB;
}

const decoded = new WeakMap<VisualSource, Uint8Array>();

function levels(report: VisualSource): Uint8Array {
  let bytes = decoded.get(report);
  if (!bytes) {
    const text = atob(report.spectrum.data);
    bytes = Uint8Array.from(text, (c) => c.charCodeAt(0));
    decoded.set(report, bytes);
  }
  return bytes;
}

/** Reads bar heights (0..1) at any time and any position from bass (0) to highs (1). */
function spectrumAt(report: VisualSource, t: number): (u: number) => number {
  const bytes = levels(report);
  const { bands } = report.spectrum;
  const pos = Math.max(0, Math.min(report.nf - 1, t * report.fps));
  const i = Math.floor(pos);
  const j = Math.min(report.nf - 1, i + 1);
  const at = (b: number) => (bytes[i * bands + b] + (bytes[j * bands + b] - bytes[i * bands + b]) * (pos - i)) / 255;
  return (u) => {
    const f = Math.max(0, Math.min(1, u)) * (bands - 1);
    const b = Math.min(bands - 2, Math.floor(f));
    return at(b) + (at(b + 1) - at(b)) * (f - b);
  };
}

/** Position 0..1 across the three palette colours. */
function across([a, b, c]: [RGB, RGB, RGB], u: number): RGB {
  return u < 0.5 ? mixRgb(a, b, u * 2) : mixRgb(b, c, u * 2 - 1);
}

/** A repeatable 0..1 value for a pair of whole numbers. */
function chance(a: number, b: number): number {
  let n = Math.imul(a + 1, 374761393) ^ Math.imul(b + 1, 668265263);
  n = Math.imul(n ^ (n >>> 13), 1274126177);
  return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
}

const SPARK_STEPS = 20; // chances per second for each bar to throw a spark
const SPARK_LIFE = 1.4;

/** Tall neon bars with hot tips, a reflection on the gloss and sparks off the tops. */
function neonBars(g: CanvasRenderingContext2D, { x, y, w, h }: Box, report: VisualSource, t: number, s: FrameState, c: StyleColors, unit: number) {
  const n = Math.round(Math.max(48, Math.min(120, (52 * w) / unit)));
  const gap = w / n;
  const base = y + h * 0.68;
  const tall = h * 0.66;
  const tip = Math.max(1.5, unit * 0.0045);
  const bar = spectrumAt(report, t);

  const haze = g.createRadialGradient(x + w / 2, base, 0, x + w / 2, base, w * 0.6);
  haze.addColorStop(0, rgba(c.base, 0.14 + 0.16 * s.glow));
  haze.addColorStop(1, rgba(c.base, 0));
  g.fillStyle = haze;
  g.fillRect(x, 0, w, y + h);

  for (let i = 0; i < n; i++) {
    const u = i / (n - 1);
    const bh = Math.max(tip, bar(u) * tall);
    const color = across(c.colors, u);
    const bx = x + i * gap + gap * 0.24;
    const bw = gap * 0.52;
    const body = g.createLinearGradient(0, base, 0, base - bh);
    body.addColorStop(0, rgba(color, 0.95));
    body.addColorStop(0.7, rgba(color, 0.62));
    body.addColorStop(1, rgba(color, 0.12));
    g.fillStyle = body;
    g.fillRect(bx, base - bh, bw, bh);
    g.fillStyle = rgba(color, 0.12);
    g.fillRect(bx - bw * 0.7, base - bh * 0.92, bw * 2.4, bh * 0.92);
    const mirror = g.createLinearGradient(0, base, 0, base + bh * 0.45);
    mirror.addColorStop(0, rgba(color, 0.36));
    mirror.addColorStop(1, rgba(color, 0));
    g.fillStyle = mirror;
    g.fillRect(bx, base + tip, bw, bh * 0.45);
    g.fillStyle = rgba(c.hit, 0.88);
    g.fillRect(bx, base - bh - tip, bw, tip);
  }

  // Sparks: each past step a bar was high, it may have thrown one that is still rising.
  const last = Math.floor(t * SPARK_STEPS);
  const first = Math.max(0, last - Math.floor(SPARK_LIFE * SPARK_STEPS));
  for (let q = first; q <= last; q++) {
    const born = q / SPARK_STEPS;
    const age = t - born;
    const then = spectrumAt(report, born);
    const hit = report.signals.hit[Math.min(report.nf - 1, Math.round(born * report.fps))] ?? 0;
    for (let i = 0; i < n; i++) {
      if (chance(i, q) > 0.05 + 0.3 * Math.min(1, hit)) continue;
      const v = then(i / (n - 1));
      if (v < 0.55) continue;
      const rise = age * (0.08 + 0.32 * chance(q, i)) * h;
      const size = tip * 1.1;
      g.fillStyle = rgba(mixRgb(across(c.colors, i / (n - 1)), c.hit, 0.25), 1 - age / SPARK_LIFE);
      g.fillRect(x + (i + 0.5) * gap - size / 2, base - v * tall - rise - size, size, size);
    }
  }

  g.fillStyle = rgba(across(c.colors, 0.5), 0.45 + 0.4 * Math.min(1, s.hit));
  g.fillRect(x, base, w, Math.max(1, unit * 0.0018));
}

/** A neon terrain: each row is the spectrum a moment ago, rolling towards the horizon. */
function landscape(g: CanvasRenderingContext2D, { x, y, w, h }: Box, report: VisualSource, t: number, s: FrameState, c: StyleColors, unit: number) {
  const rows = 42;
  const points = 72;
  const horizon = y + h * 0.34;
  const floor = y + h * 1.3; // the nearest rows roll out of sight under the song bar
  const cx = x + w / 2;

  const sun = unit * (0.085 + 0.04 * Math.min(1, s.bass)) * 3.2;
  const light = g.createRadialGradient(cx, horizon, 0, cx, horizon, sun);
  light.addColorStop(0, rgba(across(c.colors, 0.5), 0.95));
  light.addColorStop(0.3, rgba(across(c.colors, 0.3), 0.45 + 0.25 * Math.min(1, s.hit)));
  light.addColorStop(1, rgba(c.base, 0));
  g.fillStyle = light;
  g.beginPath();
  g.arc(cx, horizon, sun, Math.PI, 0);
  g.fill();
  g.fillStyle = rgba(across(c.colors, 0.5), 0.7);
  g.fillRect(x, horizon, w, Math.max(1, unit * 0.0018));

  // Rows sit a thirtieth of a second apart and roll smoothly between steps.
  const roll = (t * 30) % 1;
  for (let r = rows - 1; r >= 0; r--) {
    const then = t - (r + roll) / 30;
    const p = 1 / (1 + ((r + roll) / rows) * 6);
    const rowY = horizon + (floor - horizon) * p;
    const spread = w * (0.55 + 0.75 * p);
    const amp = h * 0.42 * p;
    const x0 = cx - spread / 2;
    const bar = then < 0 ? () => 0 : spectrumAt(report, then);
    const ridge = new Path2D();
    for (let i = 0; i < points; i++) {
      const u = i / (points - 1);
      ridge.lineTo(x0 + u * spread, rowY - bar(1 - Math.abs(u - 0.5) * 2) * amp);
    }
    // The ground under the ridge hides the rows behind it.
    const ground = new Path2D(ridge);
    ground.lineTo(x0 + spread, floor);
    ground.lineTo(x0, floor);
    g.globalCompositeOperation = 'source-over';
    g.fillStyle = 'rgba(1, 4, 9, 0.92)';
    g.fill(ground);
    const line = g.createLinearGradient(x0, 0, x0 + spread, 0);
    const alpha = 0.25 + 0.75 * p;
    c.colors.forEach((color, k) => line.addColorStop(k / 2, rgba(color, alpha)));
    g.strokeStyle = line;
    g.lineWidth = unit * (0.0012 + 0.0032 * p);
    g.stroke(ridge);
  }
}

/** A ring of spectrum spokes, mirrored left and right, slowly turning. */
function circle(g: CanvasRenderingContext2D, { x, y, w, h }: Box, report: VisualSource, t: number, s: FrameState, c: StyleColors) {
  const cx = x + w / 2;
  const cy = y + h * 0.52;
  const unit = Math.min(w, h);
  const r0 = unit * (0.21 + 0.03 * Math.min(1, s.bass));
  const reach = unit * 0.25;
  const spokes = 120;
  const bar = spectrumAt(report, t);

  const core = g.createRadialGradient(cx, cy, 0, cx, cy, r0 * 2.6);
  core.addColorStop(0, rgba(c.base, 0.3 + 0.35 * Math.min(1, s.hit)));
  core.addColorStop(1, rgba(c.base, 0));
  g.fillStyle = core;
  g.fillRect(x, 0, w, y + h);

  for (let i = 0; i < spokes; i++) {
    const u = i < spokes / 2 ? i / (spokes / 2) : (spokes - i) / (spokes / 2);
    const a = t * 0.08 + (i / spokes) * Math.PI * 2 - Math.PI / 2;
    const color = across(c.colors, u);
    const r1 = r0 + unit * 0.008;
    const r2 = r1 + unit * 0.006 + bar(u * 0.92) * reach;
    const cos = Math.cos(a);
    const sin = Math.sin(a);
    for (const [width, alpha] of [[0.012, 0.25], [0.0045, 0.95]]) {
      g.strokeStyle = rgba(color, alpha);
      g.lineWidth = unit * width;
      g.beginPath();
      g.moveTo(cx + cos * r1, cy + sin * r1);
      g.lineTo(cx + cos * r2, cy + sin * r2);
      g.stroke();
    }
    g.fillStyle = rgba(c.hit, 0.85);
    g.beginPath();
    g.arc(cx + cos * (r2 + unit * 0.008), cy + sin * (r2 + unit * 0.008), unit * 0.0028, 0, Math.PI * 2);
    g.fill();
  }
  g.strokeStyle = rgba(across(c.colors, 0), 0.9);
  g.lineWidth = unit * 0.004;
  g.beginPath();
  g.arc(cx, cy, r0, 0, Math.PI * 2);
  g.stroke();
}

const DRAW: Record<StyleId, typeof neonBars> = { 'neon-bars': neonBars, landscape, circle };

/** Draw a style into a box. `unit` is the stage's shorter side, which line widths follow. */
export function drawStyle(
  g: CanvasRenderingContext2D,
  style: StyleId,
  box: Box,
  report: VisualSource,
  t: number,
  s: FrameState,
  c: StyleColors,
  unit: number
) {
  g.save();
  g.beginPath();
  g.rect(box.x, 0, box.w, box.y + box.h);
  g.clip();
  g.globalCompositeOperation = 'lighter';
  DRAW[style](g, box, report, t, s, c, unit);
  g.restore();
}
