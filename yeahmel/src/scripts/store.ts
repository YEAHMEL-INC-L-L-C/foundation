// The beat store's moving parts: previews on wavesurfer.js waveforms, one at a
// time, routed through one Web Audio analyser that drives the canvas behind
// whatever is playing; the filters, the Beat of the Week countdown, the phone
// buy bar, ad events, and Payhip, which loads only on the first Buy click.
import type WaveSurfer from 'wavesurfer.js';
import { LEASE_FROM } from '../data/store';

const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const w = window as any;

// ---- Ad events (no-ops unless a pixel is switched on in store.ts) ----
function track(meta: string, tiktok: string, slug: string, title: string, value = LEASE_FROM) {
  w.fbq?.('track', meta, { content_ids: [slug], content_name: title, content_type: 'product', value, currency: 'USD' });
  w.ttq?.track?.(tiktok, { contents: [{ content_id: slug, content_name: title, content_type: 'product' }], value, currency: 'USD' });
}

// ---- Sound: every preview goes through one analyser ----
let ctx: AudioContext | undefined;
let analyser: AnalyserNode | undefined;
const bins = new Uint8Array(256);
const wired = new WeakSet<HTMLMediaElement>();
function audio() {
  if (!ctx) {
    ctx = new AudioContext();
    analyser = ctx.createAnalyser();
    analyser.fftSize = 512;
    analyser.smoothingTimeConstant = 0.7;
    analyser.connect(ctx.destination);
  }
  if (ctx.state !== 'running') void ctx.resume();
}
function wire(media: HTMLMediaElement) {
  audio();
  if (!wired.has(media)) { ctx!.createMediaElementSource(media).connect(analyser!); wired.add(media); }
}

// ---- Players ----
interface Player { el: HTMLElement; slug: string; title: string; btn: HTMLButtonElement | null; canvas: HTMLCanvasElement | null; media?: HTMLMediaElement; ws?: WaveSurfer; loading?: Promise<WaveSurfer>; seen?: boolean }
const players: Player[] = [...document.querySelectorAll<HTMLElement>('[data-player]')].map((el) => ({
  el, slug: el.dataset.slug!, title: el.dataset.title!, btn: el.querySelector('.play'), canvas: el.querySelector('canvas.viz'),
}));
let current: Player | null = null;

function mount(p: Player): Promise<WaveSurfer> {
  return (p.loading ??= import('wavesurfer.js').then(({ default: WS }) => {
    const box = p.el.querySelector<HTMLElement>('.wave')!;
    const media = new Audio();
    media.crossOrigin = 'anonymous';
    p.media = media;
    const ws = WS.create({
      container: box, url: p.el.dataset.preview, media, height: 56, normalize: true, dragToSeek: true,
      waveColor: 'rgba(255, 243, 246, 0.32)', progressColor: ['#ff5fae', '#fb046e', '#fc0111'], cursorColor: '#fff3f6', cursorWidth: 2, barWidth: 2, barGap: 2, barRadius: 2,
    });
    ws.on('play', () => started(p));
    ws.on('pause', () => stopped(p));
    ws.on('finish', () => stopped(p));
    ws.on('error', () => { ws.destroy(); box.dataset.error = ''; p.btn?.remove(); if (current === p) current = null; });
    return (p.ws = ws);
  }));
}

async function toggle(p: Player) {
  if (p.ws?.isPlaying()) return p.ws.pause();
  audio(); // inside the tap, so browsers let the sound start
  p.btn?.setAttribute('data-busy', '');
  try {
    const ws = await mount(p);
    wire(p.media!);
    await ws.play();
  } catch { /* blocked or failed: the button stays on play, the next tap tries again */ }
  p.btn?.removeAttribute('data-busy');
}

function pressed(p: Player, on: boolean) {
  p.btn?.setAttribute('aria-pressed', String(on));
  p.btn?.setAttribute('aria-label', `${on ? 'Pause' : 'Play'} ${p.title} preview`);
}
function started(p: Player) {
  if (current && current !== p) current.ws?.pause();
  current = p;
  wire(p.media!);
  pressed(p, true);
  p.el.dataset.playing = '';
  if (!p.seen && p.slug !== 'free') { p.seen = true; track('ViewContent', 'ViewContent', p.slug, p.title); }
  if (p.slug !== 'free') barFor(p);
  syncBar();
  loop();
}
function stopped(p: Player) {
  pressed(p, false);
  delete p.el.dataset.playing;
  syncBar();
}

