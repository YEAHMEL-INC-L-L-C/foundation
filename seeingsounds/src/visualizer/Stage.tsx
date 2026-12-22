// The live picture with INFINITY's controls on it: press the stage or the
// round button to play, drag along the song to move through it.
import { useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { Pause, Play } from 'lucide-react';
import type { VisualSource } from '../engine/visualizerMath.ts';
import { ensureFont, fontChoice } from '../design/settings.ts';
import type { DesignSettings } from '../design/settings.ts';
import { logoImage } from './logoImage.ts';
import { drawVisual, stageLayout } from './render.ts';

interface Props {
  /** Null while it loads: the stage waits, black. */
  report: VisualSource | null;
  audioRef: RefObject<HTMLAudioElement | null>;
  /** The title on screen, unless the design sets one. */
  name: string;
  design: DesignSettings;
  /** Show the measured levels under the logo. */
  readout?: boolean;
  /** Loop the picture in silence until the song is first played. */
  idle?: boolean;
}

/** The moment shown instead of the silent loop when motion is reduced. */
const STILL_SEC = 8;

export default function Stage({ report, audioRef, name, design, readout = false, idle = false }: Props) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const scrubRef = useRef<HTMLInputElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [playing, setPlaying] = useState(false);
  const duration = report ? report.nf / report.fps : 0;

  useEffect(() => {
    void ensureFont(fontChoice(design.font));
  }, [design.font]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const observer = new ResizeObserver(() => setSize({ w: canvas.clientWidth, h: canvas.clientHeight }));
    observer.observe(canvas);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) return;
    const update = () => setPlaying(!audio.paused);
    const events = ['play', 'pause', 'ended', 'emptied'] as const;
    update();
    events.forEach((event) => audio.addEventListener(event, update));
    return () => events.forEach((event) => audio.removeEventListener(event, update));
  }, [audioRef, report]);

  // Redraw every animation frame (60 fps on most screens) at the audio's
  // current time, so the picture follows playback and seeking.
  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx || !report) return;
    const still = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    const start = performance.now();
    let raf = 0;
    let onScreen = true;
    const observer = new IntersectionObserver(([entry]) => (onScreen = entry.isIntersecting));
    observer.observe(canvas);
    const draw = () => {
      raf = requestAnimationFrame(draw);
      if (!onScreen) return;
      const scale = window.devicePixelRatio || 1;
      const w = Math.round(canvas.clientWidth * scale);
      const h = Math.round(canvas.clientHeight * scale);
      if (!w || !h) return;
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      const audio = audioRef.current;
      const untouched = !audio || (audio.paused && audio.currentTime === 0);
      let t = audio?.currentTime ?? 0;
      if (idle && untouched) t = still ? STILL_SEC : ((performance.now() - start) / 1000) % duration;
      drawVisual(ctx, w, h, report, t, { fileName: name, mark: logoImage(), design, scale, controls: true, readout });
      const scrub = scrubRef.current;
      if (scrub) {
        scrub.value = String(t);
        scrub.setAttribute('aria-valuetext', `${Math.floor(t)} of ${Math.round(duration)} seconds`);
      }
    };
    draw();
    return () => {
      cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [report, audioRef, name, design, readout, idle, duration]);

  const toggle = () => {
    const audio = audioRef.current;
    if (!audio) return;
    if (audio.paused) void audio.play().catch(() => {});
    else audio.pause();
  };

  const seek = (t: number) => {
    if (audioRef.current) audioRef.current.currentTime = t;
  };

  const at = report && size.w ? stageLayout(size.w, size.h, duration, 1, true) : null;

  return (
    <div className="stage relative">
      <canvas
        ref={canvasRef}
        onClick={toggle}
        className="block aspect-[4/3] w-full cursor-pointer sm:aspect-video"
        role="img"
        aria-label={`Visualizer moving to ${name}`}
      />
      {at && (
        <>
          <button
            type="button"
            onClick={toggle}
            aria-label={playing ? `Pause ${name}` : `Play ${name} with sound`}
            className="stage-play absolute flex items-center justify-center rounded-full text-white"
            style={{ left: at.button.cx - at.button.size / 2, top: at.button.cy - at.button.size / 2, width: at.button.size, height: at.button.size }}
          >
            {playing ? <Pause size={at.button.size * 0.46} fill="currentColor" /> : <Play size={at.button.size * 0.46} fill="currentColor" />}
          </button>
          <input
            ref={scrubRef}
            type="range"
            min={0}
            max={duration}
            step={0.01}
            defaultValue={0}
            onChange={(e) => seek(Number(e.target.value))}
            aria-label={`Position in ${name}`}
            className="stage-scrub absolute"
            style={{ left: at.scrub.x, top: at.scrub.y, width: at.scrub.w, height: at.scrub.h }}
          />
        </>
      )}
    </div>
  );
}
