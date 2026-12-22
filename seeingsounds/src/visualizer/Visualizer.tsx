import { useEffect, useMemo, useRef, useState } from 'react';
import type { RefObject } from 'react';
import { Download, Film, LoaderCircle, Share2, X } from 'lucide-react';
import type { VisualReport } from '../engine/visualizerMath.ts';
import type { DesignSettings } from '../design/settings.ts';
import { logoImage } from './logoImage.ts';
import Stage from './Stage.tsx';
import { canExport, exportVideo, OUTRO_SECONDS, shareOrDownload } from './exportVideo.ts';
import type { Aspect, Quality } from './exportVideo.ts';

interface Props {
  report: VisualReport;
  audioRef: RefObject<HTMLAudioElement | null>;
  file: File;
  fileName: string;
  sampleRate: number;
  design: DesignSettings;
}

const selectClass =
  'rounded-lg border border-[#2e1a5c] bg-[#140a2e] px-2 py-2 text-sm text-[#fff0fb] disabled:opacity-50';

export default function Visualizer({ report, audioRef, file, fileName, sampleRate, design }: Props) {
  const [aspect, setAspect] = useState<Aspect>('landscape');
  const [quality, setQuality] = useState<Quality>('highest');
  const [progress, setProgress] = useState<number | null>(null);
  const [video, setVideo] = useState<File | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const canRecord = useMemo(canExport, []);
  const canShare = useMemo(() => typeof navigator !== 'undefined' && typeof navigator.canShare === 'function', []);

  // A new track invalidates any finished or running export.
  useEffect(() => {
    abortRef.current?.abort();
    setVideo(null);
    setMessage(null);
    setProgress(null);
  }, [file]);

  const startExport = async () => {
    const controller = new AbortController();
    abortRef.current = controller;
    setVideo(null);
    setMessage(null);
    setProgress(0);
    try {
      const started = performance.now();
      const result = await exportVideo({
        file,
        fileName,
        sampleRate,
        design,
        report,
        aspect,
        quality,
        mark: logoImage(),
        onProgress: setProgress,
        signal: controller.signal,
      });
      setVideo(result.file);
      const secs = Math.round((performance.now() - started) / 1000);
      setMessage(
        `Your video is ready: ${(result.file.size / 1024 / 1024).toFixed(1)} MB, ${result.codecs}, ` +
          (result.method === 'frame-by-frame'
            ? `rendered frame by frame in ${secs} s (no dropped frames).`
            : `recorded in real time in ${secs} s (this browser can't render frame by frame, so a slow computer may drop frames).`)
      );
    } catch (err) {
      if (err instanceof DOMException && err.name === 'AbortError') setMessage('Export cancelled.');
      else setMessage(err instanceof Error ? err.message : 'Could not export the video.');
    } finally {
      setProgress(null);
      abortRef.current = null;
    }
  };

  const exporting = progress !== null;
  const minutes = Math.ceil((report.nf / report.fps + OUTRO_SECONDS) / 60);

  return (
    <section>
      <h2 className="font-display-wide mb-2 text-xl">Visualizer</h2>
      <Stage report={report} audioRef={audioRef} name={fileName.replace(/\.[^.]+$/, '')} design={design} readout />
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <select className={selectClass} value={aspect} disabled={exporting} onChange={(e) => setAspect(e.target.value as Aspect)}>
          <option value="landscape">Landscape 16:9</option>
          <option value="vertical">Vertical 9:16 (Reels, TikTok)</option>
          <option value="square">Square 1:1</option>
        </select>
        <select className={selectClass} value={quality} disabled={exporting} onChange={(e) => setQuality(e.target.value as Quality)}>
          <option value="highest">Highest (1080p, 60 fps)</option>
          <option value="standard">Standard (720p, 30 fps)</option>
        </select>
        {exporting ? (
          <button
            type="button"
            onClick={() => abortRef.current?.abort()}
            className="flex items-center gap-2 rounded-lg border border-[#2e1a5c] px-3 py-2 text-sm hover:bg-[#1f0f45]"
          >
            <X className="h-4 w-4" /> Cancel
          </button>
        ) : (
          <button
            type="button"
            disabled={!canRecord}
            onClick={() => void startExport()}
            className="flex items-center gap-2 rounded-lg bg-[#ff2d95] px-3 py-2 text-sm font-medium text-[#0a0418] hover:bg-[#ff5cae] disabled:opacity-50"
          >
            <Film className="h-4 w-4" /> Export video
          </button>
        )}
        {video && !exporting && (
          <>
            {canShare && (
              <button
                type="button"
                onClick={() => void shareOrDownload(video)}
                className="flex items-center gap-2 rounded-lg border border-[#2e1a5c] px-3 py-2 text-sm hover:bg-[#1f0f45]"
              >
                <Share2 className="h-4 w-4" /> Share
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                const url = URL.createObjectURL(video);
                const a = document.createElement('a');
                a.href = url;
                a.download = video.name;
                a.click();
                setTimeout(() => URL.revokeObjectURL(url), 60_000);
              }}
              className="flex items-center gap-2 rounded-lg border border-[#2e1a5c] px-3 py-2 text-sm hover:bg-[#1f0f45]"
            >
              <Download className="h-4 w-4" /> Download
            </button>
          </>
        )}
      </div>
      {exporting && (
        <div className="mt-3">
          <div className="h-1.5 rounded bg-[#2e1a5c]">
            <div className="h-1.5 rounded bg-[#ff2d95]" style={{ width: `${Math.round((progress ?? 0) * 100)}%` }} />
          </div>
          <div className="mt-1 flex items-center gap-2 text-xs text-[#9a86c2]">
            <LoaderCircle className="h-3 w-3 animate-spin" />
            Rendering your video ({Math.round((progress ?? 0) * 100)}%). Keep this window open. Song plus outro: about {minutes} min of video.
          </div>
        </div>
      )}
      {!canRecord && <div className="mt-2 text-xs text-[#9a86c2]">Video export needs a browser that can encode video, such as Chrome, Edge or Safari.</div>}
      {message && <div className="mt-2 text-sm text-[#9a86c2]">{message}</div>}
      <div className="mt-1 text-xs text-[#9a86c2]">
        Exports end with a {OUTRO_SECONDS}-second "Powered by Seeing Sounds / YeahMel" card. Every frame is rendered at its exact time, so nothing is dropped however long it takes. Audio comes from your original file, in stereo.
      </div>
    </section>
  );
}