for (const p of players) p.btn?.addEventListener('click', () => void toggle(p));

// Draw each waveform as it nears the screen, one download at a time, so a long
// page never pulls every preview at once. Data savers load on first play only.
const save = w.navigator.connection?.saveData === true;
let queue = Promise.resolve();
const io = new IntersectionObserver((entries) => {
  for (const e of entries) {
    if (!e.isIntersecting) continue;
    io.unobserve(e.target);
    const p = players.find((x) => x.el === e.target);
    if (p) queue = queue.then(() => mount(p).then((ws) => new Promise<void>((done) => { ws.once('ready', () => done()); ws.once('error', () => done()); }))).catch(() => {});
  }
}, { rootMargin: '250px 0px' });
if (!save) for (const p of players) if (p.el.dataset.preview && p.el.querySelector('.wave')) io.observe(p.el);

// ---- The visualizer: the canvas behind the playing beat moves to the sound ----
let raf = 0, kick = 0, glow = 0, avg = 0;
let lit: Player | null = null;
function fit(c: HTMLCanvasElement) {
  const dpr = Math.min(2, devicePixelRatio || 1);
  const W = c.clientWidth, H = c.clientHeight;
  if (c.width !== Math.round(W * dpr) || c.height !== Math.round(H * dpr)) { c.width = Math.round(W * dpr); c.height = Math.round(H * dpr); }
  const x = c.getContext('2d')!;
  x.setTransform(dpr, 0, 0, dpr, 0, 0);
  return { x, W, H };
}
function paint(p: Player, level: (i: number) => number, k: number, g: number) {
  if (!p.canvas) return;
  const { x, W, H } = fit(p.canvas);
  x.clearRect(0, 0, W, H);
  const cr = p.canvas.getBoundingClientRect();
  const a = (p.el.querySelector('.art') ?? p.el.querySelector('.play') ?? p.el).getBoundingClientRect();
  const cx = a.left + a.width / 2 - cr.left, cy = a.top + a.height / 2 - cr.top, S = Math.max(a.width, 60);
  // Bloom behind the art, breathing with the low end.
  const bloom = x.createRadialGradient(cx, cy, S * 0.2, cx, cy, S * (0.8 + 0.5 * g));
  bloom.addColorStop(0, `rgba(251,4,110,${0.25 + 0.55 * k})`);
  bloom.addColorStop(0.55, `rgba(252,1,17,${0.08 + 0.25 * g})`);
  bloom.addColorStop(1, 'rgba(251,4,110,0)');
  x.fillStyle = bloom;
  x.fillRect(0, 0, W, H);
  x.lineCap = 'round';
  // The Seeing Sounds ring around the art (hero and free download).
  if (!p.el.classList.contains('beat')) {
    const N = 96, R = S * 0.56;
    for (let i = 0; i < N; i++) {
      const v = level(2 + Math.floor((i < N / 2 ? i : N - i) * 2.6));
      const ang = (i / N) * Math.PI * 2 - Math.PI / 2;
      const len = S * (0.03 + 0.34 * v * (0.6 + 0.4 * k));
      x.strokeStyle = i % 3 === 0 ? '#fb046e' : i % 3 === 1 ? '#fc0111' : '#ff8cc0';
      x.globalAlpha = 0.35 + 0.6 * v;
      x.lineWidth = Math.max(2, S * 0.012);
      x.beginPath();
      x.moveTo(cx + Math.cos(ang) * R, cy + Math.sin(ang) * R);
      x.lineTo(cx + Math.cos(ang) * (R + len), cy + Math.sin(ang) * (R + len));
      x.stroke();
    }
  }
  // A spectrum rising from the bottom edge, mirrored from the middle.
  const bars = 36, bw = W / (bars * 2);
  const grad = x.createLinearGradient(0, H, 0, H * 0.45);
  grad.addColorStop(0, '#fc0111');
  grad.addColorStop(1, '#ff5fae');
  x.fillStyle = grad;
  for (let i = 0; i < bars; i++) {
    const v = level(1 + Math.floor(Math.pow(i / bars, 1.6) * 150));
    const h = Math.pow(v, 1.3) * H * 0.42;
    x.globalAlpha = 0.18 + 0.4 * v;
    x.fillRect(W / 2 + i * bw + 1, H - h, bw - 2, h);
    x.fillRect(W / 2 - (i + 1) * bw + 1, H - h, bw - 2, h);
  }
  x.globalAlpha = 1;
}
// At rest, cards are dark and the hero and free download hold a still ring.
const still = (i: number) => 0.25 + 0.2 * Math.sin(i * 0.9) * Math.sin(i * 0.31);
function idle(p: Player) {
  setKick(p, 0);
  if (!p.canvas) return;
  if (p.el.classList.contains('beat')) p.canvas.getContext('2d')!.clearRect(0, 0, p.canvas.width, p.canvas.height);
  else paint(p, still, 0, 0);
}
function setKick(p: Player | null, k: number) {
  for (const el of [p?.el, bar]) el?.style.setProperty('--kick', k.toFixed(3));
}
function loop() { if (!raf && !calm) raf = requestAnimationFrame(frame); }
function frame() {
  raf = 0;
  const on = current?.ws?.isPlaying() && analyser;
  if (on) analyser!.getByteFrequencyData(bins); else for (let i = 0; i < bins.length; i++) bins[i] *= 0.85;
  if (lit !== current) { if (lit) idle(lit); lit = current; }
  let bass = 0;
  for (let i = 1; i < 7; i++) bass += bins[i];
  bass /= 6 * 255;
  avg = avg * 0.94 + bass * 0.06;
  kick = Math.max(kick * 0.86, Math.min(1, Math.max(0, bass - avg) * 5));
  glow = bass > glow ? bass : glow * 0.92;
  if (lit) { paint(lit, (i) => bins[i] / 255, kick, glow); setKick(lit, kick); }
  if (on || glow > 0.01) raf = requestAnimationFrame(frame);
  else if (lit) { idle(lit); lit = null; }
}
const rest = () => { if (!raf) for (const p of players) idle(p); };
new ResizeObserver(rest).observe(document.body);

