// The artist's design choices for the visualizer and exported videos: the
// style, the text on screen, the font, and the five colours the visuals are
// built from. Saved in this browser (or desktop app) between sessions.
import '@fontsource/monoton';
import '@fontsource/dm-serif-display/400-italic.css';
import '@fontsource/rubik-wet-paint';
import '@fontsource-variable/archivo/wdth.css';
import '@fontsource/bungee';
import '@fontsource/permanent-marker';
import '@fontsource/dm-serif-display';

export type StyleId = 'neon-bars' | 'landscape' | 'circle';
export type FontId = 'monoton' | 'wet-paint' | 'archivo-wide' | 'bungee' | 'marker' | 'serif';
export type PaletteKey = 'red' | 'green' | 'yellow' | 'teal' | 'pink';

export interface FontChoice {
  id: FontId;
  label: string;
  /** CSS font-family list. */
  family: string;
  /** Weight for headline text (title, brand line). */
  weight: number;
  /** Font stretch for headline text, for fonts with a width axis. */
  stretch?: string;
  /** Size multiplier so different fonts look similarly sized. */
  scale: number;
}

/** Visual styles from INFINITY, the visual room of the desktop app. */
export const STYLES: { id: StyleId; label: string }[] = [
  { id: 'neon-bars', label: 'Neon Bars' },
  { id: 'landscape', label: 'Landscape' },
  { id: 'circle', label: 'Circle' },
];

export const FONTS: FontChoice[] = [
  { id: 'monoton', label: 'Monoton (neon)', family: '"Monoton", system-ui', weight: 400, scale: 0.92 },
  { id: 'wet-paint', label: 'Wet Paint (drips)', family: '"Rubik Wet Paint", system-ui', weight: 400, scale: 1.05 },
  { id: 'archivo-wide', label: 'Archivo Expanded', family: '"Archivo Variable", system-ui', weight: 800, stretch: '125%', scale: 0.95 },
  { id: 'bungee', label: 'Bungee (signage)', family: '"Bungee", system-ui', weight: 400, scale: 0.9 },
  { id: 'marker', label: 'Permanent Marker', family: '"Permanent Marker", system-ui', weight: 400, scale: 1.05 },
  { id: 'serif', label: 'DM Serif Display', family: '"DM Serif Display", Georgia, serif', weight: 400, scale: 1.1 },
];

export interface DesignSettings {
  style: StyleId;
  /** Title shown on the video; empty means "use the file name". */
  title: string;
  artist: string;
  outroTop: string;
  outroBrand: string;
  font: FontId;
  palette: Palette;
}

type Palette = Record<PaletteKey, string>;

/** INFINITY's palettes: bass, vocals and highs run left to right across the picture. */
export const PALETTES: { name: string; colors: Palette }[] = [
  { name: 'Vice City', colors: { red: '#ff3ea5', pink: '#ff8a3d', teal: '#00e5ff', yellow: '#ffffff', green: '#9d4dff' } },
  { name: 'Neon', colors: { red: '#ff2d55', pink: '#ffd60a', teal: '#3a86ff', yellow: '#ffffff', green: '#8338ec' } },
  { name: 'Sunset', colors: { red: '#ff6b35', pink: '#ffc15e', teal: '#7b2cbf', yellow: '#fff1d6', green: '#c9184a' } },
  { name: 'Violet', colors: { red: '#8900f2', pink: '#e500a4', teal: '#2d00f7', yellow: '#ffffff', green: '#6a00f4' } },
  { name: 'Ocean', colors: { red: '#00b4d8', pink: '#90e0ef', teal: '#023e8a', yellow: '#ffffff', green: '#0077b6' } },
  { name: 'Mono', colors: { red: '#ffffff', pink: '#bbbbbb', teal: '#555555', yellow: '#ffffff', green: '#888888' } },
];

export const DEFAULT_PALETTE: Palette = PALETTES[0].colors;

