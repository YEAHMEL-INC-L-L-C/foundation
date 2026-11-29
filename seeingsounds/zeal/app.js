// ZEAL launch page: plays the tracks from ./audio/ and draws a stage that
// reacts to the music through the Web Audio API.
//
// Audio files live in ./audio/ as "<NN> - <TITLE>.<ext>". Streaming copies
// (.m4a, then .mp3) are tried first; a .wav with the same name also works.
// If no file is there yet, the stage shows a preview of the track's motion.
import '@fontsource/bungee';
import '@fontsource-variable/archivo/wdth.css';

const AUDIO_DIR = './audio/';
const EXTENSIONS = ['m4a', 'mp3', 'wav'];

const PALETTE = { red: '#fc0114', pink: '#fc0471', yellow: '#fac814', teal: '#01a99e', green: '#04a053' };
const INK = '#0a0a0a';
const PAPER = '#ffffff';

// Motion pairing rule: slow, ambient or reflective -> particles or rings;
// heavy, bouncy or high-drive -> bars, bursts or cuts.
const MODES = {
  particles: { label: 'Drifting particles', group: 'calm' },
  rings: { label: 'Breathing rings', group: 'calm' },
  bars: { label: 'Sharp bars', group: 'drive' },
  bursts: { label: 'Radial bursts', group: 'drive' },
  cuts: { label: 'Beat-locked cuts', group: 'drive' },
  'bars-cuts': { label: 'Sharp bars + beat-locked cuts', group: 'drive' },
  auto: { label: 'Motion picked as it plays', group: null },
};

// The ZEAL tracklist in order. Tracks without a title are not shown until
// their title is filled in. "auto" picks a mode from the track's measured
// energy and beat rate during the first seconds of playback.
const TRACKS = [
  { n: 1, title: 'EACH ONE', mode: 'particles', launch: true, accent: PALETTE.teal },
  { n: 2, title: 'LIT FA THE NIGHT', mode: 'cuts', launch: true, accent: PALETTE.red },
  { n: 3, title: null, mode: 'auto' },
  { n: 4, title: 'GDB', feat: 'feat. HOODIE BK', mode: 'bars', launch: true, accent: PALETTE.yellow },
  { n: 5, title: null, mode: 'auto' },
  { n: 6, title: null, mode: 'auto' },
  { n: 7, title: null, mode: 'auto' },
  { n: 8, title: null, mode: 'auto' },
  { n: 9, title: null, mode: 'auto' },
  { n: 10, title: 'JUST CHATTIN’ 3', mode: 'bursts', launch: true, accent: PALETTE.pink },
  { n: 11, title: 'CUTTIN TIES', mode: 'bars-cuts', launch: true, accent: PALETTE.green },
  { n: 12, title: 'WHAT IT TOOK', mode: 'bursts', launch: true, accent: PALETTE.yellow },
  { n: 13, title: null, mode: 'auto' },
  // Measured at 150 BPM with a dense, driving beat: high-drive.
  { n: 14, title: 'BAD THINGS', mode: 'cuts', accent: PALETTE.red },
];

const pad2 = (n) => String(n).padStart(2, '0');
const fileBase = (t) => `${pad2(t.n)} - ${t.title}${t.feat ? ` (${t.feat})` : ''}`;
const displayTitle = (t) => t.title;
const tracks = TRACKS.filter((t) => t.title).map((t, i) => ({ ...t, accent: t.accent ?? Object.values(PALETTE)[i % 5] }));

// Cut-out layers of the ZEAL cover, loaded from ./art/<name>.webp (or .png)
// when present. They build the cover collage in the hero and appear as
// collage pieces on the stage. Missing layers are skipped.
const ART_DIR = './art/';
const ART = [
  'sky-1', 'sky-2', 'sky-3', 'swirls', 'fireworks-wave', 'plaster-edge',
  'cards-a', 'cards-b', 'clouds-etched', 'mushrooms', 'lilies', 'roses-a', 'roses-b',
  'hands', 'crown', 'mouth', 'globe-cold', 'cross', 'bullets', 'parental-advisory',
];
// Layers that work as stage cut-outs: ink drawings and the bold colour pieces.
const STAGE_ART = ['crown', 'cross', 'hands', 'mouth', 'globe-cold', 'bullets', 'cards-b', 'mushrooms', 'lilies', 'clouds-etched'];
const artImages = {};

