// The landing page around the studio: top bar, hero with a live preview of
// the real visualizer, YeahMel's beats, and the explainer sections.
import { useEffect, useMemo, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { LoaderCircle, Play } from 'lucide-react';
import { BEATS, BEATS_SITE, HERO_BEAT, loadHeroVisual, previewUrl } from '../beats/catalog.ts';
import type { Beat } from '../beats/catalog.ts';
import shapes from '../beats/shapes.json';
import type { VisualReport, VisualSource } from '../engine/visualizerMath.ts';
import { DEFAULT_DESIGN } from '../design/settings.ts';
import type { DesignSettings } from '../design/settings.ts';
import NeonLogo from '../visualizer/NeonLogo.tsx';
import Stage from '../visualizer/Stage.tsx';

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
    <header className="sticky top-0 z-20 border-b border-[#2e1a5c] bg-[#0a0418]/95 backdrop-blur">
      <div className="mx-auto flex max-w-6xl items-center justify-between gap-4 px-5 py-2">
        <a href="/" className="flex items-center gap-2.5" aria-label="Seeing Sounds home">
          <NeonLogo size={40} report={report} audioRef={audioRef} design={design} />
          <span className="font-wordmark text-[1.35rem]">Seeing Sounds</span>
        </a>
        <nav className="flex items-center gap-5 text-sm text-[#c9b3e6]" aria-label="Primary">
          <a href="/zeal/" className="font-semibold text-[#ff9f43] hover:text-[#fff0fb]">
            ZEAL
          </a>
          <a href="#beats" className="hidden hover:text-[#fff0fb] sm:inline">
            Beats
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

/** Silent until pressed: the real visualizer on EREOIGO, from frames measured ahead of time. */
function HeroStage({ design }: { design: DesignSettings }) {
  const audioRef = useRef<HTMLAudioElement>(null);
  const [report, setReport] = useState<VisualSource | null>(null);
  // The visitor's colours and style, but always the beat's own title.
  const look = useMemo(() => ({ ...design, title: '', artist: DEFAULT_DESIGN.artist }), [design]);

  useEffect(() => {
    let alive = true;
    loadHeroVisual()
      .then((visual) => alive && setReport(visual))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  return (
    <div>
      <audio ref={audioRef} src={previewUrl(HERO_BEAT)} preload="none" />
      <Stage report={report} audioRef={audioRef} name={HERO_BEAT.title} design={look} idle />
      <p className="mt-4 flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 text-sm text-[#c9b3e6]">
        <span>
          <strong className="font-semibold text-[#fff0fb]">{HERO_BEAT.title}</strong>, {HERO_BEAT.bpm} BPM in {HERO_BEAT.key}
        </span>
        <span>Sound plays only when you press play.</span>
      </p>
    </div>
  );
}

export function Hero({ onLaunch, busy, design }: { onLaunch: () => void; busy: boolean; design: DesignSettings }) {
  return (
    <section className="mx-auto grid max-w-6xl items-center gap-10 px-5 pb-14 pt-12 md:pt-16 lg:grid-cols-[1fr_1.12fr]">
      <div>
        <p className="mb-4 text-sm font-bold tracking-[0.22em] text-[#ff3ea5]">SEEING SOUNDS · WEB APP</p>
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
          <a href="#beats" className={secondaryBtn}>
            Hear YeahMel&rsquo;s beats
          </a>
        </div>
        <a href="/zeal/" className="mt-6 inline-flex items-center gap-2 rounded-full border border-[#ff9f43]/60 bg-[#ff9f43]/10 px-4 py-1.5 text-sm font-semibold text-[#ffd2a6] transition hover:bg-[#ff9f43] hover:text-[#0a0418]">
          New: ZEAL by YeahMel, the launch lineup
        </a>
      </div>
      <HeroStage design={design} />
    </section>
  );
}

/** A beat's measured loudness from start to end, in the current palette. */
function BeatShape({ beat, design }: { beat: Beat; design: DesignSettings }) {
  const shape = shapes[beat.id as keyof typeof shapes];
  const { red, pink, teal } = design.palette;
  const id = `shape-${beat.id}`;
  return (
    <svg viewBox={`0 0 ${shape.length * 4} 40`} preserveAspectRatio="none" className="h-9 w-full" aria-hidden="true">
      <linearGradient id={id} gradientUnits="userSpaceOnUse" x1="0" x2={shape.length * 4}>
        <stop offset="0" stopColor={red} />
        <stop offset="0.5" stopColor={pink} />
        <stop offset="1" stopColor={teal} />
      </linearGradient>
      <g fill={`url(#${id})`}>
        {shape.map((level, i) => {
          // Loud beats sit near the top of the scale, so stretch what's there.
          const h = Math.max(2, 38 * (level / 100) ** 3);
          return <rect key={i} x={i * 4 + 0.8} y={20 - h / 2} width={2.4} height={h} />;
        })}
      </g>
    </svg>
  );
}

export function BeatList({ onPick, busy, design }: { onPick: (beat: Beat) => void; busy: Beat | null; design: DesignSettings }) {
  return (
    <section id="beats" className="mx-auto max-w-6xl scroll-mt-20 px-5 py-12">
      <h2 className="font-display-wide text-[clamp(1.6rem,3vw,2.25rem)]">See YeahMel&rsquo;s beats</h2>
      <p className="mt-2 max-w-prose text-[#c9b3e6]">
        Nine beats made by YeahMel, 45 seconds of each. Pick one and it opens in the studio, measured and moving.
      </p>
      <div className="mt-6 grid gap-3 md:grid-cols-3">
        {BEATS.map((beat) => (
          <button key={beat.id} type="button" onClick={() => onPick(beat)} className="beat-row group rounded-xl p-4 text-left">
            <span className="flex items-center gap-3">
              <span className="stage-play flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-white">
                {busy === beat ? <LoaderCircle className="h-4 w-4 animate-spin" /> : <Play className="h-4 w-4" fill="currentColor" />}
              </span>
              <span className="min-w-0">
                <span className="font-display-wide block text-lg leading-tight text-[#fff0fb]">{beat.title}</span>
                <span className="block text-sm text-[#c9b3e6]">
                  {beat.bpm} BPM, {beat.key}
                </span>
              </span>
            </span>
            <span className="mt-3 block opacity-75 transition-opacity group-hover:opacity-100">
              <BeatShape beat={beat} design={design} />
            </span>
          </button>
        ))}
      </div>
      <p className="mt-5 text-[#c9b3e6]">
        Want one for your song?{' '}
        <a href={BEATS_SITE} target="_blank" rel="noreferrer" className="font-semibold text-[#00e5ff] underline underline-offset-4 hover:text-[#fff0fb]">
          Lease it at beats.yeahmel.com
        </a>
      </p>
    </section>
  );
}

const STEPS = [
  ['Pick a sound or input', 'Choose one of YeahMel’s beats, or upload your own track: WAV, FLAC, MP3 and more, mono or stereo.'],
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
          screen. Jump straight into a beat, analyze your own track, or explore how sound shapes visual space without digging through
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
          experiments. New beats, visual studies and drops roll out over time.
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
