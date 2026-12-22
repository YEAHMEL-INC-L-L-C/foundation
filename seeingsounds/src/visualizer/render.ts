// Draws one moment of the Seeing Sounds visualizer onto a 2D canvas, laid out
// like INFINITY, the visual room of the desktop app: a gloss-black stage, the
// spectrum in neon, the title top left, the logo top right and the song along
// the bottom. Used both by the live view and by video export, so exports look
// exactly like what plays on screen. Everything here is deterministic: the
// same report and time always draw the same picture.
import type { VisualSource } from '../engine/visualizerMath.ts';
import { ARTIST_FAMILY, canvasFont, DEFAULT_DESIGN, fontChoice, paletteRgb } from '../design/settings.ts';
import type { DesignSettings, FontChoice } from '../design/settings.ts';
import { mixRgb, readable, rgba } from './color.ts';
import type { RGB } from './color.ts';
import { drawLogo } from './neonLogo.ts';
import { scratch } from './scratch.ts';
import { drawStyle } from './styles.ts';
import type { Box } from './styles.ts';

export const STAGE_BLACK = '#010409';
const UI_FONT = '"Archivo Variable", ui-sans-serif, system-ui, sans-serif';
const MONO_FONT = 'ui-monospace, Menlo, Consolas, monospace';

export interface DrawOptions {
  /** Song title; the file name is used when the design leaves it empty. */
  fileName?: string;
  mark?: HTMLImageElement | null;
  design?: DesignSettings;
  /** Canvas pixels per CSS pixel, so small live views keep readable text. */
  scale?: number;
  /** Live view: leave room in the song bar for the play button. */
  controls?: boolean;
  /** Live view: show the measured levels under the logo, as INFINITY does. */
  readout?: boolean;
}

export interface FrameState {
  /** Band levels, 0..1.3. */
  bass: number;
  hit: number;
  vox: number;
  high: number;
  /** Overall energy, 0..1. */
  glow: number;
  /** The colour of whichever band is loudest now. */
  color: RGB;
}

/** The measured state at time t (seconds), interpolated between the report's frames. */
export function frameAt(report: VisualSource, t: number, design: DesignSettings = DEFAULT_DESIGN): FrameState {
  const { signals, nf, fps } = report;
  const pos = Math.max(0, Math.min(nf - 1, t * fps));
  const i = Math.floor(pos);
  const j = Math.min(nf - 1, i + 1);
  const mix = (values: number[]) => (values[i] ?? 0) + ((values[j] ?? 0) - (values[i] ?? 0)) * (pos - i);
  const bass = mix(signals.bass);
  const hit = mix(signals.hit);
  const vox = mix(signals.vox);
  const high = mix(signals.high);
  const p = paletteRgb(design);
  // Raised to a power so the loudest band sets the colour; an even mix is grey.
  const weights: [RGB, number][] = [
    [p.red, 0.02 + bass ** 4],
    [p.pink, vox ** 4],
    [p.teal, high ** 4],
  ];
  const total = weights.reduce((acc, [, wgt]) => acc + wgt, 0);
  const color = [0, 1, 2].map((k) => weights.reduce((acc, [c, wgt]) => acc + c[k] * wgt, 0) / total) as RGB;
  return { bass, hit, vox, high, glow: Math.min(1, mix(signals.energy) / 1.3), color };
}

const clock = (t: number) => `${Math.floor(t / 60)}:${(t % 60).toFixed(1).padStart(4, '0')}`;

export interface StageLayout {
  pad: number;
  /** Title size, before the font's own scale. */
  title: number;
  /** Top of the title and logo row. */
  top: number;
  bar: Box;
  button: { cx: number; cy: number; size: number };
  time: { x: number; size: number };
  scrub: Box;
}

/** Where things sit on a w x h stage. The live view places its controls with it too. */
export function stageLayout(w: number, h: number, duration: number, scale = 1, controls = false): StageLayout {
  const m = Math.min(w, h);
  const pad = Math.max(12 * scale, m * 0.036);
  // Vertical videos keep clear of the buttons and captions apps lay over them.
  const tall = h / w > 1.5;
  const barH = Math.max(42 * scale, m * 0.074);
  const bar = { x: pad, y: h - barH - (tall ? h * 0.16 : pad), w: w - pad * 2, h: barH };
  const gap = barH * 0.22;
  const size = barH * 0.72;
  const button = { cx: bar.x + gap * 0.8 + size / 2, cy: bar.y + barH / 2, size };
  const timeSize = Math.max(11 * scale, barH * 0.29);
  const timeX = controls ? button.cx + size / 2 + gap : bar.x + gap * 1.4;
  const timeW = `${clock(duration)} / ${clock(duration)}`.length * timeSize * 0.62;
  const scrubX = timeX + timeW + gap;
  return {
    pad,
    title: Math.max(20 * scale, m * 0.062),
    top: tall ? h * 0.1 : pad,
    bar,
    button,
    time: { x: timeX, size: timeSize },
    scrub: { x: scrubX, y: bar.y + barH * 0.16, w: bar.x + bar.w - gap - scrubX, h: barH * 0.68 },
  };
}