export const DEFAULT_DESIGN: DesignSettings = {
  style: 'neon-bars',
  title: '',
  artist: 'YeahMel',
  outroTop: 'Powered by',
  outroBrand: 'Seeing Sounds',
  font: 'monoton',
  palette: { ...DEFAULT_PALETTE },
};

export const PALETTE_LABELS: Record<PaletteKey, string> = {
  red: 'Bass',
  yellow: 'Hits',
  pink: 'Vocals',
  teal: 'Highs',
  green: 'Base',
};

const STORAGE_KEY = 'seeing-sounds.design.v2';

// The first version drew a gold orb with dripping paint lettering, and saved
// that look on every visit whether or not it was chosen. Keep what someone did
// change there; let the untouched old defaults give way to the current ones.
const V1_KEY = 'seeing-sounds.design.v1';
const V1_PALETTE: Palette = { red: '#fc0114', green: '#04a053', yellow: '#fac814', teal: '#01a99e', pink: '#fc0471' };

function readSaved(): Partial<DesignSettings> {
  const current = localStorage.getItem(STORAGE_KEY);
  if (current) return JSON.parse(current) as Partial<DesignSettings>;
  const { font, palette, ...text } = JSON.parse(localStorage.getItem(V1_KEY) ?? '{}') as Partial<DesignSettings>;
  const untouched = Object.entries(V1_PALETTE).every(([key, color]) => (palette?.[key as PaletteKey] ?? color) === color);
  return { ...text, ...(font === 'wet-paint' ? {} : { font }), ...(untouched ? {} : { palette }) };
}

export function loadDesign(): DesignSettings {
  let saved: Partial<DesignSettings> = {};
  try {
    saved = readSaved();
  } catch {
    // Storage is blocked or unreadable: start from the defaults.
  }
  return {
    ...DEFAULT_DESIGN,
    ...saved,
    style: STYLES.find((s) => s.id === saved.style)?.id ?? DEFAULT_DESIGN.style,
    font: FONTS.find((f) => f.id === saved.font)?.id ?? DEFAULT_DESIGN.font,
    palette: { ...DEFAULT_PALETTE, ...(saved.palette ?? {}) },
  };
}

export function saveDesign(design: DesignSettings) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(design));
  } catch {
    // Private windows can block storage; the design still applies this session.
  }
}

export function fontChoice(id: FontId): FontChoice {
  return FONTS.find((f) => f.id === id) ?? FONTS[0];
}

/** Canvas font string for a choice at a pixel size. */
export function canvasFont(choice: FontChoice, px: number, weight = choice.weight): string {
  const stretch = choice.stretch ? `${choice.stretch === '125%' ? 'expanded' : 'normal'} ` : '';
  return `${stretch}${weight} ${Math.round(px * choice.scale)}px ${choice.family}`;
}

/** The artist line on the canvas, like the tagline beside INFINITY's title. */
export const ARTIST_FAMILY = '"DM Serif Display", Georgia, serif';

/** Make sure the fonts drawn on a canvas are loaded before drawing it. */
export async function ensureFont(choice: FontChoice): Promise<void> {
  if (typeof document === 'undefined' || !document.fonts) return;
  try {
    await Promise.all([
      document.fonts.load(canvasFont(choice, 48)),
      document.fonts.load(`italic 400 48px ${ARTIST_FAMILY}`),
      document.fonts.load('600 48px "Archivo Variable"'),
    ]);
  } catch {
    // Falls back to the system font if loading fails.
  }
}

export function hexToRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return [255, 255, 255];
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function paletteRgb(design: DesignSettings): Record<PaletteKey, [number, number, number]> {
  return {
    red: hexToRgb(design.palette.red),
    green: hexToRgb(design.palette.green),
    yellow: hexToRgb(design.palette.yellow),
    teal: hexToRgb(design.palette.teal),
    pink: hexToRgb(design.palette.pink),
  };
}
