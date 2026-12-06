// The site's motion: scroll reveals, pointer light, card tilt, the burst
// around Seeing Sounds buttons, and the point new pages open from. Nothing
// here moves when the viewer asks for reduced motion.

const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
const fine = matchMedia('(hover: hover) and (pointer: fine)').matches;
document.documentElement.classList.add('js');

// Scroll reveals. Elements get an entrance in turn so a page never enters
// the same way twice in a row.
const FX = ['up', 'blur', 'left', 'zoom', 'right'];
const SELECTOR = 'main h1, main h2, main .lede, main .eyebrow, main .card, main figure, main .row, main blockquote, main .btns, main table, main .note, main .prose > *, main .vis, main .press, main img.art, main img.photo, main .stack img, main .marquee';
function reveal() {
  const els = [...document.querySelectorAll<HTMLElement>(SELECTOR)].filter((el) => !el.closest('.reveal') || el.classList.contains('reveal'));
  let i = 0;
  const io = new IntersectionObserver(
    (entries) => {
      for (const e of entries) if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); }
    },
    { rootMargin: '0px 0px -8% 0px', threshold: 0.08 },
  );
  for (const el of els) {
    if (el.classList.contains('reveal')) continue;
    el.classList.add('reveal');
    el.dataset.fx ||= el.matches('.card, figure, .row') ? FX[i % FX.length] : el.matches('h1, h2') ? 'blur' : 'up';
    const sibs = el.parentElement ? [...el.parentElement.children].indexOf(el) : 0;
    el.style.setProperty('--d', `${Math.min(sibs, 6) * 0.08}s`);
    if (calm) el.classList.add('in'); else io.observe(el);
    i++;
  }
}

// A soft light follows the pointer; cards tilt toward it.
function pointer() {
  if (!fine || calm) return;
  const spot = document.querySelector<HTMLElement>('.spot');
  addEventListener('pointermove', (e) => {
    spot?.style.setProperty('--x', `${e.clientX}px`);
    spot?.style.setProperty('--y', `${e.clientY}px`);
  }, { passive: true });
  for (const card of document.querySelectorAll<HTMLElement>('.card')) {
    card.addEventListener('pointermove', (e) => {
      const r = card.getBoundingClientRect();
      const px = (e.clientX - r.left) / r.width, py = (e.clientY - r.top) / r.height;
      card.style.setProperty('--mx', `${px * 100}%`);
      card.style.setProperty('--my', `${py * 100}%`);
      card.style.setProperty('--rx', `${(0.5 - py) * 5}deg`);
      card.style.setProperty('--ry', `${(px - 0.5) * 7}deg`);
    });
    card.addEventListener('pointerleave', () => { card.style.setProperty('--rx', '0deg'); card.style.setProperty('--ry', '0deg'); });
  }
}

