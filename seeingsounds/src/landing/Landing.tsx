// The landing page around the studio: top bar, hero with a live preview of
// the real visualizer, the preset strip, and the explainer sections.
import { useEffect, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { LoaderCircle, Play } from 'lucide-react';
import type { VisualReport } from '../engine/visualizerMath.ts';
import { PRESETS } from '../engine/presetTracks.ts';
import type { PresetId } from '../engine/presetTracks.ts';
import { renderPresetInWorker } from '../engine/analysisClient.ts';
import type { DesignSettings } from '../design/settings.ts';
import GlassLogo from '../visualizer/GlassLogo.tsx';
import { drawVisual } from '../visualizer/render.ts';

const primaryBtn =
  'btn-vice inline-flex items-center justify-center gap-2 rounded-full px-6 py-3 font-bold disabled:opacity-60';
const secondaryBtn =
  'inline-flex items-center justify-center gap-2 rounded-full border border-[#4a2a85] bg-[#0a0418]/40 px-6 py-3 font-semibold text-[#fff0fb] backdrop-blur transition hover:-translate-y-0.5 hover:border-[#ff2d95] hover:bg-[#ff2d95]/15';

export function TopBar({
  onLaunch,
  report,
  audioRef,
  design,
}: {
  onLaunch: () => void;
  report: VisualReport | null;
  audioRef: RefObject<HTMLAudioElement | null>;
  design: DesignSettings;
}) {
  return (
    <header className="sticky top-0 z-20 border-b border-[#2e1a5c] bg-[#0a0418]/85 backdrop-blur">
      <div className="mx-auto flex max-w-6xl items-center justify-between gap-4 px-5 py-2">
        <a href="/" className="flex items-center gap-2" aria-label="Seeing Sounds home">
          <GlassLogo size={34} report={report} audioRef={audioRef} design={design} />
          <span className="font-wordmark text-xl text-[#fff0fb]">Seeing Sounds</span>
        </a>
        <nav className="flex items-center gap-5 text-sm text-[#c9b3e6]" aria-label="Primary">
          <a href="/zeal/" className="font-semibold text-[#ff9f43] hover:text-[#fff0fb]">
            ZEAL
          </a>
          <a href="#presets" className="hidden hover:text-[#fff0fb] sm:inline">
            Presets
          </a>
          <a href="#how-it-works" className="hidden hover:text-[#fff0fb] sm:inline">
            How it works
          </a>
          <a href="https://www.yeahmel.com" target="_blank" rel="noreferrer" className="hidden hover:text-[#fff0fb] md:inline">
            yeahmel.com
          </a>
          <button type="button" onClick={onLaunch} className="btn-vice rounded-full px-4 py-1.5 font-bold">
            Launch
          </button>
        </nav>
      </div>
    </header>
  );
}

/** A silent, looping preview of the real visualizer on the Pulse Grid preset. */
function HeroStage({ design, mark, onPlay, busy }: { design: DesignSettings; mark: HTMLImageElement; onPlay: () => void; busy: boolean }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [report, setReport] = useState<VisualReport | null>(null);

  useEffect(() => {
    let alive = true;
    renderPresetInWorker('pulse-grid')
      .then((r) => alive && setReport(r.visual))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx || !report) return;
    const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    const duration = report.nf / report.fps;
    let raf = 0;
    const start = performance.now();
    const draw = () => {
      const dpr = window.devicePixelRatio || 1;
      const w = Math.round(canvas.clientWidth * dpr);
      const h = Math.round(canvas.clientHeight * dpr);
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
      const t = reduceMotion ? 2.4 : ((performance.now() - start) / 1000) % duration;
      drawVisual(ctx, w, h, report, t, { fileName: 'Pulse Grid', mark, design });
      if (!reduceMotion) raf = requestAnimationFrame(draw);
    };
    draw();
    return () => cancelAnimationFrame(raf);
  }, [report, design, mark]);

  return (
    <div className="overflow-hidden vice-card rounded-2xl border border-[#2e1a5c] bg-[#140a2e] shadow-[0_24px_60px_rgba(0,0,0,0.45)]">
      <div className="flex items-center justify-between border-b border-[#2e1a5c] px-4 py-2.5 text-sm text-[#c9b3e6]">
        <span className="text-[#fff0fb]">Preview: Pulse Grid</span>
        <span>100 BPM, A minor</span>
      </div>
      <div className="relative">
        <canvas ref={canvasRef} className="block aspect-video w-full bg-[#0a0418]" aria-label="Preview of the Seeing Sounds visualizer" />
        <button
          type="button"
          onClick={onPlay}
          disabled={busy}
          className="absolute inset-0 flex items-center justify-center bg-black/0 transition-colors hover:bg-black/20 focus-visible:bg-black/20"
          aria-label="Play Pulse Grid with sound"
        >
          <span className="flex items-center gap-2 rounded-full bg-[#0a0418]/80 px-4 py-2 text-sm font-semibold text-[#fff0fb] backdrop-blur">
            {busy ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Play className="h-4 w-4" />} Click to play with sound
          </span>
        </button>
      </div>
    </div>
  );
}