/** ctx.roundRect, which iOS 15 lacks. */
function roundedRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

/** Set the largest font that fits the text in maxW, and return the text (shortened if it must be). */
function fitText(ctx: CanvasRenderingContext2D, text: string, font: (px: number) => string, px: number, maxW: number): string {
  ctx.font = font(px);
  const wide = ctx.measureText(text).width;
  if (wide <= maxW) return text;
  ctx.font = font(Math.max(px * 0.62, (px * maxW) / wide));
  if (ctx.measureText(text).width <= maxW) return text;
  let cut = text;
  while (cut.length > 1 && ctx.measureText(`${cut}…`).width > maxW) cut = cut.slice(0, -1);
  return `${cut.trimEnd()}…`;
}

/** INFINITY's lettering: the palette running across the word, with a neon glow. */
function neonText(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, px: number, colors: [RGB, RGB, RGB], glow: number) {
  const width = ctx.measureText(text).width;
  const left = ctx.textAlign === 'center' ? x - width / 2 : x;
  const fill = ctx.createLinearGradient(left, 0, left + width, 0);
  [0, 0.45, 1].forEach((stop, k) => fill.addColorStop(stop, rgba(readable(colors[k]), 1)));
  ctx.save();
  ctx.fillStyle = fill;
  ctx.shadowColor = rgba(colors[0], 0.45 + 0.4 * glow);
  ctx.shadowBlur = px * 0.36;
  ctx.fillText(text, x, y);
  ctx.restore();
}

const BLOOM_SHRINK = 12;

/** Neon glow: a small, smoothed copy of the picture so far, added back over it. */
function bloom(ctx: CanvasRenderingContext2D, w: number, h: number, strength: number) {
  const bw = Math.max(2, Math.round(w / BLOOM_SHRINK));
  const bh = Math.max(2, Math.round(h / BLOOM_SHRINK));
  const half = scratch('bloom-half', bw * 3, bh * 3);
  half.ctx.drawImage(ctx.canvas, 0, 0, bw * 3, bh * 3);
  const small = scratch('bloom', bw, bh);
  small.ctx.drawImage(half.canvas as CanvasImageSource, 0, 0, bw, bh);
  ctx.save();
  ctx.globalCompositeOperation = 'lighter';
  ctx.globalAlpha = strength;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(small.canvas as CanvasImageSource, 0, 0, w, h);
  ctx.restore();
}

/** The light across the top of INFINITY's gloss-black glass. */
function gloss(ctx: CanvasRenderingContext2D, w: number, h: number) {
  const shine = ctx.createLinearGradient(0, 0, 0, h * 0.45);
  shine.addColorStop(0, 'rgba(255, 255, 255, 0.07)');
  shine.addColorStop(0.62, 'rgba(255, 255, 255, 0.015)');
  shine.addColorStop(1, 'rgba(255, 255, 255, 0)');
  ctx.fillStyle = shine;
  ctx.fillRect(0, 0, w, h * 0.45);
}

const SHAPE_POINTS = 180;
const shapes = new WeakMap<VisualSource, number[]>();

/** The song's energy from start to end, 0..1, for the song bar. */
function songShape(report: VisualSource): number[] {
  let shape = shapes.get(report);
  if (!shape) {
    const { energy } = report.signals;
    shape = Array.from({ length: SHAPE_POINTS }, (_, p) => {
      const from = Math.floor((p / SHAPE_POINTS) * energy.length);
      const part = energy.slice(from, Math.max(from + 1, Math.floor(((p + 1) / SHAPE_POINTS) * energy.length)));
      return Math.min(1, part.reduce((sum, v) => sum + v, 0) / part.length / 1.3);
    });
    shapes.set(report, shape);
  }
  return shape;
}

