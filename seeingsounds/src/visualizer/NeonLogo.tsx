import { useEffect, useRef } from 'react';
import type { RefObject } from 'react';
import type { VisualSource } from '../engine/visualizerMath.ts';
import type { DesignSettings } from '../design/settings.ts';
import { logoImage } from './logoImage.ts';
import { drawLogo } from './neonLogo.ts';
import { frameAt } from './render.ts';

interface Props {
  /** CSS pixel size of the tile; its glow spills over the space around it. */
  size: number;
  /** When given and the audio is playing, the neon takes its light from the music. */
  report?: VisualSource | null;
  audioRef?: RefObject<HTMLAudioElement | null>;
  design?: DesignSettings;
}

/** Canvas size per tile size, so the glow fades out before the canvas ends. */
const GLOW_ROOM = 1.75;

/** The live neon logo, for the app header. */
export default function NeonLogo({ size, report, audioRef, design }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    const logo = logoImage();
    const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    let raf = 0;
    const draw = () => {
      const dpr = window.devicePixelRatio || 1;
      const px = Math.round(size * GLOW_ROOM * dpr);
      if (canvas.width !== px) {
        canvas.width = px;
        canvas.height = px;
      }
      ctx.clearRect(0, 0, px, px);
      const audio = audioRef?.current;
      const playing = !!(report && audio && !audio.paused);
      const t = reduceMotion ? 1.5 : performance.now() / 1000;
      const state = playing ? frameAt(report!, audio!.currentTime, design) : null;
      drawLogo(ctx, logo, px / 2, px / 2, size * dpr, t, { tint: state?.color, energy: state ? state.glow : 0.3 });
      if (!reduceMotion) raf = requestAnimationFrame(draw);
    };
    if (logo.complete) draw();
    else logo.addEventListener('load', draw);
    return () => {
      logo.removeEventListener('load', draw);
      cancelAnimationFrame(raf);
    };
  }, [size, report, audioRef, design]);

  const spill = (size * (1 - GLOW_ROOM)) / 2;
  return (
    <canvas
      ref={canvasRef}
      style={{ width: size * GLOW_ROOM, height: size * GLOW_ROOM, margin: spill }}
      className="pointer-events-none max-w-none shrink-0"
      aria-hidden="true"
    />
  );
}
