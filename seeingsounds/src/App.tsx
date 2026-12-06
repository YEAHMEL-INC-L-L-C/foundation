import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { ChangeEvent, DragEvent, MouseEvent } from 'react';
import {
  CircleCheck,
  CircleX,
  Download,
  LoaderCircle,
  Minus,
  Mountain,
  Music,
  TrendingDown,
  TrendingUp,
  Upload,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { NOTES } from './engine/mathEngine.ts';
import type { MathEngineAnalysis } from './engine/mathEngine.ts';
import type { PhraseShape } from './engine/detailedAnalysis.ts';
import { analyzeTrack, isNativeApp, renderPresetInWorker } from './engine/analysisClient.ts';
import SongFeedback from './feedback/SongFeedback.tsx';
import { PRESETS } from './engine/presetTracks.ts';
import type { PresetId } from './engine/presetTracks.ts';
import { Hero, InfoSections, PresetStrip, TopBar } from './landing/Landing.tsx';
import markUrl from './visualizer/ss-mark.png';
import type { AnalysisSource } from './engine/analysisClient.ts';
import type { VisualReport } from './engine/visualizerMath.ts';
import Visualizer from './visualizer/Visualizer.tsx';
import DesignPanel from './design/DesignPanel.tsx';
import { loadDesign, saveDesign } from './design/settings.ts';
import type { DesignSettings } from './design/settings.ts';

const SECTION_COLORS = ['#e8a84c', '#c7643a', '#8f9a5b', '#5e8ca8'];
const TENSION_COLOR = '#e2725b';

const SHAPES: Record<PhraseShape, { label: string; hint: string; Icon: LucideIcon }> = {
  build: { label: 'Build', hint: 'Tension rises through the phrase', Icon: TrendingUp },
  release: { label: 'Release', hint: 'Tension falls through the phrase', Icon: TrendingDown },
  arc: { label: 'Arc', hint: 'Tension peaks in the middle', Icon: Mountain },
  steady: { label: 'Steady', hint: 'Tension holds level', Icon: Minus },
};

function formatTime(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${s.toString().padStart(2, '0')}`;
}

function Stat({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="rounded-xl border border-[#2a261f] bg-[#16140f] p-4">
      <div className="text-sm text-[#b8ab92]">{label}</div>
      <div className="font-display-wide mt-1 text-2xl tabular-nums">{value}</div>
      {sub && <div className="mt-1 text-xs text-[#9c8f78]">{sub}</div>}
    </div>
  );
}

function Meter({ label, value, color }: { label: string; value: number; color: string }) {
  return (
    <div>
      <div className="flex justify-between text-xs text-[#9c8f78]">
        <span>{label}</span>
        <span>{value.toFixed(2)}</span>
      </div>
      <div className="mt-1 h-1.5 rounded bg-[#2a261f]">
        <div className="h-full rounded" style={{ width: `${Math.min(100, value * 100)}%`, background: color }} />
      </div>
    </div>
  );
}

function Timeline({
  analysis,
  currentTime,
  onSeek,
}: {
  analysis: MathEngineAnalysis;
  currentTime: number;
  onSeek: (t: number) => void;
}) {
  const W = 1000;
  const H = 300;
  const dur = analysis.track.duration_sec;
  const { times, rms, centroid, onset_times, beat_times, downbeat_times, tension } = analysis.series;
  const downbeats = new Set(downbeat_times);
  const x = (t: number) => (t / dur) * W;
  const curve = (values: number[], top: number, height: number) =>
    values.map((v, i) => `${x(times[i]).toFixed(2)},${(top + height - v * height).toFixed(2)}`).join(' ');

  const handleClick = (e: MouseEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    onSeek(((e.clientX - rect.left) / rect.width) * dur);
  };

  return (
    <svg
      viewBox={`0 0 ${W} ${H}`}
      preserveAspectRatio="none"
      className="h-72 w-full cursor-pointer rounded-xl border border-[#2a261f] bg-[#16140f]"
      onClick={handleClick}
      role="img"
      aria-label="Energy, brightness, and tension over time with the beat grid"
    >
      {analysis.verified_math.sections.map((s, i) => (
        <rect
          key={s.section}
          x={x(s.start_sec)}
          y={0}
          width={x(s.duration_sec)}
          height={H}
          fill={SECTION_COLORS[i % SECTION_COLORS.length]}
          opacity={0.07}
        />
      ))}
      {beat_times.map((t) => (
        <line
          key={`b${t}`}
          x1={x(t)}
          x2={x(t)}
          y1={0}
          y2={downbeats.has(t) ? 12 : 6}
          stroke="#f0e4cd"
          strokeOpacity={downbeats.has(t) ? 0.8 : 0.35}
          strokeWidth={1}
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {analysis.detailed.phrases.slice(1).map((p) => (
        <line
          key={`p${p.phrase}`}
          x1={x(p.start_sec)}
          x2={x(p.start_sec)}
          y1={0}
          y2={H}
          stroke="#f0e4cd"
          strokeOpacity={0.25}
          strokeDasharray="4 4"
          vectorEffect="non-scaling-stroke"
        />
      ))}
      {onset_times.map((t) => (
        <line key={t} x1={x(t)} x2={x(t)} y1={H - 14} y2={H} stroke="#f0e4cd" strokeOpacity={0.5} strokeWidth={1} />
      ))}
      <polyline points={curve(centroid, 18, 80)} fill="none" stroke="#5e8ca8" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
      <polyline points={curve(rms, 106, 80)} fill="none" stroke="#e8a84c" strokeWidth={1.5} vectorEffect="non-scaling-stroke" />
      <polyline points={curve(tension, 194, 80)} fill="none" stroke={TENSION_COLOR} strokeWidth={2} vectorEffect="non-scaling-stroke" />
      <line x1={x(currentTime)} x2={x(currentTime)} y1={0} y2={H} stroke="#f0e4cd" strokeWidth={2} vectorEffect="non-scaling-stroke" />
    </svg>
  );
}

function ChromaChart({ chroma, dominant }: { chroma: Record<string, number>; dominant: string }) {
  return (
    <div className="flex h-44 items-end gap-2 rounded-xl border border-[#2a261f] bg-[#16140f] p-4">
      {NOTES.map((note) => {
        const v = chroma[note] ?? 0;
        return (
          <div key={note} className="flex h-full flex-1 flex-col items-center justify-end gap-1">
            <div className="text-[10px] text-[#9c8f78]">{v.toFixed(2)}</div>
            <div
              className="w-full rounded-t"
              style={{ height: `${Math.max(2, v * 100)}%`, background: note === dominant ? '#e8a84c' : '#4a4236' }}
            />
            <div className={`text-xs ${note === dominant ? 'font-semibold text-[#e8a84c]' : 'text-[#9c8f78]'}`}>{note}</div>
          </div>
        );
      })}
    </div>
  );
}

export default function App() {
  const [analysis, setAnalysis] = useState<MathEngineAnalysis | null>(null);
  const [visual, setVisual] = useState<VisualReport | null>(null);
  const [audioFile, setAudioFile] = useState<File | null>(null);
  const [source, setSource] = useState<AnalysisSource | null>(null);
  const [audioUrl, setAudioUrl] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [design, setDesign] = useState<DesignSettings>(loadDesign);
  const [presetBusy, setPresetBusy] = useState<PresetId | null>(null);
  const playWhenReady = useRef(false);
  const mark = useMemo(() => {
    const img = new Image();
    img.src = markUrl;
    return img;
  }, []);

  useEffect(() => saveDesign(design), [design]);
  const audioRef = useRef<HTMLAudioElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    return () => {
      if (audioUrl) URL.revokeObjectURL(audioUrl);
    };
  }, [audioUrl]);

  useEffect(() => {
    let frame = 0;
    const tick = () => {
      if (audioRef.current) setCurrentTime(audioRef.current.currentTime);
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, []);

  const analyzeFile = useCallback(async (file: File) => {
    setLoading(true);
    setError(null);
    try {
      const result = await analyzeTrack(file);
      setAudioUrl(URL.createObjectURL(file));
      setAudioFile(file);
      setAnalysis(result.analysis);
      setVisual(result.visual);
      setSource(result.source);
      setCurrentTime(0);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not analyze this file.');
    } finally {
      setLoading(false);
    }
  }, []);

  // Presets: render the groove in the worker, analyze it like any upload,
  // then open it in the studio and start playing.
  const loadPreset = useCallback(
    async (id: PresetId) => {
      const spec = PRESETS.find((p) => p.id === id);
      if (!spec) return;
      setPresetBusy(id);
      setError(null);
      document.getElementById('studio')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      try {
        const { wav } = await renderPresetInWorker(id);
        playWhenReady.current = true;
        await analyzeFile(new File([wav], `${spec.name}.wav`, { type: 'audio/wav' }));
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Could not load the preset.');
      } finally {
        setPresetBusy(null);
      }
    },
    [analyzeFile]
  );

  const launch = useCallback(() => void loadPreset('pulse-grid'), [loadPreset]);

  // Start playback once a preset's audio is in place. Browsers that require
  // a direct tap to play sound refuse silently; the play button still works.
  useEffect(() => {
    if (!audioUrl || !playWhenReady.current) return;
    playWhenReady.current = false;
    const audio = audioRef.current;
    if (audio) void audio.play().catch(() => {});
  }, [audioUrl]);

  const onDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDragging(false);
    const file = e.dataTransfer.files[0];
    if (file) void analyzeFile(file);
  };

  const onPick = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (file) void analyzeFile(file);
    e.target.value = '';
  };

  const seek = (t: number) => {
    if (audioRef.current) audioRef.current.currentTime = t;
    setCurrentTime(t);
  };

  const downloadReport = () => {
    if (!analysis) return;
    const { series: _series, ...report } = analysis;
    const blob = new Blob([JSON.stringify(report, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${analysis.track.file.replace(/\.[^.]+$/, '')}.analysis.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const vm = analysis?.verified_math;
  const hasPitch = vm ? Object.values(vm.chroma).some((v) => v > 0) : false;
  const activeSection = vm?.sections.find((s) => currentTime >= s.start_sec && currentTime < s.end_sec)?.section;
  const detailed = analysis?.detailed;
  const grid = detailed?.beat_grid;
  const activePhrase = detailed?.phrases.find((p) => currentTime >= p.start_sec && currentTime < p.end_sec)?.phrase;
  const maxErrorMs = analysis ? Math.max(analysis.integrity.error_ms, analysis.integrity.phrase_error_ms) : 0;

  return (
    <div>
      <TopBar onLaunch={launch} report={visual} audioRef={audioRef} design={design} />
      <Hero onLaunch={launch} busy={presetBusy !== null} design={design} mark={mark} />
      <PresetStrip onPick={(id) => void loadPreset(id)} busyId={presetBusy} />

      <section id="studio" className="mx-auto max-w-5xl scroll-mt-20 px-5 py-12">
      <h2 className="font-display-wide mb-2 text-[clamp(1.6rem,3vw,2.25rem)]">Studio</h2>
      <p className="mb-5 max-w-prose text-[#b8ab92]">Upload your own track, or pick a preset above. Everything below is measured from the audio.</p>
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={onDrop}
        className={`flex flex-col items-center gap-4 rounded-2xl border-2 border-dashed p-8 text-center transition ${
          dragging ? 'border-[#e8a84c] bg-[#1e1a12]' : 'border-[#2a261f] bg-[#12110d]'
        }`}
      >
        {loading ? (
          <LoaderCircle className="h-8 w-8 animate-spin text-[#e8a84c]" />
        ) : (
          <Upload className="h-8 w-8 text-[#9c8f78]" />
        )}
        <div>
          <div className="font-medium">{loading ? 'Measuring your track...' : 'Drop a track here'}</div>
          <div className="text-sm text-[#9c8f78]">Mono or stereo WAV (16, 24 or 32-bit), FLAC, MP3 and more, any length.</div>
        </div>
        <div className="flex gap-3">
          <button
            type="button"
            disabled={loading}
            onClick={() => inputRef.current?.click()}
            className="rounded-lg bg-[#e8a84c] px-4 py-2 font-medium text-[#0e0d0b] hover:bg-[#f0b965] disabled:opacity-50"
          >
            Choose file
          </button>
          <a href="#presets" className="flex items-center gap-2 rounded-lg border border-[#2a261f] px-4 py-2 hover:bg-[#1e1a12]">
            <Music className="h-4 w-4" /> Try a preset
          </a>
        </div>
        <input ref={inputRef} type="file" accept="audio/*,.wav" className="hidden" onChange={onPick} />
      </div>

      {error && (
        <div className="mt-4 rounded-lg border border-[#7a2e22] bg-[#2a1410] px-4 py-3 text-sm text-[#f3b3a6]">{error}</div>
      )}

      {analysis && vm && (
        <main className="mt-8 space-y-6">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div className="font-display-wide text-xl">{analysis.track.file}</div>
              <div className="text-sm text-[#9c8f78]">
                {analysis.track.sr.toLocaleString()} Hz · {formatTime(analysis.track.duration_sec)} ({analysis.track.duration_sec}s)
                {source && <> · Analyzed {source === 'server' ? 'on the Seeing Sounds server' : 'on this device'}</>}
              </div>
            </div>
            <button
              type="button"
              onClick={downloadReport}
              className="flex items-center gap-2 rounded-lg border border-[#2a261f] px-3 py-2 text-sm hover:bg-[#1e1a12]"
            >
              <Download className="h-4 w-4" /> Download report (JSON)
            </button>
          </div>

          {audioUrl && <audio ref={audioRef} src={audioUrl} controls className="w-full" />}

          {visual && audioFile && (
            <Visualizer
              report={visual}
              audioRef={audioRef}
              file={audioFile}
              fileName={analysis.track.file}
              sampleRate={analysis.track.sr}
              design={design}
            />
          )}

          {visual && (
            <DesignPanel design={design} onChange={setDesign} defaultTitle={analysis.track.file.replace(/\.[^.]+$/, '')} />
          )}

          <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
            <Stat label="Tempo" value={vm.bpm ? `${vm.bpm} BPM` : '—'} sub="Estimated from onset spacing" />
            <Stat label="Onsets" value={String(vm.onsets)} sub="Detected energy hits" />
            <Stat
              label="Dominant pitch"
              value={hasPitch ? vm.dominant_pitch : '—'}
              sub={hasPitch ? 'Strongest note in the chroma' : 'No pitched content detected'}
            />
            <div className="rounded-xl border border-[#2a261f] bg-[#16140f] p-4">
              <div className="text-sm text-[#b8ab92]">Integrity</div>
              <div
                className={`font-display-wide mt-1 flex items-center gap-2 text-2xl ${
                  analysis.integrity.passed ? 'text-[#8fc27a]' : 'text-[#e2725b]'
                }`}
              >
                {analysis.integrity.passed ? <CircleCheck className="h-6 w-6" /> : <CircleX className="h-6 w-6" />}
                {analysis.integrity.passed ? 'Passed' : 'Failed'}
              </div>
              <div className="mt-1 text-xs text-[#9c8f78]">Sections and phrases add up within {maxErrorMs} ms</div>
            </div>
          </div>

          <section>
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <h2 className="font-display-wide text-xl">Timeline</h2>
              <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-[#9c8f78]">
                <span><span className="text-[#5e8ca8]">━</span> Brightness</span>
                <span><span className="text-[#e8a84c]">━</span> Energy</span>
                <span><span className="text-[#e2725b]">━</span> Tension</span>
                <span>' Beats</span>
                <span>┆ Phrases</span>
                <span>| Onsets</span>
                <span>{formatTime(currentTime)} / {formatTime(analysis.track.duration_sec)}</span>
              </div>
            </div>
            <Timeline analysis={analysis} currentTime={currentTime} onSeek={seek} />
            <div className="mt-1 text-xs text-[#9c8f78]">Click anywhere on the timeline to jump there.</div>
          </section>

          {detailed && (
            <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
              <Stat
                label="Key"
                value={detailed.key ? detailed.key.label : '—'}
                sub={
                  detailed.key
                    ? `Match ${detailed.key.confidence.toFixed(2)} · next: ${detailed.key.runner_up}`
                    : 'No pitched content detected'
                }
              />
              <Stat
                label="Beat grid"
                value={grid ? `${grid.bars} bars` : '—'}
                sub={grid ? `${grid.beats} beats in ${grid.beats_per_bar}/4 · first downbeat ${grid.first_downbeat_sec.toFixed(2)}s` : 'No steady tempo found'}
              />
              <Stat
                label="On the beat"
                value={grid ? `${grid.on_beat_pct}%` : '—'}
                sub={grid ? `Onsets land ${grid.mean_offset_ms} ms from the grid on average` : 'Needs a beat grid'}
              />
              <Stat
                label="Tension peak"
                value={formatTime(detailed.tension.peak_sec)}
                sub={`Average tension ${detailed.tension.mean.toFixed(2)} · calmest at ${formatTime(detailed.tension.low_sec)}`}
              />
            </div>
          )}

          <section>
            <h2 className="mb-2 font-display-wide text-xl">Pitch classes (chroma)</h2>
            <ChromaChart chroma={vm.chroma} dominant={hasPitch ? vm.dominant_pitch : ''} />
          </section>

          {detailed && detailed.phrases.length > 0 && (
            <section>
              <h2 className="font-display-wide text-xl">Phrases</h2>
              <p className="mb-2 text-xs text-[#9c8f78]">
                {detailed.phrases.length} phrases of up to 4 bars, cut on downbeats. Tension combines energy, brightness, and how
                busy the onsets are.
              </p>
              <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
                {detailed.phrases.map((p) => {
                  const { label, hint, Icon } = SHAPES[p.shape];
                  return (
                    <button
                      type="button"
                      key={p.phrase}
                      onClick={() => seek(p.start_sec)}
                      title={hint}
                      className={`space-y-2 rounded-xl border p-3 text-left transition hover:bg-[#1e1a12] ${
                        activePhrase === p.phrase ? 'border-[#e8a84c]' : 'border-[#2a261f]'
                      }`}
                    >
                      <div className="flex items-center justify-between">
                        <span className="font-medium">Phrase {p.phrase}</span>
                        <span className="flex items-center gap-1 text-xs text-[#e2725b]">
                          <Icon className="h-4 w-4" /> {label}
                        </span>
                      </div>
                      <div className="text-xs text-[#9c8f78]">
                        {formatTime(p.start_sec)} – {formatTime(p.end_sec)} · {p.bars} {p.bars === 1 ? 'bar' : 'bars'}
                      </div>
                      <Meter label="Tension" value={p.mean_tension} color={TENSION_COLOR} />
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          <section>
            <h2 className="mb-2 font-display-wide text-xl">Sections</h2>
            <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
              {vm.sections.map((s, i) => (
                <button
                  type="button"
                  key={s.section}
                  onClick={() => seek(s.start_sec)}
                  className={`rounded-xl border p-3 text-left transition hover:bg-[#1e1a12] ${
                    activeSection === s.section ? 'border-[#e8a84c]' : 'border-[#2a261f]'
                  }`}
                  style={{ borderLeft: `4px solid ${SECTION_COLORS[i % SECTION_COLORS.length]}` }}
                >
                  <div className="font-medium">Section {s.section}</div>
                  <div className="text-xs text-[#9c8f78]">
                    {formatTime(s.start_sec)} – {formatTime(s.end_sec)} · {s.duration_sec.toFixed(3)}s
                  </div>
                  {detailed?.sections[i] && (
                    <div className="mt-3 space-y-2">
                      <Meter label="Energy" value={detailed.sections[i].energy} color="#e8a84c" />
                      <Meter label="Brightness" value={detailed.sections[i].brightness} color="#5e8ca8" />
                      <Meter label="Tension" value={detailed.sections[i].tension} color={TENSION_COLOR} />
                      <div className="flex justify-between text-xs text-[#9c8f78]">
                        <span>{detailed.sections[i].onsets_per_sec.toFixed(2)} onsets/s</span>
                        <span>Main note {detailed.sections[i].dominant_pitch || '—'}</span>
                      </div>
                    </div>
                  )}
                </button>
              ))}
            </div>
          </section>

          {audioFile && !isNativeApp() && !PRESETS.some((p) => `${p.name}.wav` === audioFile.name) && (
            <SongFeedback file={audioFile} onSeek={seek} />
          )}
        </main>
      )}

      </section>

      <InfoSections onLaunch={launch} />

      <footer className="mx-auto flex max-w-6xl flex-wrap gap-x-5 gap-y-2 border-t border-[#2a261f] px-5 py-6 text-sm text-[#9c8f78]">
        <span>© 2026 YEAHMEL INC LLC</span>
        <a href="/privacy/" className="hover:text-[#f0e4cd]">
          Privacy policy
        </a>
        <a href="/terms/" className="hover:text-[#f0e4cd]">
          Terms of service
        </a>
        <a href="https://www.yeahmel.com" target="_blank" rel="noreferrer" className="hover:text-[#f0e4cd]">
          yeahmel.com
        </a>
        <a href="mailto:hello@yeahmel.com" className="hover:text-[#f0e4cd]">
          Contact
        </a>
        <a href="https://github.com/YEAHMEL-INC-L-L-C/foundation/releases/latest" target="_blank" rel="noreferrer" className="hover:text-[#f0e4cd]">
          Plug-in for your DAW
        </a>
        <a href="https://github.com/YEAHMEL-INC-L-L-C/foundation" target="_blank" rel="noreferrer" className="hover:text-[#f0e4cd]">
          Source code (AGPL)
        </a>
      </footer>
    </div>
  );
}
