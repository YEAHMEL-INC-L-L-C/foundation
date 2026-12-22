// Measures YeahMel's beat previews for the landing page:
//   src/beats/shapes.json  the loudness shape drawn beside each beat
//   src/beats/hero.json    the hero beat's visual frames, so its preview moves
//                          before any audio is downloaded
// Only numbers are written; the music itself stays on beats.yeahmel.com.
// Run it again when a preview file changes. Needs ffmpeg.
// Usage: npx tsx scripts/measure-beats.ts <folder with the <id>-preview.mp3 files>
import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import path from 'node:path';
import { BEATS, HERO_BEAT } from '../src/beats/catalog.ts';
import { computeVisualReport } from '../src/engine/visualizerMath.ts';

const folder = process.argv[2];
if (!folder) throw new Error('usage: measure-beats.ts <folder with the previews>');
const SR = 22050;
const POINTS = 72;
const outDir = path.join(import.meta.dirname, '../src/beats');

const shapes: Record<string, number[]> = {};
for (const beat of BEATS) {
  const raw = execFileSync(
    'ffmpeg',
    ['-v', 'error', '-i', path.join(folder, `${beat.id}-preview.mp3`), '-ac', '1', '-ar', String(SR), '-f', 'f32le', '-'],
    { maxBuffer: 1 << 28 }
  );
  const mono = new Float32Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength));

  // Loudness per slice in dB, over the beat's own loudest 24 dB, as 0..100.
  const slice = mono.length / POINTS;
  const db = Array.from({ length: POINTS }, (_, p) => {
    const part = mono.subarray(Math.floor(p * slice), Math.floor((p + 1) * slice));
    return 10 * Math.log10(part.reduce((sum, v) => sum + v * v, 0) / part.length + 1e-12);
  });
  const top = Math.max(...db);
  shapes[beat.id] = db.map((v) => Math.round(100 * Math.max(0, 1 + (v - top) / 24)));

  if (beat.id === HERO_BEAT.id) {
    const { fps, nf, signals, spectrum } = computeVisualReport(mono, SR);
    const r2 = (values: number[]) => values.map((v) => Math.round(v * 100) / 100);
    const { bass, vox, high, hit, energy } = signals;
    const kept = { bass: r2(bass), vox: r2(vox), high: r2(high), hit: r2(hit), energy: r2(energy) };
    writeFileSync(path.join(outDir, 'hero.json'), JSON.stringify({ fps, nf, signals: kept, spectrum }) + '\n');
  }
}
const lines = Object.entries(shapes).map(([id, points]) => `  ${JSON.stringify(id)}: ${JSON.stringify(points)}`);
writeFileSync(path.join(outDir, 'shapes.json'), `{\n${lines.join(',\n')}\n}\n`);
console.log(`Measured ${BEATS.length} beats.`);