/** The song along the bottom: time, its shape in the palette up to now, and the playhead. */
function songBar(ctx: CanvasRenderingContext2D, at: StageLayout, report: VisualSource, t: number, colors: [RGB, RGB, RGB]) {
  const { bar, scrub, time } = at;
  const duration = report.nf / report.fps;
  const now = Math.max(0, Math.min(duration, t));

  roundedRect(ctx, bar.x, bar.y, bar.w, bar.h, bar.h * 0.27);
  ctx.fillStyle = 'rgba(1, 4, 9, 0.62)';
  ctx.fill();
  ctx.strokeStyle = 'rgba(255, 255, 255, 0.12)';
  ctx.lineWidth = Math.max(1, bar.h * 0.02);
  ctx.stroke();

  ctx.font = `400 ${time.size}px ${MONO_FONT}`;
  ctx.textAlign = 'left';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = rgba(readable(colors[2]), 1);
  ctx.fillText(`${clock(now)} / ${clock(duration)}`, time.x, bar.y + bar.h / 2);

  const shape = songShape(report);
  const mid = scrub.y + scrub.h / 2;
  const reach = (v: number) => (scrub.h / 2) * (0.06 + 0.9 * v);
  const x = (p: number) => scrub.x + (p / (shape.length - 1)) * scrub.w;
  ctx.beginPath();
  shape.forEach((v, p) => (p ? ctx.lineTo(x(p), mid - reach(v)) : ctx.moveTo(x(p), mid - reach(v))));
  for (let p = shape.length - 1; p >= 0; p--) ctx.lineTo(x(p), mid + reach(shape[p]));
  ctx.closePath();
  ctx.fillStyle = 'rgba(203, 187, 224, 0.26)';
  ctx.fill();

  const head = scrub.x + scrub.w * (now / duration);
  const played = ctx.createLinearGradient(scrub.x, 0, scrub.x + scrub.w, 0);
  colors.forEach((c, k) => played.addColorStop(k / 2, rgba(c, 1)));
  ctx.save();
  ctx.clip();
  ctx.fillStyle = played;
  ctx.fillRect(scrub.x, scrub.y, head - scrub.x, scrub.h);
  ctx.restore();
  const line = Math.max(1.5, bar.h * 0.035);
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(head - line / 2, scrub.y, line, scrub.h);
}

/** INFINITY's readout: the numbers driving the picture right now. */
function readoutPanel(ctx: CanvasRenderingContext2D, right: number, top: number, px: number, s: FrameState) {
  const level = (v: number) => Math.min(1, v / 1.3).toFixed(2);
  const lines = [`low   ${level(s.bass)}`, `mid   ${level(s.vox)}`, `high  ${level(s.high)}`, `beat  ${s.hit > 0.7 ? '●' : '○'}`];
  const w = px * 0.62 * 10 + px * 1.6;
  const h = px * 1.45 * lines.length + px;
  roundedRect(ctx, right - w, top, w, h, px * 0.6);
  ctx.fillStyle = 'rgba(1, 4, 9, 0.65)';
  ctx.fill();
  ctx.strokeStyle = 'rgba(0, 229, 255, 0.18)';
  ctx.lineWidth = Math.max(1, px * 0.08);
  ctx.stroke();
  ctx.font = `400 ${px}px ${MONO_FONT}`;
  ctx.textAlign = 'left';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = '#b9a8d6';
  lines.forEach((text, k) => ctx.fillText(text, right - w + px * 0.8, top + px * 0.5 + px * 1.45 * (k + 0.5)));
}

