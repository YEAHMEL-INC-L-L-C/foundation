// The music built into the app: YeahMel's own beats, the same 45-second
// previews that play on beats.yeahmel.com. The app loads them from there, so
// no audio lives in this repository and a new preview file on the beats site
// is picked up here without a deploy.
import type { VisualSource } from '../engine/visualizerMath.ts';

export const BEATS_SITE = 'https://beats.yeahmel.com';

export interface Beat {
  /** Names the preview file on the beats site. */
  id: string;
  title: string;
  bpm: number;
  key: string;
}

/** Titles, tempos and keys as listed on beats.yeahmel.com (its data/beats.js). */
export const BEATS: Beat[] = [
  { id: 'ereoigo', title: 'EREOIGO', bpm: 160, key: 'C# minor' },
  { id: 'cashbuddy', title: 'CASHBUDDY', bpm: 170, key: 'F# minor' },
  { id: 'belikethat', title: 'BELIKETHAT', bpm: 117, key: 'B minor' },
  { id: 'letsgo', title: 'LETSGO', bpm: 172, key: 'E minor' },
  { id: 'symetric', title: 'SYMETRIC', bpm: 140, key: 'A minor' },
  { id: 'send-help', title: 'SEND HELP', bpm: 135, key: 'A minor' },
  { id: 'oldways', title: 'OLDWAYS', bpm: 162, key: 'G minor' },
  { id: 'latenights', title: 'LATENIGHTS', bpm: 172, key: 'F minor' },
  { id: 'wellshit', title: 'WELLSH*T', bpm: 140, key: 'E major' },
];

/** Opens the page and plays from the Launch buttons. */
export const HERO_BEAT = BEATS[0];

/** Where a beat's 45-second preview plays from. */
export const previewUrl = (beat: Beat) => `${BEATS_SITE}/assets/audio/${beat.id}-preview.mp3`;

const previews = new WeakSet<File>();

/** Whether a file came from fetchBeat rather than from the visitor. */
export const isPreview = (file: File) => previews.has(file);

/** Download a beat's preview, named after the beat so the title shows on screen. */
export async function fetchBeat(beat: Beat, signal?: AbortSignal): Promise<File> {
  const failed = `${beat.title} didn't load. Check your connection and try again.`;
  let audio: ArrayBuffer;
  try {
    const res = await fetch(previewUrl(beat), { signal });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    audio = await res.arrayBuffer();
  } catch {
    throw new Error(failed);
  }
  const file = new File([audio], `${beat.title}.mp3`, { type: 'audio/mpeg' });
  previews.add(file);
  return file;
}

/** The hero beat's measured frames, made by scripts/measure-beats.ts. */
export async function loadHeroVisual(): Promise<VisualSource> {
  const url = (await import('./hero.json?url')).default;
  return (await (await fetch(url)).json()) as VisualSource;
}