export function Hero({
  onLaunch,
  busy,
  design,
  mark,
}: {
  onLaunch: () => void;
  busy: boolean;
  design: DesignSettings;
  mark: HTMLImageElement;
}) {
  return (
    <section className="mx-auto grid max-w-6xl items-center gap-10 px-5 pb-14 pt-12 md:grid-cols-[1.05fr_1fr] md:pt-16">
      <div>
        <p className="mb-4 text-sm font-bold tracking-[0.22em] text-[#ff2d95]">SEEING SOUNDS · WEB APP</p>
        <h1 className="font-display-wide text-[clamp(2.6rem,6vw,4.6rem)] leading-[1.02]">
          Hear the frame. <span className="serif neon block text-[1.08em] leading-[1.1]">See the sound.</span>
        </h1>
        <p className="mt-5 max-w-[46ch] text-lg text-[#c9b3e6]">
          An interactive audio-visual web space where rhythm, texture, and motion move together in real time.
        </p>
        <div className="mt-8 flex flex-wrap gap-3">
          <button type="button" onClick={onLaunch} disabled={busy} className={primaryBtn}>
            {busy ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null} Launch Experience
          </button>
          <a href="#presets" className={secondaryBtn}>
            Explore Preset Sounds
          </a>
        </div>
        <p className="mt-4 text-sm text-[#9a86c2]">Sound plays only when you press play.</p>
        <a href="/zeal/" className="mt-6 inline-flex items-center gap-2 rounded-full border border-[#ff9f43]/60 bg-[#ff9f43]/10 px-4 py-1.5 text-sm font-semibold text-[#ffd2a6] transition hover:bg-[#ff9f43] hover:text-[#0a0418]">
          New: ZEAL by YeahMel, the launch lineup
        </a>
      </div>
      <HeroStage design={design} mark={mark} onPlay={onLaunch} busy={busy} />
    </section>
  );
}

export function PresetStrip({ onPick, busyId }: { onPick: (id: PresetId) => void; busyId: PresetId | null }) {
  return (
    <section id="presets" className="mx-auto max-w-6xl scroll-mt-20 px-5 py-12">
      <h2 className="font-display-wide text-[clamp(1.6rem,3vw,2.25rem)]">Featured sound and motion presets</h2>
      <p className="mt-2 max-w-prose text-[#c9b3e6]">
        Three original grooves, made in code. Pick one and the engine measures its tempo, key and beats live, then the visuals play to
        it.
      </p>
      <div className="mt-6 grid gap-4 md:grid-cols-3">
        {PRESETS.map((p) => (
          <button
            key={p.id}
            type="button"
            onClick={() => onPick(p.id)}
            disabled={busyId !== null}
            className="group vice-card rounded-2xl border border-[#2e1a5c] bg-[#140a2e] p-5 text-left transition-colors hover:border-[#ff2d95] disabled:opacity-70"
          >
            <span className="text-sm text-[#ff9f43]">Made at {p.madeAt}</span>
            <span className="font-display-wide mt-1 flex items-center gap-2 text-xl text-[#fff0fb]">
              {busyId === p.id ? <LoaderCircle className="h-4 w-4 animate-spin" /> : null}
              {p.name}
            </span>
            <span className="mt-2 block text-sm text-[#c9b3e6]">{p.blurb}</span>
            <span className="mt-4 inline-flex items-center gap-1.5 text-sm font-semibold text-[#ff2d95] group-hover:text-[#ff5cae]">
              <Play className="h-3.5 w-3.5" /> Play and measure
            </span>
          </button>
        ))}
      </div>
    </section>
  );
}