// Seeing Sounds buttons explode in sparks and rings, then go.
const COLORS = ['#fc0111', '#fb046e', '#ff5fae', '#fff3f6', '#e8a84c'];
function burst(x: number, y: number) {
  const flash = document.createElement('div');
  flash.className = 'ring';
  Object.assign(flash.style, { left: `${x - 90}px`, top: `${y - 90}px`, width: '180px', height: '180px', border: '0', background: 'radial-gradient(circle, rgba(255,255,255,.95), rgba(255,45,143,.75) 30%, rgba(252,1,17,0) 70%)', mixBlendMode: 'screen' });
  document.body.append(flash);
  flash.animate([{ transform: 'scale(0.2)', opacity: 1 }, { transform: 'scale(2.6)', opacity: 0 }], { duration: 650, easing: 'cubic-bezier(.2,.8,.2,1)' }).onfinish = () => flash.remove();
  for (let r = 0; r < 2; r++) {
    const ring = document.createElement('div');
    ring.className = 'ring';
    Object.assign(ring.style, { left: `${x - 20}px`, top: `${y - 20}px`, width: '40px', height: '40px' });
    document.body.append(ring);
    ring.animate([{ transform: 'scale(0.3)', opacity: 1 }, { transform: `scale(${7 + r * 4})`, opacity: 0 }], { duration: 700 + r * 250, delay: r * 90, easing: 'cubic-bezier(.2,.8,.2,1)' }).onfinish = () => ring.remove();
  }
  const n = 64;
  for (let i = 0; i < n; i++) {
    const s = document.createElement('div');
    s.className = 'spark';
    const size = 4 + Math.random() * 9;
    const c = COLORS[i % COLORS.length];
    Object.assign(s.style, { left: `${x - size / 2}px`, top: `${y - size / 2}px`, width: `${size}px`, height: `${size}px`, background: c, boxShadow: `0 0 ${size * 2}px ${c}` });
    document.body.append(s);
    const a = (i / n) * Math.PI * 2 + Math.random() * 0.3;
    const d = 90 + Math.random() * 220;
    s.animate(
      [{ transform: 'translate(0,0) scale(1.4)', opacity: 1 }, { transform: `translate(${Math.cos(a) * d * 0.6}px, ${Math.sin(a) * d * 0.6}px) scale(1)`, opacity: 1, offset: 0.35 }, { transform: `translate(${Math.cos(a) * d}px, ${Math.sin(a) * d + 40}px) scale(0.2)`, opacity: 0 }],
      { duration: 650 + Math.random() * 500, easing: 'cubic-bezier(.15,.75,.25,1)' },
    ).onfinish = () => s.remove();
  }
}
function bursts() {
  for (const a of document.querySelectorAll<HTMLAnchorElement>('a[data-burst]')) {
    a.addEventListener('click', (e) => {
      if (calm || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
      e.preventDefault();
      const r = a.getBoundingClientRect();
      burst(r.left + r.width / 2, r.top + r.height / 2);
      a.animate([{ transform: 'scale(1)' }, { transform: 'scale(0.92)' }, { transform: 'scale(1.06)' }, { transform: 'scale(1)' }], { duration: 420 });
      setTimeout(() => { location.href = a.href; }, 520);
    });
  }
}

// New pages that open in a circle start from where you clicked.
function origin() {
  addEventListener('click', (e) => {
    try { sessionStorage.setItem('tx-origin', `${Math.round((e.clientX / innerWidth) * 100)}% ${Math.round((e.clientY / innerHeight) * 100)}%`); } catch {}
  }, { capture: true });
  try {
    const o = sessionStorage.getItem('tx-origin');
    if (o) { const [cx, cy] = o.split(' '); document.documentElement.style.setProperty('--cx', cx); document.documentElement.style.setProperty('--cy', cy); }
  } catch {}
}

// Items whose files aren't uploaded yet are labelled "soon" (the server
// refuses them anyway; this just says so up front).
async function availability() {
  const forms = document.querySelectorAll<HTMLElement>('[data-item]');
  if (!forms.length) return;
  try {
    const r = await fetch('https://app.yeahmel.com/api/store/available');
    const ok = new Set<string>((await r.json()).items);
    for (const el of forms) {
      if (ok.has(el.dataset.item!)) continue;
      el.classList.add('soon');
      const btn = el.matches('form') ? el.querySelector<HTMLButtonElement>('button') : null;
      if (btn) { btn.textContent = 'Coming soon'; btn.setAttribute('aria-disabled', 'true'); }
    }
    for (const form of document.querySelectorAll<HTMLFormElement>('form.buy')) {
      const btn = form.querySelector<HTMLButtonElement>('button');
      const update = () => {
        const picked = form.querySelector<HTMLInputElement>('input[name=item]:checked');
        if (!picked || !btn) return;
        const sold = ok.has(picked.value);
        btn.textContent = sold ? 'Buy license' : 'Coming soon';
        btn.setAttribute('aria-disabled', String(!sold));
      };
      if (form.querySelector('input[type=radio][name=item]')) { form.addEventListener('change', update); update(); }
    }
  } catch {}
}

origin();
availability();
reveal();
pointer();
bursts();
