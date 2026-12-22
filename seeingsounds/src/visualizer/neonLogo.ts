// The Seeing Sounds logo from INFINITY, the visual room of the desktop app:
// a gloss-black tile with a neon rim and two neon-glass letters. The neon
// brightens with the music and a reflection sweeps across the gloss.
// Deterministic: the same time and inputs always draw the same picture, so
// exported videos match the live view.
import { rgba } from './color.ts';
import type { RGB } from './color.ts';
import { scratch } from './scratch.ts';
import type { ScratchCanvas } from './scratch.ts';

export interface LogoOptions {
  /** Colour of the light around the tile, e.g. the visualizer's current colour. */
  tint?: RGB;
  /** 0..1: how lit up the neon is (overall energy). */
  energy?: number;
  /** Draw the mirror reflection below the tile. */
  reflection?: boolean;
}

/** Render the lit tile into a square scratch canvas of `size` pixels. */
function renderTile(logo: CanvasImageSource, size: number, t: number, energy: number): ScratchCanvas {
  const { canvas, ctx: g } = scratch('logo', size, size);
  g.globalCompositeOperation = 'source-over';
  g.globalAlpha = 1;
  g.clearRect(0, 0, size, size);
  g.drawImage(logo, 0, 0, size, size);

  // The neon turned up: adding the picture to itself leaves the black alone.
  g.globalCompositeOperation = 'lighter';
  g.globalAlpha = 0.15 + 0.55 * energy;
  g.drawImage(logo, 0, 0, size, size);
  g.globalAlpha = 1;

  // A diagonal band of light crossing the gloss every ~4.5 s.
  g.globalCompositeOperation = 'source-atop';
  const x0 = (((t / 4.5) % 1) * 1.8 - 0.4) * size; // off the tile at both ends
  const sweep = g.createLinearGradient(x0 - size * 0.35, 0, x0 + size * 0.35, size * 0.6);
  sweep.addColorStop(0.36, 'rgba(255, 255, 255, 0)');
  sweep.addColorStop(0.5, `rgba(255, 255, 255, ${0.16 + 0.16 * energy})`);
  sweep.addColorStop(0.64, 'rgba(255, 255, 255, 0)');
  g.fillStyle = sweep;
  g.fillRect(0, 0, size, size);

  g.globalCompositeOperation = 'source-over';
  return canvas;
}

/**
 * Draw the logo centred at (cx, cy), `size` pixels square, at time t.
 * With `reflection`, a faded mirror image is drawn below, extending 30% of size.
 */
export function drawLogo(
  ctx: CanvasRenderingContext2D,
  logo: HTMLImageElement | null,
  cx: number,
  cy: number,
  size: number,
  t: number,
  opts: LogoOptions = {}
) {
  if (!logo || !logo.complete || logo.naturalWidth === 0 || size < 2) return;
  const tint = opts.tint ?? [255, 62, 165];
  const energy = Math.max(0, Math.min(1, opts.energy ?? 0.25));
  const px = Math.max(16, Math.round(size));
  const tile = renderTile(logo, px, t, energy);
  const x = cx - size / 2;
  const y = cy - size / 2;

  ctx.save();
  const glow = ctx.createRadialGradient(cx, cy, size * 0.3, cx, cy, size * 0.85);
  glow.addColorStop(0, rgba(tint, 0.2 + 0.35 * energy));
  glow.addColorStop(1, rgba(tint, 0));
  ctx.fillStyle = glow;
  ctx.fillRect(cx - size, cy - size, size * 2, size * 2);
  ctx.drawImage(tile as CanvasImageSource, x, y, size, size);

  if (opts.reflection) {
    // Mirror image under the tile, fading out like a glossy floor.
    const { canvas: mirror, ctx: rg } = scratch('logo-mirror', px, px);
    rg.globalCompositeOperation = 'source-over';
    rg.clearRect(0, 0, px, px);
    rg.save();
    rg.translate(0, px);
    rg.scale(1, -1);
    rg.drawImage(tile as CanvasImageSource, 0, 0, px, px);
    rg.restore();
    rg.globalCompositeOperation = 'destination-in';
    const fade = rg.createLinearGradient(0, 0, 0, px * 0.3);
    fade.addColorStop(0, 'rgba(0, 0, 0, 0.35)');
    fade.addColorStop(1, 'rgba(0, 0, 0, 0)');
    rg.fillStyle = fade;
    rg.fillRect(0, 0, px, px);
    rg.globalCompositeOperation = 'source-over';
    ctx.drawImage(mirror as CanvasImageSource, x, y + size * 0.97, size, size);
  }
  ctx.restore();
}