const STEPS = [
  ['Pick a sound or input', 'Choose a built-in preset, or upload your own track: WAV, FLAC, MP3 and more, mono or stereo.'],
  ['Watch it react', 'Motion, colour and rhythm respond to every kick, snare, vocal and shift in tone, measured from the audio itself.'],
  ['Share or save the moment', 'Export a video of the visualizer, share it straight from your phone, or save the full analysis report.'],
];

const HIGHLIGHTS = [
  ['Instant web playback', 'Opens straight in the browser with no setup. Hit play and watch.'],
  ['Sound-synced motion', 'Every frame is drawn from the measured bass, vocals, highs and hits, so each clip feels connected to the track.'],
  ['Made for sharing', 'Export in landscape, vertical (for Reels and TikTok) or square, ending on a Powered by Seeing Sounds card.'],
];

export function InfoSections({ onLaunch }: { onLaunch: () => void }) {
  return (
    <>
      <section className="mx-auto max-w-6xl px-5 py-12">
        <h2 className="font-display-wide text-[clamp(1.8rem,3.4vw,2.6rem)]">Sound shouldn&rsquo;t stay <span className="serif neon">invisible.</span></h2>
        <p className="mt-3 max-w-[62ch] text-lg text-[#c9b3e6]">
          Seeing Sounds turns audio into living visual motion, connecting beats, frequencies and mood shifts directly to what you see on
          screen. Jump straight into a preset, analyze your own track, or explore how sound shapes visual space without digging through
          complicated menus.
        </p>
      </section>

      <section id="how-it-works" className="scroll-mt-20 border-y border-[#2e1a5c] bg-[#0d0620]">
        <div className="mx-auto max-w-6xl px-5 py-12">
          <h2 className="font-display-wide text-[clamp(1.6rem,3vw,2.25rem)]">Three steps to jump in</h2>
          <ol className="mt-6 grid gap-4 md:grid-cols-3">
            {STEPS.map(([title, body], i) => (
              <li key={title} className="vice-card rounded-2xl border border-[#2e1a5c] bg-[#140a2e] p-5">
                <span className="font-display-wide text-2xl text-[#ff2d95]">{i + 1}</span>
                <h3 className="mt-2 text-lg font-semibold text-[#fff0fb]">{title}</h3>
                <p className="mt-1 text-[#c9b3e6]">{body}</p>
              </li>
            ))}
          </ol>
        </div>
      </section>

      <section className="mx-auto max-w-6xl px-5 py-12">
        <h2 className="font-display-wide text-[clamp(1.6rem,3vw,2.25rem)]">Built for immediate play</h2>
        <div className="mt-6 grid gap-4 md:grid-cols-3">
          {HIGHLIGHTS.map(([title, body]) => (
            <div key={title} className="vice-card rounded-2xl border border-[#2e1a5c] bg-[#140a2e] p-5">
              <h3 className="text-lg font-semibold text-[#fff0fb]">{title}</h3>
              <p className="mt-1 text-[#c9b3e6]">{body}</p>
            </div>
          ))}
        </div>
      </section>

      <section className="mx-auto max-w-6xl px-5 py-12">
        <h2 className="font-display-wide text-[clamp(1.6rem,3vw,2.25rem)]">From YeahMel</h2>
        <p className="mt-3 max-w-[62ch] text-lg text-[#c9b3e6]">
          Built under yeahmel.com as an evolving creative home for Seeing Sounds, blending music, visual direction and interactive web
          experiments. New presets, visual studies and drops roll out over time.
        </p>
      </section>

      <section className="mx-auto max-w-6xl px-5 pb-16 pt-4">
        <div className="flex flex-col items-start justify-between gap-5 rounded-2xl border border-[#4a2a85] bg-[linear-gradient(120deg,rgba(255,45,149,0.22),rgba(155,92,255,0.18),rgba(255,159,67,0.14))] p-7 md:flex-row md:items-center">
          <div>
            <h2 className="font-display-wide text-2xl">Ready to <span className="serif neon">experience</span> Seeing Sounds?</h2>
            <p className="mt-1 text-[#c9b3e6]">Open the app, turn your sound on, and see where the session takes you.</p>
          </div>
          <button type="button" onClick={onLaunch} className={primaryBtn}>
            Open Seeing Sounds
          </button>
        </div>
      </section>
    </>
  );
}