// ---------------------------------------------------------------- elements
const $ = (id) => document.getElementById(id);
const audio = $('audio');
const canvas = $('stage');
const ctx = canvas.getContext('2d');
const stageNote = $('stageNote');
const playBtn = $('playBtn');
const seek = $('seek');
const timeEl = $('time');
const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;

let current = 0;
let available = false; // whether the current track's audio loaded
let audioCtx = null;
let analyser = null;
let freq = null;
let seeking = false;

// --------------------------------------------------------------- the lists
function modeOf(t) {
  return t.mode === 'auto' && t.autoMode ? t.autoMode : t.mode;
}
function modeLabel(t) {
  if (t.mode === 'auto') return t.autoMode ? `${MODES[t.autoMode].label} (picked)` : MODES.auto.label;
  return MODES[t.mode].label;
}

function renderLists() {
  const grid = $('lineupGrid');
  grid.innerHTML = '';
  for (const t of tracks.filter((x) => x.launch)) {
    const card = document.createElement('button');
    card.type = 'button';
    card.className = 'card';
    card.style.setProperty('--accent', t.accent);
    card.dataset.n = String(t.n);
    card.innerHTML = `
      <span class="card-num">#${pad2(t.n)}</span>
      <span class="card-title"></span>
      ${t.feat ? '<span class="card-feat"></span>' : ''}
      <span class="card-foot"><span class="tag"></span><span class="card-play"></span></span>`;
    card.querySelector('.card-title').textContent = displayTitle(t);
    if (t.feat) card.querySelector('.card-feat').textContent = t.feat;
    card.querySelector('.tag').textContent = modeLabel(t);
    card.addEventListener('click', () => select(tracks.indexOf(t), true));
    grid.appendChild(card);
  }

  const list = $('trackList');
  list.innerHTML = '';
  for (const t of tracks) {
    const li = document.createElement('li');
    li.className = 'row';
    li.dataset.n = String(t.n);
    li.innerHTML = `<button class="row-btn" type="button"><span class="row-num">${pad2(t.n)}</span><span class="row-title"></span><span class="row-mode"></span></button>`;
    const title = li.querySelector('.row-title');
    title.textContent = displayTitle(t);
    if (t.feat) {
      const small = document.createElement('small');
      small.textContent = t.feat;
      title.appendChild(small);
    }
    if (t.launch) {
      const star = document.createElement('span');
      star.className = 'star';
      star.textContent = 'LAUNCH';
      title.appendChild(star);
    }
    li.querySelector('.row-mode').textContent = modeLabel(t);
    li.querySelector('.row-btn').addEventListener('click', () => select(tracks.indexOf(t), true));
    list.appendChild(li);
  }
  applyFilter(activeFilter);
  markActive();
}

let activeFilter = 'all';
function applyFilter(filter) {
  activeFilter = filter;
  for (const chip of document.querySelectorAll('.chip')) {
    const on = chip.dataset.filter === filter;
    chip.classList.toggle('is-on', on);
    chip.setAttribute('aria-pressed', String(on));
  }
  for (const row of document.querySelectorAll('.row')) {
    const t = tracks.find((x) => String(x.n) === row.dataset.n);
    const group = MODES[modeOf(t)].group;
    row.hidden = filter !== 'all' && group !== filter;
  }
}
for (const chip of document.querySelectorAll('.chip')) chip.addEventListener('click', () => applyFilter(chip.dataset.filter));

function markActive() {
  const n = String(tracks[current].n);
  for (const el of document.querySelectorAll('.card, .row')) el.classList.toggle('is-active', el.dataset.n === n);
}

function updateNowPlaying() {
  const t = tracks[current];
  $('nowNum').textContent = `#${pad2(t.n)}`;
  $('nowTitle').textContent = t.feat ? `${displayTitle(t)} (${t.feat})` : displayTitle(t);
  $('nowMode').textContent = modeLabel(t);
  $('nowMode').style.borderColor = t.accent;
  if ('mediaSession' in navigator) {
    navigator.mediaSession.metadata = new MediaMetadata({ title: displayTitle(t), artist: 'YeahMel', album: 'ZEAL' });
  }
}

// ------------------------------------------------------------- audio files
let loadToken = 0;

