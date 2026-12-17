// The beat store at /store: every ID, price and beat lives here, so the page
// never needs editing to add a beat, run a weekly deal or switch on ad tracking.
//
// Empty strings and nulls are placeholders: the page hides or disables
// whatever they feed (no Buy button without a Payhip key, no player without a
// preview), and `npm run build` lists every gap it finds.

export interface StoreBeat {
  /** Short and URL-safe, never changed once live: ads and links use it (/store?beat=letsgo). */
  slug: string;
  title: string;
  /** Cover art: a full https URL, or a Wix media ID like the ones in site.ts. */
  cover: string;
  /** Measured tempo, e.g. 140 (Seeing Sounds measures it). */
  bpm: number | null;
  /** Measured key, written the same way on every beat so the filter groups them, e.g. 'D# minor'. */
  key: string;
  /** One or two words, e.g. 'Dark', 'Chill', 'Aggressive'. Same spelling across beats. */
  mood: string;
  /**
   * The TAGGED preview MP3. Must be served with CORS for www.yeahmel.com (a
   * Cloud Storage bucket with a CORS rule, or a file under public/previews/):
   * the waveform reads the file and the visualizer listens to it, and browsers
   * allow neither across sites without CORS.
   */
  preview: string;
  /** The Payhip product key: the end of the product link, payhip.com/b/<key>. */
  payhip: string;
}

/** Shown on every card and on the mobile buy bar ("Leases from $25"). */
export const LEASE_FROM = 25;

export const BEATS: StoreBeat[] = [
  // The five beats already on yeahmel.com/beats. Add the other four the same way.
  { slug: 'letsgo', title: '!LETSGO', cover: 'c4e6f7_a5119ede249a41cdaf9180d9a36f9d84~mv2.png', bpm: null, key: '', mood: '', preview: '', payhip: '' },
  { slug: 'mrclean', title: '!MRCLEAN', cover: 'c4e6f7_a5119ede249a41cdaf9180d9a36f9d84~mv2.png', bpm: null, key: '', mood: '', preview: '', payhip: '' },
  { slug: 'outer', title: '!OUTER', cover: 'c4e6f7_2cbef23ca23e40acacc984e9d31920da~mv2.png', bpm: null, key: '', mood: '', preview: '', payhip: '' },
  { slug: 'step-right-here', title: '!STEP RIGHT HERE', cover: 'c4e6f7_2cbef23ca23e40acacc984e9d31920da~mv2.png', bpm: null, key: '', mood: '', preview: '', payhip: '' },
  { slug: 'cmon', title: '!CMON', cover: 'c4e6f7_2cbef23ca23e40acacc984e9d31920da~mv2.png', bpm: null, key: '', mood: '', preview: '', payhip: '' },
];

/**
 * Beat of the Week. Payhip can't apply a coupon from a link, so the page shows
 * the code with a copy button, and copies it when the buyer hits Buy here.
 * Create the coupon in Payhip with the same expiry (Payhip expiries are UTC).
 */
export const BEAT_OF_THE_WEEK = {
  /** The slug of a beat above. Empty hides the hero. */
  slug: '',
  /** The Payhip coupon code, exactly as created in Payhip. */
  coupon: '',
  /** What the coupon gives, as buyers should read it, e.g. '20% off any lease'. */
  deal: '',
  /** When the deal ends, ISO 8601 with a time zone, e.g. '2026-12-21T04:59:00Z' (11:59 PM Cleveland time, Dec 20). */
  endsAt: '',
};

/** The free tagged beat or loop, given for an email: a $0 Payhip product. Empty key hides the section. */
export const FREE_DOWNLOAD = {
  payhip: '',
  title: '',
  /** Optional preview so people hear it before they sign up (same CORS rule as beat previews). */
  preview: '',
};

/**
 * Ad pixels. Empty IDs load nothing. Before switching one on, add it to the
 * privacy policy (app.yeahmel.com/privacy). Events sent, each with the beat's
 * slug as the content ID: ViewContent on a preview's first play,
 * InitiateCheckout on Buy, and Lead (Meta) / SubmitForm (TikTok) when the free
 * download opens. Purchases happen inside Payhip, which this page can't see.
 */
export const PIXELS = {
  /** Meta (Facebook/Instagram) Pixel ID: Events Manager > Data sources, a number like 1234567890123456. */
  meta: '',
  /** TikTok Pixel ID: Ads Manager > Tools > Events > Web events, a code like C1ABCDEF2GHIJKL3MNOP. */
  tiktok: '',
};