/** Draw the visualizer at time t. Canvas size is w x h in pixels. */
export function drawVisual(ctx: CanvasRenderingContext2D, w: number, h: number, report: VisualSource, t: number, opts: DrawOptions = {}) {
  const design = opts.design ?? DEFAULT_DESIGN;
  const scale = opts.scale ?? 1;
  const palette = paletteRgb(design);
  const colors: [RGB, RGB, RGB] = [palette.red, palette.pink, palette.teal];
  const s = frameAt(report, t, design);
  const at = stageLayout(w, h, report.nf / report.fps, scale, opts.controls);

  ctx.globalCompositeOperation = 'source-over';
  ctx.fillStyle = STAGE_BLACK;
  ctx.fillRect(0, 0, w, h);

  // The picture fills the stage between the title row and the song bar.
  const logoSize = at.title * 1.75;
  const vizTop = at.top + logoSize + at.pad * 0.5;
  const box = { x: 0, y: vizTop, w, h: at.bar.y - vizTop };
  drawStyle(ctx, design.style, box, report, t, s, { colors, hit: palette.yellow, base: palette.green }, Math.min(w, h));
  bloom(ctx, w, h, 0.28 + 0.22 * s.glow);
  gloss(ctx, w, h);

  // The logo top right, with its name beside it where there is room.
  const right = w - at.pad;
  const rowY = at.top + logoSize / 2;
  drawLogo(ctx, opts.mark ?? null, right - logoSize / 2, rowY, logoSize, t, { tint: s.color, energy: s.glow });
  const small = Math.max(11 * scale, at.title * 0.42);
  let textRight = right - logoSize - at.pad;
  if (w / scale > 460) {
    ctx.font = `600 ${small}px ${UI_FONT}`;
    ctx.textAlign = 'right';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = 'rgba(255, 240, 251, 0.72)';
    ctx.fillText('Seeing Sounds', right - logoSize - small * 0.5, rowY);
    textRight -= ctx.measureText('Seeing Sounds').width + small;
  }
  if (opts.readout && h / scale > 340) readoutPanel(ctx, right, at.top + logoSize + at.pad * 0.6, Math.max(11 * scale, small * 0.8), s);

  // The title in neon, then the artist in italics: beside it, or under it when tight.
  const title = (design.title.trim() || (opts.fileName ?? '').replace(/\.[^.]+$/, '')).trim();
  const artist = design.artist.trim();
  const font: FontChoice = fontChoice(design.font);
  const artistFont = `italic 400 ${Math.max(13 * scale, at.title * 0.62)}px ${ARTIST_FAMILY}`;
  const room = textRight - at.pad;
  const baseline = rowY + at.title * 0.36;
  let artistX = at.pad;
  let artistY = baseline;
  ctx.textAlign = 'left';
  ctx.textBaseline = 'alphabetic';
  if (title) {
    const shown = fitText(ctx, title, (px) => canvasFont(font, px), at.title, room);
    const titleW = ctx.measureText(shown).width;
    neonText(ctx, shown, at.pad, baseline, at.title, colors, s.glow);
    ctx.font = artistFont;
    if (titleW + at.title * 0.6 + ctx.measureText(artist).width <= room) artistX += titleW + at.title * 0.6;
    else artistY += at.title * 0.95;
  }
  if (artist) {
    ctx.font = artistFont;
    ctx.fillStyle = 'rgba(232, 222, 250, 0.9)';
    ctx.fillText(artist, artistX, artistY, room);
  }

  songBar(ctx, at, report, t, colors);
}

/** Outro card. p runs 0..1 over the card's duration. */
export function drawOutro(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  p: number,
  mark: HTMLImageElement | null,
  design: DesignSettings = DEFAULT_DESIGN
) {
  const m = Math.min(w, h);
  const palette = paletteRgb(design);
  const colors: [RGB, RGB, RGB] = [palette.red, palette.pink, palette.teal];
  ctx.globalCompositeOperation = 'source-over';
  ctx.fillStyle = STAGE_BLACK;
  ctx.fillRect(0, 0, w, h);
  ctx.globalAlpha = Math.min(1, p / 0.25);

  // Light from INFINITY's room: base colour top left, bass bottom right, highs top right.
  const corners: [RGB, number, number][] = [
    [palette.green, 0.12, 0],
    [palette.red, 0.92, 1],
    [palette.teal, 1, 0.08],
  ];
  for (const [color, x, y] of corners) {
    const light = ctx.createRadialGradient(w * x, h * y, 0, w * x, h * y, Math.max(w, h) * 0.55);
    light.addColorStop(0, rgba(color, 0.24));
    light.addColorStop(1, rgba(color, 0));
    ctx.fillStyle = light;
    ctx.fillRect(0, 0, w, h);
  }

  // The logo over its reflection; its light drifts through the palette.
  const size = m * 0.36;
  const top = h / 2 - size * 0.92;
  const f = Math.min(1.999, p * 2);
  const tint = mixRgb(colors[Math.floor(f)], colors[Math.floor(f) + 1], f - Math.floor(f));
  // The sweep starts mid-tile so a short card still shows one full reflection.
  drawLogo(ctx, mark, w / 2, top + size / 2, size, 2.0 + p * 4.5, { tint, energy: 0.5, reflection: true });
  gloss(ctx, w, h);

  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  const small = m * 0.036;
  const big = m * 0.088;
  let y = top + size * 1.34;
  if (design.outroTop.trim()) {
    ctx.fillStyle = 'rgba(232, 222, 250, 0.75)';
    ctx.font = `500 ${small}px ${UI_FONT}`;
    ctx.fillText(design.outroTop.trim(), w / 2, y, w * 0.88);
  }
  if (design.outroBrand.trim()) {
    y += big * 1.12;
    const font = fontChoice(design.font);
    const shown = fitText(ctx, design.outroBrand.trim(), (px) => canvasFont(font, px), big, w * 0.88);
    neonText(ctx, shown, w / 2, y, big, colors, 0.6);
  }
  if (design.artist.trim()) {
    y += small * 2.1;
    ctx.fillStyle = 'rgba(255, 240, 251, 0.92)';
    ctx.font = `italic 400 ${small * 1.5}px ${ARTIST_FAMILY}`;
    ctx.fillText(design.artist.trim(), w / 2, y, w * 0.88);
  }
  ctx.globalAlpha = 1;
}