// ---- Phone buy bar: the last beat previewed, its price and a Buy button ----
const bar = document.querySelector<HTMLElement>('.buybar')!;
const barPlay = bar.querySelector<HTMLButtonElement>('.bb-play')!;
const barBuy = bar.querySelector<HTMLButtonElement>('.bb-buy')!;
let barBeat: Player | null = null;
function barFor(p: Player) {
  barBeat = p;
  bar.hidden = false;
  bar.querySelector('.bb-title')!.textContent = p.title;
  const link = p.el.querySelector('a.buy');
  barBuy.disabled = !link;
  barBuy.textContent = link ? 'Buy' : 'Soon';
}
function syncBar() {
  if (!barBeat) return;
  const on = !!barBeat.ws?.isPlaying();
  barPlay.setAttribute('aria-pressed', String(on));
  barPlay.setAttribute('aria-label', `${on ? 'Pause' : 'Play'} ${barBeat.title} preview`);
}
barPlay.addEventListener('click', () => barBeat && void toggle(barBeat));
barBuy.addEventListener('click', () => barBeat?.el.querySelector<HTMLAnchorElement>('a.buy')?.click());

// ---- Payhip: its script loads on the first Buy click, then opens its overlay ----
let payhip: Promise<void> | undefined;
function loadPayhip() {
  return (payhip ??= new Promise<void>((resolve, reject) => {
    const s = document.createElement('script');
    s.src = 'https://payhip.com/payhip.js';
    s.onerror = () => reject(new Error('Payhip did not load'));
    document.head.append(s);
    const t0 = performance.now();
    (function wait() {
      // payhip.js sets itself up on window load, which has passed; start it by hand.
      if (w.Payhip?.Setup) { if (!w.PayhipSetupFinished) w.Payhip.Setup(); setTimeout(resolve, 80); }
      else if (performance.now() - t0 > 12000) reject(new Error('Payhip timed out'));
      else setTimeout(wait, 40);
    })();
  }));
}
async function copy(code: string, note: HTMLElement | null) {
  let ok = true;
  try { await navigator.clipboard.writeText(code); } catch { ok = false; }
  if (note) note.textContent = ok ? `Code ${code} copied. Paste it at checkout.` : `Use code ${code} at checkout.`;
  return ok;
}
let relay = false;
document.addEventListener('click', (e) => {
  const a = (e.target as Element | null)?.closest?.<HTMLAnchorElement>('a.payhip-buy-button');
  if (!a || relay) return;
  const p = a.closest<HTMLElement>('[data-player]');
  const slug = p?.dataset.slug ?? '', title = p?.dataset.title ?? '';
  if (a.hasAttribute('data-free')) track('Lead', 'SubmitForm', 'free', title, 0);
  else track('InitiateCheckout', 'InitiateCheckout', slug, title);
  if (a.dataset.coupon) void copy(a.dataset.coupon, p?.querySelector('.note') ?? null);
  if (w.PayhipSetupFinished) return; // Payhip's own handler opens the overlay
  e.preventDefault();
  a.setAttribute('aria-busy', 'true');
  loadPayhip()
    .then(() => { relay = true; a.click(); relay = false; })
    .catch(() => { location.href = a.href; }) // Payhip's script blocked: its product page still sells the beat
    .finally(() => a.removeAttribute('aria-busy'));
}, true);

