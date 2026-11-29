/// <reference lib="webworker" />
// Runs the math and visual engines off the main thread so long tracks don't
// freeze the UI. Used whenever analysis happens on the device: always in the
// desktop and iOS app, and on the web when the server can't be reached.
import { analyzeAudioSamples } from './mathEngine.ts';
import type { MathEngineAnalysis } from './mathEngine.ts';
import { computeVisualReport } from './visualizerMath.ts';
import type { VisualReport } from './visualizerMath.ts';
import { encodeMonoWav, parseWavBuffer } from './wavParser.ts';
import { PRESETS, renderPreset } from './presetTracks.ts';
import type { PresetId } from './presetTracks.ts';

export type WorkerRequest =
  | { id: number; kind: 'analyze'; wav: ArrayBuffer; fileName: string; hopMs: number }
  | { id: number; kind: 'visual'; wav: ArrayBuffer; fps: number }
  | { id: number; kind: 'preset'; preset: PresetId; fps: number };

export type WorkerResponse =
  | { id: number; ok: true; kind: 'analyze'; result: MathEngineAnalysis }
  | { id: number; ok: true; kind: 'visual'; result: VisualReport }
  | { id: number; ok: true; kind: 'preset'; result: { wav: ArrayBuffer; visual: VisualReport } }
  | { id: number; ok: false; error: string };

const ctx = self as unknown as DedicatedWorkerGlobalScope;

ctx.onmessage = (event: MessageEvent<WorkerRequest>) => {
  const req = event.data;
  let response: WorkerResponse;
  const transfer: Transferable[] = [];
  try {
    if (req.kind === 'preset') {
      // Render a landing-page preset groove and its visual frames.
      const spec = PRESETS.find((p) => p.id === req.preset);
      if (!spec) throw new Error(`Unknown preset: ${req.preset}`);
      const { mono, sr } = renderPreset(spec);
      const wav = encodeMonoWav(mono, sr);
      response = { id: req.id, ok: true, kind: 'preset', result: { wav, visual: computeVisualReport(mono, sr, req.fps) } };
      transfer.push(wav);
    } else {
      const parsed = parseWavBuffer(req.wav);
      response =
        req.kind === 'analyze'
          ? { id: req.id, ok: true, kind: 'analyze', result: analyzeAudioSamples(parsed.mono, parsed.sampleRate, req.fileName, req.hopMs) }
          : { id: req.id, ok: true, kind: 'visual', result: computeVisualReport(parsed.mono, parsed.sampleRate, req.fps) };
    }
  } catch (err) {
    response = { id: req.id, ok: false, error: err instanceof Error ? err.message : 'Audio analysis failed.' };
  }
  ctx.postMessage(response, transfer);
};
