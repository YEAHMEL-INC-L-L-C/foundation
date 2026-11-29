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

// The ZEAL tracklist in order, with the motion each track's energy calls for.
// A track without a title is not shown; "auto" picks a mode from the
// track's measured energy and beat rate during its first seconds.
const TRACKS = [
  { n: 1, title: 'EACH ONE', mode: 'particles', launch: true, accent: PALETTE.teal },
  { n: 2, title: 'LIT FA THE NIGHT', mode: 'cuts', launch: true, accent: PALETTE.red },
  { n: 3, title: 'WE LIKE TO PARTY', mode: 'cuts' }, // high-energy party
  { n: 4, title: 'GDB', feat: 'feat. HOODIE BK', mode: 'bars', launch: true, accent: PALETTE.yellow },
  { n: 5, title: 'IDK ABOUT YOU', mode: 'bars' }, // heavy sub-bass, gritty bounce
  { n: 6, title: "AIN'T SHIT CHANGED", mode: 'bars' }, // swagger
  { n: 7, title: 'A.M.', feat: 'feat. GODXENO', mode: 'bursts' }, // dark, melodic bounce
  { n: 8, title: "SUM' DIFFERENT", mode: 'particles' }, // moody, late-night
  { n: 9, title: 'ONE THING', feat: 'feat. HOODIE BK', mode: 'rings' }, // reflective, soulful
  { n: 10, title: 'JUST CHATTIN’ 3', mode: 'bursts', launch: true, accent: PALETTE.pink, focal: 'TOUNGE' },
  { n: 11, title: 'CUTTIN TIES', mode: 'bars-cuts', launch: true, accent: PALETTE.green },
  { n: 12, title: 'WHAT IT TOOK', mode: 'bursts', launch: true, accent: PALETTE.yellow, focal: 'WORLD_ON_FIRE' },
  { n: 13, title: 'SOUTH HIGH', mode: 'rings' }, // deep, heavy, candid
  { n: 14, title: 'BAD THINGS', mode: 'particles', accent: PALETTE.red }, // stripped-back closer
];

const pad2 = (n) => String(n).padStart(2, '0');
const fileBase = (t) => `${pad2(t.n)} - ${t.title}${t.feat ? ` (${t.feat})` : ''}`;
const displayTitle = (t) => t.title;
const tracks = TRACKS.filter((t) => t.title).map((t, i) => ({ ...t, accent: t.accent ?? Object.values(PALETTE)[i % 5] }));