// Point the player at a track, trying each file type in turn. With `play`,
// playback starts right away (inside the tap, as iPhones require) and
// continues on the next file type if one is missing. Resolves whether audio
// was found.
function loadTrack(index, play = false) {
  const t = tracks[index];
  const token = ++loadToken;
  available = false;
  stageNote.textContent = '';
  let attempt = 0;
  return new Promise((resolve) => {
    const tryNext = () => {
      if (token !== loadToken) return resolve(false);
      if (attempt >= EXTENSIONS.length) {
        audio.removeAttribute('src');
        audio.load();
        stageNote.textContent = `The audio for #${pad2(t.n)} isn't uploaded yet. Here's a preview of its motion.`;
        resolve(false);
        return;
      }
      const url = AUDIO_DIR + encodeURIComponent(`${fileBase(t)}.${EXTENSIONS[attempt++]}`);
      const onOk = () => {
        cleanup();
        if (token !== loadToken) return resolve(false);
        available = true;
        resolve(true);
      };
      const onErr = () => {
        cleanup();
        tryNext();
      };
      const cleanup = () => {
        audio.removeEventListener('loadedmetadata', onOk);
        audio.removeEventListener('error', onErr);
      };
      audio.addEventListener('loadedmetadata', onOk);
      audio.addEventListener('error', onErr);
      audio.src = url;
      if (play) audio.play().catch(() => {});
      else audio.load();
    };
    tryNext();
  });
}

function ensureAudioGraph() {
  const AC = window.AudioContext || window.webkitAudioContext;
  if (!audioCtx) {
    audioCtx = new AC();
    const src = audioCtx.createMediaElementSource(audio);
    analyser = audioCtx.createAnalyser();
    analyser.fftSize = 2048;
    analyser.smoothingTimeConstant = 0.6;
    freq = new Uint8Array(analyser.frequencyBinCount);
    src.connect(analyser);
    analyser.connect(audioCtx.destination);
  }
  // Resume inside the tap, before anything awaits.
  if (audioCtx.state === 'suspended') audioCtx.resume();
}

let previewPlaying = false;
async function select(index, autoplay) {
  current = (index + tracks.length) % tracks.length;
  resetMotion();
  updateNowPlaying();
  markActive();
  seek.value = '0';
  timeEl.textContent = '0:00';
  previewPlaying = false;
  if (autoplay) ensureAudioGraph();
  const ok = await loadTrack(current, autoplay);
  if (autoplay && !ok) previewPlaying = true;
  updatePlayButton();
}

function togglePlay() {
  ensureAudioGraph();
  if (!available) {
    previewPlaying = !previewPlaying;
    updatePlayButton();
    return;
  }
  if (audio.paused) audio.play().catch(() => {});
  else audio.pause();
  updatePlayButton();
}

function isPlaying() {
  return available ? !audio.paused : previewPlaying;
}
function updatePlayButton() {
  const playing = isPlaying();
  playBtn.innerHTML = playing ? '&#10074;&#10074;' : '&#9654;';
  playBtn.setAttribute('aria-label', playing ? 'Pause' : 'Play');
}