for (const b of document.querySelectorAll<HTMLButtonElement>('[data-copy]')) {
  b.addEventListener('click', async () => {
    if (await copy(b.dataset.copy!, b.closest('[data-player]')?.querySelector('.note') ?? null)) {
      b.dataset.copied = '';
      setTimeout(() => delete b.dataset.copied, 2000);
    }
  });
}

// ---- Beat of the Week countdown ----
const cd = document.querySelector<HTMLElement>('[data-ends]');
if (cd) {
  const end = Date.parse(cd.dataset.ends!);
  const left = cd.querySelector<HTMLElement>('[data-left]')!;
  const hero = cd.closest<HTMLElement>('[data-player]')!;
  const pad = (n: number) => String(n).padStart(2, '0');
  const tick = () => {
    const s = Math.floor((end - Date.now()) / 1000);
    if (!(s > 0)) {
      clearInterval(timer);
      left.textContent = 'This deal has ended';
      cd.firstElementChild?.remove();
      for (const el of hero.querySelectorAll<HTMLElement>('.deal, [data-deal]')) el.hidden = true;
      hero.querySelector<HTMLElement>('a.buy')?.removeAttribute('data-coupon');
      return;
    }
    const d = Math.floor(s / 86400), h = Math.floor(s / 3600) % 24, m = Math.floor(s / 60) % 60;
    left.textContent = `${d ? `${d}d ` : ''}${pad(h)}h ${pad(m)}m ${pad(s % 60)}s`;
  };
  const timer = setInterval(tick, 1000);
  tick();
}

// ---- Filters: mood, key and BPM range, all in the page ----
const form = document.querySelector<HTMLFormElement>('form.filters');
const cards = [...document.querySelectorAll<HTMLElement>('.beat')];
if (form) {
  const count = form.querySelector('output')!;
  const empty = document.querySelector<HTMLElement>('.empty')!;
  const lo = form.querySelector<HTMLInputElement>('[name=lo]'), hi = form.querySelector<HTMLInputElement>('[name=hi]');
  const apply = () => {
    const mood = form.querySelector<HTMLSelectElement>('[name=mood]')?.value ?? '';
    const key = form.querySelector<HTMLSelectElement>('[name=key]')?.value ?? '';
    const ranged = !!lo && !!hi && (lo.value !== lo.defaultValue || hi.value !== hi.defaultValue);
    const a = Number(lo?.value || 0), b = Number(hi?.value || 999);
    let n = 0;
    for (const c of cards) {
      const bpm = Number(c.dataset.bpm);
      const ok = (!mood || c.dataset.mood === mood) && (!key || c.dataset.key === key) && (!ranged || (bpm >= Math.min(a, b) && bpm <= Math.max(a, b)));
      c.hidden = !ok;
      if (ok) n++;
    }
    count.value = n === cards.length ? `${n} beats` : `${n} of ${cards.length} beats`;
    empty.hidden = n > 0;
  };
  form.addEventListener('input', apply);
  form.addEventListener('submit', (e) => e.preventDefault());
  form.addEventListener('reset', () => requestAnimationFrame(apply));
  document.querySelector('[data-reset]')?.addEventListener('click', () => form.reset());
}

// ---- Links from ads and posts: /store?beat=<slug> lands on that beat ----
const want = new URLSearchParams(location.search).get('beat');
const target = cards.find((c) => c.dataset.slug === want);
if (target) {
  target.dataset.spot = '';
  requestAnimationFrame(() => target.scrollIntoView({ block: 'center', behavior: calm ? 'auto' : 'smooth' }));
}