// Cut-out layers of the ZEAL cover, from ./art/:
//   art/Full_Canvas/  cover-sized transparent layers, each piece in place:
//                     stacked, they rebuild the cover in the hero.
//   art/Cropped/      the same pieces trimmed: used on the stage, and in the
//                     collage for pieces whose full-canvas file isn't
//                     exactly cover-sized (some exports include overhang).
// (art/PREVIEW.jpg, a contact sheet of the layers, isn't used.)
// Pieces are matched to the names below ignoring case, spaces and dashes
// (so "Piece of Sky 2.png" is PIECE_OF_SKY_2); files with other names are
// still used, as extra collage layers or extra stage cut-outs. Loose files
// at the root of art/ and the prepared pack's lower-case names also work.
// JPGs have no transparency, so they are blended with "multiply": their
// white paper drops out on the white stage and collage. Anything missing is
// skipped. Listed back to front, as stacked in the hero collage.
const ART_DIR = './art/';
const ART_EXTS = ['png', 'webp', 'jpg', 'jpeg'];
const ART_LAYERS = [
  { key: 'BACKGROUND', alias: 'background', role: 'background' },
  { key: 'BACKGROUND_2', alias: 'background-2', role: 'background' },
  { key: 'PIECE_OF_SKY_3', alias: 'sky-3', role: 'sky' }, // cloudy sky, top left
  { key: 'PIECE_OF_SKY', alias: 'sky-1', role: 'sky' }, // blue sky, top centre
  { key: 'PIECE_OF_SKY_2', alias: 'sky-2', role: 'sky' }, // clouds and blue, top right
  { key: 'PIECE_OF_SKY_4', alias: 'swirls', role: 'sky' }, // blue wave swirls, top left
  { key: 'BLUE_WAVE', alias: 'fireworks-wave', role: 'sky' }, // torn fireworks and wave strip, left
  { key: 'WATER_WAVE', alias: 'plaster-edge', role: 'sky' }, // torn rope/plaster edge, right
  { key: 'CARDS', alias: 'cards-a', role: 'piece' },
  { key: 'CARDS_2', alias: 'cards-b', role: 'piece' },
  { key: 'CLOUDS', alias: 'clouds-etched', role: 'piece' },
  { key: 'MUSHROOMS', alias: 'mushrooms', role: 'stamp' },
  { key: 'FLOWERS', alias: 'lilies', role: 'piece' },
  { key: 'ROSES', alias: 'roses-a', role: 'border' },
  { key: 'ROSES_2', alias: 'roses-b', role: 'border' },
  { key: 'HANDS', alias: 'hands', role: 'ink' },
  { key: 'CROWN', alias: 'crown', role: 'ink' },
  { key: 'TOUNGE', alias: 'mouth', role: 'stamp' },
  { key: 'WORLD_ON_FIRE', alias: 'globe-cold', role: 'stamp' },
  { key: 'CROSS', alias: 'cross', role: 'ink' },
  { key: 'BULLETS', alias: 'bullets', role: 'ink' },
  { key: 'PARENTAL_ADVISORY', alias: 'parental-advisory', role: 'label' },
];
const STAMPS = ['TOUNGE', 'WORLD_ON_FIRE', 'MUSHROOMS'];
const INK_PIECES = ['CROWN', 'CROSS', 'HANDS', 'BULLETS', 'CARDS_2', 'CLOUDS', 'FLOWERS'];
const SKY_PIECES = ['PIECE_OF_SKY', 'PIECE_OF_SKY_2', 'PIECE_OF_SKY_3', 'PIECE_OF_SKY_4', 'BLUE_WAVE', 'WATER_WAVE'];
// Other spellings that mean the same piece.
const ART_SYNONYMS = {
  TONGUE: 'TOUNGE',
  MOUTH: 'TOUNGE',
  LILIES: 'FLOWERS',
  GLOBE: 'WORLD_ON_FIRE',
  SWIRLS: 'PIECE_OF_SKY_4',
  EXPLICIT_LOGO: 'PARENTAL_ADVISORY',
  EXPLICIT: 'PARENTAL_ADVISORY',
};
/** key -> { img, sprite, opaque, full } for each layer that loaded. */
const art = {};
const COLLAGE_ONLY = new Set(['BACKGROUND', 'BACKGROUND_2', 'PARENTAL_ADVISORY']);
/** Keys of cropped pieces with names outside ART_LAYERS, used as extra cut-outs. */
const extraPieces = [];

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
  // File names may use straight (') or curly (’) apostrophes; try both.
  const base = fileBase(t);
  const bases = [...new Set([base, base.replace(/’/g, "'"), base.replace(/'/g, '’')])];
  const audioNames = EXTENSIONS.flatMap((ext) => bases.map((b) => `${b}.${ext}`));
  return new Promise((resolve) => {
    const tryNext = () => {
      if (token !== loadToken) return resolve(false);
      if (attempt >= audioNames.length) {
        audio.removeAttribute('src');
        audio.load();
        stageNote.textContent = `The audio for #${pad2(t.n)} isn't uploaded yet. Here's a preview of its motion.`;
        resolve(false);
        return;
      }
      const url = AUDIO_DIR + encodeURIComponent(audioNames[attempt++]);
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

function loadImage(url) {
  return new Promise((resolve) => {
    const img = new Image();
    img.decoding = 'async';
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = url;
  });
}

/** The server lists the art folder (with subfolders), so the page only asks for files that exist. */
async function artFileList() {
  try {
    const res = await fetch(`${ART_DIR}manifest.json`, { cache: 'no-store' });
    if (!res.ok) return null;
    const body = await res.json();
    return Array.isArray(body.files) ? body.files : null;
  } catch {
    return null;
  }
}

const artUrl = (path) => ART_DIR + path.split('/').map(encodeURIComponent).join('/');
const isImage = (path) => /\.(png|webp|jpe?g)$/i.test(path);
const isJpeg = (path) => /\.jpe?g$/i.test(path);

/** "Piece of Sky 2.png" -> "PIECE_OF_SKY_2"; aliases and synonyms -> their key. */
function artKey(path) {
  const base = path.split('/').pop().replace(/\.[^.]+$/, '');
  const norm = base.toUpperCase().replace(/[\s\-]+/g, '_').replace(/[^A-Z0-9_]/g, '');
  const byAlias = ART_LAYERS.find((l) => l.alias.toUpperCase().replace(/-/g, '_') === norm);
  return byAlias ? byAlias.key : ART_SYNONYMS[norm] || norm;
}

/**
 * Sort the art files into { full, cropped, loose } maps of key -> path, plus
 * the preview. Without a server list, it builds candidate paths to probe.
 */
function indexArt(files) {
  const index = { full: {}, cropped: {}, loose: {} };
  if (files) {
    for (const path of files) {
      if (!isImage(path)) continue;
      const parts = path.split('/');
      const folder = parts.length > 1 ? parts[0].toLowerCase().replace(/[\s-]+/g, '_') : '';
      const key = artKey(path);
      if (!folder && key === 'PREVIEW') continue; // a contact sheet, not the cover
      if (folder === 'full_canvas') index.full[key] ??= path;
      else if (folder === 'cropped') index.cropped[key] ??= path;
      else if (!folder) index.loose[key] ??= path;
    }
    return { index, probe: false };
  }
  // No list (for example the local dev server): try the likely paths.
  for (const { key, alias } of ART_LAYERS) {
    index.full[key] = [`Full_Canvas/${key}.png`, `Full_Canvas/${key}.webp`];
    index.cropped[key] = [`Cropped/${key}.png`, `Cropped/${key}.webp`, `Cropped/${key}.jpg`];
    index.loose[key] = [`${key}.png`, `${key}.jpg`, `${key}.webp`, `${alias}.webp`, `${alias}.png`];
  }
  return { index, probe: true };
}

/** Load the first path that works; returns { img, path } or null. */
async function loadFirst(paths) {
  for (const path of [].concat(paths || [])) {
    const img = await loadImage(artUrl(path));
    if (img) return { img, path };
  }
  return null;
}

/** Crop a cover-sized transparent layer to its piece, for drawing on the stage. */
function cropToContent(img) {
  const scale = Math.min(1, 1200 / img.naturalWidth);
  const w = Math.round(img.naturalWidth * scale);
  const h = Math.round(img.naturalHeight * scale);
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  const g = c.getContext('2d', { willReadFrequently: true });
  g.drawImage(img, 0, 0, w, h);
  const data = g.getImageData(0, 0, w, h).data;
  let x0 = w, y0 = h, x1 = 0, y1 = 0;
  for (let y = 0; y < h; y += 2) {
    for (let x = 0; x < w; x += 2) {
      if (data[(y * w + x) * 4 + 3] > 8) {
        if (x < x0) x0 = x;
        if (y < y0) y0 = y;
        if (x > x1) x1 = x;
        if (y > y1) y1 = y;
      }
    }
  }
  if (x1 <= x0 || y1 <= y0) return img;
  const out = document.createElement('canvas');
  out.width = x1 - x0 + 2;
  out.height = y1 - y0 + 2;
  out.getContext('2d').drawImage(c, x0, y0, out.width, out.height, 0, 0, out.width, out.height);
  return out;
}

const looksFullCanvas = (img) => img.naturalWidth >= 1000 && Math.abs(img.naturalWidth - img.naturalHeight) <= 4;

/**
 * Load one piece: the full-canvas layer for the collage and the cropped
 * piece for the stage, each falling back to the other.
 */
async function loadPiece(key, index) {
  const [fullHit, croppedHit] = await Promise.all([loadFirst(index.full[key]), loadFirst(index.cropped[key] ?? index.loose[key])]);
  if (!fullHit && !croppedHit) return null;
  let full = fullHit;
  let cropped = croppedHit;
  // A loose file that is actually cover-sized counts as full-canvas.
  if (!full && cropped && looksFullCanvas(cropped.img) && !isJpeg(cropped.path)) {
    full = cropped;
    cropped = null;
  }
  let sprite = cropped ? cropped.img : full.img;
  if (!cropped && full && !isJpeg(full.path)) {
    try {
      sprite = cropToContent(full.img);
    } catch {
      // Keep the whole layer if it can't be read back.
    }
  }
  return {
    fullImg: full ? full.img : null,
    fullOpaque: full ? isJpeg(full.path) : false,
    sprite,
    spriteOpaque: isJpeg((cropped || full).path),
  };
}

const imgSize = (im) => [im.naturalWidth || im.width, im.naturalHeight || im.height];

/** The cover's canvas size: the most common square size among the full-canvas layers. */
function coverCanvasSize() {
  const counts = new Map();
  for (const entry of Object.values(art)) {
    if (!entry.fullImg) continue;
    const [w, h] = imgSize(entry.fullImg);
    if (w === h) counts.set(w, (counts.get(w) || 0) + 1);
  }
  let best = 0;
  let bestCount = 0;
  for (const [size, n] of counts) if (n > bestCount) [best, bestCount] = [size, n];
  return best;
}

/**
 * Add a layer to the hero collage. A full-canvas layer of exactly the cover's
 * size is stacked in place. Otherwise (a cropped piece, or a full-canvas
 * export with overhang, which can't be aligned from its size) the cropped
 * piece is positioned by hand, which needs a known piece.
 */
function addToCollage(collage, key, entry, z, canvasSize) {
  const [fw, fh] = entry.fullImg ? imgSize(entry.fullImg) : [0, 0];
  const exact = entry.fullImg && canvasSize && Math.abs(fw - canvasSize) <= 2 && Math.abs(fh - canvasSize) <= 2;
  let el;
  if (exact) {
    el = entry.fullImg.cloneNode();
    el.className = `layer full${entry.fullOpaque ? ' opaque' : ''}`;
  } else {
    const layer = ART_LAYERS.find((l) => l.key === key);
    if (!layer) return false;
    const s = entry.sprite;
    el = s instanceof HTMLCanvasElement ? Object.assign(new Image(), { src: s.toDataURL('image/png') }) : s.cloneNode();
    el.className = `layer k-${key}${entry.spriteOpaque ? ' opaque' : ''}`;
  }
  el.alt = '';
  el.style.zIndex = String(z);
  collage.appendChild(el);
  return true;
}

async function loadArt() {
  const files = await artFileList();
  const { index, probe } = indexArt(files);
  const known = new Set(ART_LAYERS.map((l) => l.key));
  const collage = $('collage');

  const loaded = await Promise.all(ART_LAYERS.map((layer) => loadPiece(layer.key, index)));
  loaded.forEach((entry, i) => {
    if (entry) art[ART_LAYERS[i].key] = entry;
  });

  // Files with other names: extra cropped pieces join the stage cut-outs,
  // extra cover-sized layers join the collage.
  const extras = [];
  if (!probe) {
    const names = new Set([...Object.keys(index.full), ...Object.keys(index.cropped)].filter((k) => !known.has(k)));
    for (const key of [...names].sort()) {
      const entry = await loadPiece(key, index);
      if (!entry) continue;
      art[key] = entry;
      extras.push(key);
      extraPieces.push(key);
    }
  }

  // Stack back to front, in the order of ART_LAYERS, then the extras.
  const canvasSize = coverCanvasSize();
  let z = 1;
  let placed = 0;
  for (const key of [...ART_LAYERS.map((l) => l.key), ...extras]) {
    if (art[key] && addToCollage(collage, key, art[key], z++, canvasSize)) placed++;
  }
  if (placed >= 3) $('cover').classList.add('has-collage');
}

/** Draw a cover layer centred at (cx, cy), `h` tall (shrunk to fit maxW). */
function drawArt(key, cx, cy, h, { rot = 0, alpha = 1, maxW = Infinity } = {}) {
  const a = art[key];
  if (!a) return false;
  const s = a.sprite;
  const sw = s.naturalWidth || s.width;
  const sh = s.naturalHeight || s.height;
  let w = (h * sw) / sh;
  if (w > maxW) {
    h *= maxW / w;
    w = maxW;
  }
  ctx.save();
  ctx.globalAlpha = alpha;
  if (a.spriteOpaque) ctx.globalCompositeOperation = 'multiply';
  ctx.translate(cx, cy);
  ctx.rotate(rot);
  ctx.drawImage(s, -w / 2, -h / 2, w, h);
  ctx.restore();
  return true;
}

// Cover art: zeal-cover.jpg when it exists; otherwise the collage built from
// the layers, then the cut-out labels.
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

/** Sky and wave pieces drifting slowly across the back of the stage. */
function drawSkyDrift(t) {
  const skies = SKY_PIECES.filter((k) => art[k]);
  const speed = reduceMotion ? 0.15 : 1;
  skies.forEach((key, i) => {
    const h = H * (0.3 + 0.08 * (i % 3)) * (1 + 0.04 * level.bass);
    const lane = (i * 0.37 + 0.12) % 0.9;
    const travel = ((t * 0.000012 * speed * (1 + i * 0.15) + i * 0.29) % 1) * (W * 1.6) - W * 0.3;
    drawArt(key, travel, H * (0.12 + lane * 0.8), h, { alpha: 0.6, maxW: W * 0.55 });
  });
}

function drawParticles(t, accent) {
  const hasSky = SKY_PIECES.some((k) => art[k]);
  ctx.fillStyle = hasSky ? PAPER : 'rgba(255, 255, 255, 0.28)';
  ctx.fillRect(0, 0, W, H);
  if (hasSky) drawSkyDrift(t);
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
  const roses = ['ROSES', 'ROSES_2'].filter((k) => art[k]);
  // A wave strip only works as a top border if it is wide.
  const wide = (k) => {
    const sp = art[k] && art[k].sprite;
    return sp && (sp.naturalWidth || sp.width) > 1.6 * (sp.naturalHeight || sp.height);
  };
  const topWave = ['PIECE_OF_SKY_4', 'BLUE_WAVE', 'WATER_WAVE'].find(wide);
  if (topWave) drawArt(topWave, W / 2, H * 0.08, H * 0.2, { maxW: W, alpha: 0.9 });
  const count = W < 700 ? 28 : 48;
  const gap = W * 0.006;
  const bw = (W * 0.86 - gap * (count - 1)) / count;
  const x0 = W * 0.07;
  // With the rose border, the bars rise out of the roses.
  const base = roses.length ? H * 0.8 : H * 0.86;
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
  if (roses.length) {
    const slot = W / roses.length;
    roses.forEach((key, i) => drawArt(key, slot * (i + 0.5), H * 0.92, H * 0.2 * (1 + 0.05 * level.bass), { maxW: slot * 1.05 }));
  }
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
  const focal = tracks[current].focal;
  const hasFocal = focal && art[focal];
  if (hasFocal) {
    ctx.fillStyle = PAPER;
    ctx.beginPath();
    ctx.arc(cx, cy, m * 0.22, 0, Math.PI * 2);
    ctx.fill();
    drawArt(focal, cx, cy + m * 0.03, m * (0.34 + 0.06 * level.bass + 0.03 * beatPulse), { rot: 0.04 * Math.sin(t * 0.002) });
  }
  if (art.CROWN) {
    // The cover's crown hops on the kick.
    if (!hasFocal) {
      ctx.fillStyle = PAPER;
      ctx.beginPath();
      ctx.arc(cx, cy, m * 0.13, 0, Math.PI * 2);
      ctx.fill();
    }
    const y = hasFocal ? cy - m * 0.26 : cy;
    drawArt('CROWN', cx, y - m * 0.06 * beatPulse, m * (hasFocal ? 0.15 : 0.2) * (1 + 0.1 * level.bass));
  } else if (!hasFocal) {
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
  // The cover's own cut-outs join on each beat: one focal stamp (tongue,
  // world on fire, mushrooms) and one ink piece.
  const stamps = STAMPS.filter((k) => art[k]);
  const inks = [...INK_PIECES, ...extraPieces].filter((k) => art[k] && !COLLAGE_ONLY.has(k));
  const place = (key, size) => {
    const h = H * size * (1 + 0.06 * level.bass + 0.05 * beatPulse);
    drawArt(key, W * (0.2 + r() * 0.6), H * (0.25 + r() * 0.5), h, { rot: (r() - 0.5) * 0.4, alpha: dim ? 0.6 : 1, maxW: W * 0.6 });
  };
  if (stamps.length) place(stamps[Math.floor(r() * stamps.length)], 0.5 + r() * 0.2);
  if (inks.length) place(inks[Math.floor(r() * inks.length)], 0.3 + r() * 0.2);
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