const fmt = (s) => (Number.isFinite(s) ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}` : '0:00');

playBtn.addEventListener('click', togglePlay);
$('prevBtn').addEventListener('click', () => select(current - 1, true));
$('nextBtn').addEventListener('click', () => select(current + 1, true));
$('playFirst').addEventListener('click', () => {
  select(0, true);
  canvas.scrollIntoView({ behavior: reduceMotion ? 'auto' : 'smooth', block: 'center' });
});
audio.addEventListener('play', updatePlayButton);
audio.addEventListener('pause', updatePlayButton);
audio.addEventListener('ended', () => select(current + 1, true));
audio.addEventListener('timeupdate', () => {
  if (!seeking && audio.duration) seek.value = String(Math.round((audio.currentTime / audio.duration) * 1000));
  timeEl.textContent = fmt(audio.currentTime);
});
seek.addEventListener('input', () => {
  seeking = true;
  if (audio.duration) timeEl.textContent = fmt((Number(seek.value) / 1000) * audio.duration);
});
seek.addEventListener('change', () => {
  if (audio.duration) audio.currentTime = (Number(seek.value) / 1000) * audio.duration;
  seeking = false;
});
if ('mediaSession' in navigator) {
  navigator.mediaSession.setActionHandler('previoustrack', () => select(current - 1, true));
  navigator.mediaSession.setActionHandler('nexttrack', () => select(current + 1, true));
}

function loadArtLayer(name) {
  return new Promise((resolve) => {
    const exts = ['webp', 'png'];
    const img = new Image();
    img.decoding = 'async';
    img.alt = '';
    img.className = `layer l-${name}`;
    const tryNext = () => {
      const ext = exts.shift();
      if (!ext) return resolve(null);
      img.src = `${ART_DIR}${name}.${ext}`;
    };
    img.onload = () => resolve(img);
    img.onerror = tryNext;
    tryNext();
  });
}

async function loadArt() {
  const loaded = await Promise.all(ART.map(loadArtLayer));
  const collage = $('collage');
  loaded.forEach((img, i) => {
    if (!img) return;
    artImages[ART[i]] = img;
    if (ART[i] !== 'cards-b') collage.appendChild(img.cloneNode());
  });
  if (Object.keys(artImages).length >= 3) $('cover').classList.add('has-collage');
}

// Cover art: show zeal-cover.jpg when it exists, the cut-out collage otherwise.
const coverImg = $('coverImg');
coverImg.addEventListener('load', () => {
  coverImg.hidden = false;
  $('cover').classList.add('has-art');
});

// ------------------------------------------------------------ the analysis
// Smoothed band levels (0..1) and a beat detector on the low end.
const level = { bass: 0, mid: 0, high: 0, energy: 0 };
const fluxHistory = [];
let lastBass = 0;
let lastBeatAt = -1;
let beatCount = 0;
let beatPulse = 0; // decays after each beat
const autoStats = { frames: 0, energy: 0, beats: 0, started: 0 };

function resetMotion() {
  fluxHistory.length = 0;
  lastBeatAt = -1;
  beatCount = 0;
  beatPulse = 0;
  autoStats.frames = 0;
  autoStats.energy = 0;
  autoStats.beats = 0;
  autoStats.started = performance.now();
}

function bandAvg(lo, hi) {
  const nyquist = audioCtx.sampleRate / 2;
  const a = Math.max(1, Math.floor((lo / nyquist) * freq.length));
  const b = Math.min(freq.length - 1, Math.ceil((hi / nyquist) * freq.length));
  let sum = 0;
  for (let i = a; i <= b; i++) sum += freq[i];
  return sum / ((b - a + 1) * 255);
}

const ease = (cur, target, up, down) => cur + (target - cur) * (target > cur ? up : down);

function analyse(now) {
  let bass, mid, high;
  if (available && analyser && !audio.paused) {
    analyser.getByteFrequencyData(freq);
    bass = bandAvg(30, 150);
    mid = bandAvg(300, 3000);
    high = bandAvg(5000, 12000);
  } else if (!available && previewPlaying) {
    // Preview: a steady 100 BPM pulse so the motion can be seen.
    const beat = (now / 600) % 1;
    bass = 0.25 + 0.6 * Math.exp(-beat * 6);
    mid = 0.35 + 0.15 * Math.sin(now / 900);
    high = 0.2 + 0.15 * Math.sin(now / 370);
  } else {
    bass = mid = high = 0;
  }
  level.bass = ease(level.bass, bass, 0.6, 0.12);
  level.mid = ease(level.mid, mid, 0.4, 0.1);
  level.high = ease(level.high, high, 0.5, 0.15);
  level.energy = ease(level.energy, (bass + mid + high) / 3, 0.3, 0.05);

  // Beat: low-end rise well above its recent average, at most ~3.5 per second.
  const flux = Math.max(0, bass - lastBass);
  lastBass = bass;
  fluxHistory.push(flux);
  if (fluxHistory.length > 45) fluxHistory.shift();
  const mean = fluxHistory.reduce((s, v) => s + v, 0) / fluxHistory.length;
  const varc = fluxHistory.reduce((s, v) => s + (v - mean) ** 2, 0) / fluxHistory.length;
  const isBeat = flux > mean + 1.6 * Math.sqrt(varc) && flux > 0.02 && now - lastBeatAt > 280;
  if (isBeat) {
    lastBeatAt = now;
    beatCount++;
    beatPulse = 1;
  }
  beatPulse *= 0.9;

  // Auto mode: after ~6 s of real playback, pick a motion from the numbers.
  const t = tracks[current];
  if (t.mode === 'auto' && !t.autoMode && available && !audio.paused) {
    autoStats.frames++;
    autoStats.energy += level.energy;
    if (isBeat) autoStats.beats++;
    if (now - autoStats.started > 6000 && autoStats.frames > 120) {
      const beatsPerSec = autoStats.beats / ((now - autoStats.started) / 1000);
      const avgEnergy = autoStats.energy / autoStats.frames;
      const drive = beatsPerSec > 1.5 && avgEnergy > 0.18;
      t.autoMode = drive ? (beatsPerSec > 2.2 ? 'cuts' : 'bursts') : avgEnergy > 0.12 ? 'rings' : 'particles';
      renderLists();
      updateNowPlaying();
    }
  }
  return isBeat;
}

// The stage is drawn like the ZEAL cover: black ink on white paper, with
// pops of colour.
// ---------------------------------------------------------------- drawing
let W = 0;
let H = 0;
function resize() {
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const w = Math.round(canvas.clientWidth * dpr);
  const h = Math.round(canvas.clientHeight * dpr);
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  W = w;
  H = h;
}

// Deterministic pseudo-random numbers, so the same beat draws the same cut.
// (mulberry32: neighbouring seeds give unrelated sequences.)
function seeded(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let z = s;
    z = Math.imul(z ^ (z >>> 15), z | 1);
    z ^= z + Math.imul(z ^ (z >>> 7), z | 61);
    return ((z ^ (z >>> 14)) >>> 0) / 4294967296;
  };
}

const particles = Array.from({ length: 170 }, (_, i) => {
  const r = seeded(i + 1);
  return { x: r(), y: r(), z: 0.3 + r() * 0.7, phase: r() * Math.PI * 2, accent: r() < 0.16 };
});

function drawParticles(t, accent) {
  ctx.fillStyle = 'rgba(255, 255, 255, 0.28)';
  ctx.fillRect(0, 0, W, H);
  const m = Math.min(W, H);
  const speed = reduceMotion ? 0.2 : 1;
  for (const p of particles) {
    const drift = t * 0.00003 * speed * (0.5 + p.z);
    const x = ((p.x + drift + 0.02 * Math.sin(t * 0.0004 + p.phase)) % 1) * W;
    const y = ((p.y + 0.03 * Math.sin(t * 0.0003 * p.z + p.phase)) % 1 + 1) % 1 * H;
    const size = m * (0.002 + 0.006 * p.z) * (1 + level.mid * 2.4 + beatPulse * 0.6);
    ctx.fillStyle = p.accent ? accent : `rgba(10, 10, 10, ${0.35 + 0.65 * p.z})`;
    ctx.beginPath();
    ctx.arc(x, y, size, 0, Math.PI * 2);
    ctx.fill();
  }
}

function drawRings(t, accent) {
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, W, H);
  const m = Math.min(W, H);
  const cx = W / 2;
  const cy = H / 2;
  for (let k = 7; k >= 1; k--) {
    const breathe = 1 + 0.18 * level.bass * Math.sin(t * 0.0012 - k * 0.6) + 0.12 * level.bass;
    const r = (k / 7) * m * 0.46 * breathe;
    ctx.strokeStyle = k % 3 === 0 ? accent : INK;
    ctx.globalAlpha = 0.35 + 0.65 * (k / 7);
    ctx.lineWidth = m * (0.004 + 0.01 * level.mid);
    ctx.beginPath();
    ctx.arc(cx, cy, r, 0, Math.PI * 2);
    ctx.stroke();
  }
  ctx.globalAlpha = 1;
}

function spectrumAt(i, count) {
  if (available && freq) {
    // Log-spaced bins from ~40 Hz to ~12 kHz.
    const nyquist = audioCtx.sampleRate / 2;
    const f = 40 * Math.pow(12000 / 40, i / count);
    const bin = Math.min(freq.length - 1, Math.round((f / nyquist) * freq.length));
    return freq[bin] / 255;
  }
  return 0.25 + 0.35 * Math.abs(Math.sin(i * 0.7 + performance.now() / 300)) * (0.4 + level.bass);
}

function drawBars(t, accent, clear = true) {
  if (clear) {
    ctx.fillStyle = PAPER;
    ctx.fillRect(0, 0, W, H);
  }
  const count = W < 700 ? 28 : 48;
  const gap = W * 0.006;
  const bw = (W * 0.86 - gap * (count - 1)) / count;
  const x0 = W * 0.07;
  const base = H * 0.86;
  const skew = bw * 0.35;
  for (let i = 0; i < count; i++) {
    const v = spectrumAt(i, count);
    const h = Math.max(H * 0.02, v * H * 0.72);
    const x = x0 + i * (bw + gap);
    ctx.fillStyle = INK;
    ctx.beginPath();
    ctx.moveTo(x, base);
    ctx.lineTo(x + bw, base);
    ctx.lineTo(x + bw + skew, base - h);
    ctx.lineTo(x + skew, base - h);
    ctx.closePath();
    ctx.fill();
    // Pop-colour cap on the loudest bars.
    if (v > 0.55) {
      ctx.fillStyle = accent;
      ctx.fillRect(x + skew, base - h - H * 0.018, bw, H * 0.012);
    }
  }
  ctx.fillStyle = INK;
  ctx.fillRect(W * 0.05, base + H * 0.012, W * 0.9, Math.max(2, H * 0.006));
}

const bursts = [];
function drawBursts(t, accent, beat) {
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, W, H);
  const m = Math.min(W, H);
  const cx = W / 2;
  const cy = H / 2;
  if (beat && !reduceMotion) bursts.push({ at: t, color: beatCount % 2 ? accent : INK, rot: (beatCount * 0.37) % (Math.PI * 2) });
  while (bursts.length && t - bursts[0].at > 700) bursts.shift();
  // Steady spokes from the spectrum.
  const spokes = 40;
  ctx.lineCap = 'butt';
  for (let i = 0; i < spokes; i++) {
    const a = (i / spokes) * Math.PI * 2 + t * 0.00015;
    const v = spectrumAt(i % 24, 24);
    const len = m * (0.08 + 0.32 * v);
    ctx.strokeStyle = i % 5 === 0 ? accent : 'rgba(10, 10, 10, 0.85)';
    ctx.lineWidth = m * 0.006;
    ctx.beginPath();
    ctx.moveTo(cx + Math.cos(a) * m * 0.07, cy + Math.sin(a) * m * 0.07);
    ctx.lineTo(cx + Math.cos(a) * (m * 0.07 + len), cy + Math.sin(a) * (m * 0.07 + len));
    ctx.stroke();
  }
  // Bursts on beats: wedges flying out and fading.
  for (const b of bursts) {
    const p = (t - b.at) / 700;
    ctx.fillStyle = b.color;
    ctx.globalAlpha = 1 - p;
    for (let i = 0; i < 12; i++) {
      const a = b.rot + (i / 12) * Math.PI * 2;
      const r0 = m * (0.1 + 0.55 * p);
      const r1 = r0 + m * 0.08;
      const w = 0.05;
      ctx.beginPath();
      ctx.moveTo(cx + Math.cos(a - w) * r0, cy + Math.sin(a - w) * r0);
      ctx.lineTo(cx + Math.cos(a) * r1, cy + Math.sin(a) * r1);
      ctx.lineTo(cx + Math.cos(a + w) * r0, cy + Math.sin(a + w) * r0);
      ctx.closePath();
      ctx.fill();
    }
  }
  ctx.globalAlpha = 1;
  const crown = artImages.crown;
  if (crown) {
    // The cover's crown hops on the kick.
    const h = m * (0.2 + 0.05 * level.bass);
    const w = (h * crown.naturalWidth) / crown.naturalHeight;
    ctx.fillStyle = PAPER;
    ctx.beginPath();
    ctx.arc(cx, cy, m * 0.13, 0, Math.PI * 2);
    ctx.fill();
    ctx.drawImage(crown, cx - w / 2, cy - h / 2 - m * 0.06 * beatPulse, w, h);
  } else {
    ctx.fillStyle = INK;
    ctx.beginPath();
    ctx.arc(cx, cy, m * (0.05 + 0.03 * level.bass + 0.02 * beatPulse), 0, Math.PI * 2);
    ctx.fill();
  }
}

function halftone(x, y, w, h, color, step) {
  ctx.fillStyle = color;
  for (let yy = y + step / 2; yy < y + h; yy += step) {
    for (let xx = x + step / 2; xx < x + w; xx += step) {
      ctx.beginPath();
      ctx.arc(xx, yy, step * 0.28, 0, Math.PI * 2);
      ctx.fill();
    }
  }
}

function drawCuts(t, accent, dim = false) {
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, W, H);
  // A new collage composition on each beat (every other beat with reduced motion).
  const scene = reduceMotion ? Math.floor(beatCount / 2) : beatCount;
  const r = seeded(scene * 7919 + tracks[current].n);
  const m = Math.min(W, H);
  const pieces = 3 + Math.floor(r() * 3);
  ctx.save();
  if (dim) ctx.globalAlpha = 0.45;
  for (let k = 0; k < pieces; k++) {
    const w = W * (0.18 + r() * 0.35);
    const h = H * (0.18 + r() * 0.45);
    const x = r() * (W - w);
    const y = r() * (H - h);
    const rot = (r() - 0.5) * 0.25;
    const kind = Math.floor(r() * 4);
    const grow = 1 + 0.05 * level.bass + 0.04 * beatPulse;
    ctx.save();
    ctx.translate(x + w / 2, y + h / 2);
    ctx.rotate(rot);
    ctx.scale(grow, grow);
    ctx.translate(-w / 2, -h / 2);
    if (kind === 0) {
      ctx.fillStyle = INK;
      ctx.fillRect(0, 0, w, h);
      halftone(0, 0, w, h, PAPER, m * 0.03);
    } else if (kind === 1) {
      ctx.fillStyle = accent;
      ctx.fillRect(0, 0, w, h);
    } else if (kind === 2) {
      ctx.fillStyle = INK;
      for (let s = 0; s < h; s += m * 0.04) ctx.fillRect(0, s, w, m * 0.018);
    } else {
      ctx.fillStyle = INK;
      ctx.beginPath();
      ctx.ellipse(w / 2, h / 2, w / 2, h / 2, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = PAPER;
      ctx.beginPath();
      ctx.ellipse(w / 2, h / 2, w * 0.28, h * 0.28, 0, 0, Math.PI * 2);
      ctx.fill();
    }
    // Ink outline around each cut-out.
    ctx.strokeStyle = INK;
    ctx.lineWidth = m * 0.008;
    ctx.strokeRect(0, 0, w, h);
    ctx.restore();
  }
  ctx.restore();
  // The cover's own cut-outs join the collage on each beat.
  const sprites = STAGE_ART.filter((n) => artImages[n]);
  if (sprites.length) {
    const count = Math.min(sprites.length, 1 + Math.floor(r() * 2));
    const pool = [...sprites];
    for (let k = 0; k < count; k++) {
      const img = artImages[pool.splice(Math.floor(r() * pool.length), 1)[0]];
      const h = H * (0.35 + r() * 0.3) * (1 + 0.06 * level.bass + 0.05 * beatPulse);
      const w = (h * img.naturalWidth) / img.naturalHeight;
      const x = r() * Math.max(1, W - w);
      const y = r() * Math.max(1, H - h);
      ctx.save();
      if (dim) ctx.globalAlpha = 0.55;
      ctx.translate(x + w / 2, y + h / 2);
      ctx.rotate((r() - 0.5) * 0.4);
      ctx.drawImage(img, -w / 2, -h / 2, w, h);
      ctx.restore();
    }
  }
}

function frame(now) {
  resize();
  const beat = analyse(now);
  const t = tracks[current];
  const accent = t.accent;
  // Until an auto track has picked its motion, it breathes.
  const mode = modeOf(t) === 'auto' ? 'rings' : modeOf(t);
  switch (mode) {
    case 'particles':
      drawParticles(now, accent);
      break;
    case 'rings':
      drawRings(now, accent);
      break;
    case 'bars':
      drawBars(now, accent);
      break;
    case 'bursts':
      drawBursts(now, accent, beat);
      break;
    case 'cuts':
      drawCuts(now, accent);
      break;
    case 'bars-cuts':
      drawCuts(now, accent, true);
      drawBars(now, accent, false);
      break;
  }
  requestAnimationFrame(frame);
}

// -------------------------------------------------------------------- start
loadArt();
renderLists();
updateNowPlaying();
resetMotion();
loadTrack(0).then(updatePlayButton);
requestAnimationFrame(frame);
