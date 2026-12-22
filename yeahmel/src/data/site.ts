// Everything on yeahmel.com that isn't a blog post: links, releases, beats,
// services and press. Edit here and every page that uses it follows.

/** A Wix-hosted image (kept on Wix's media servers until the move to Cloud Storage). */
export function wix(id: string, w = 900, h = w): string {
  return `https://static.wixstatic.com/media/${id}/v1/fit/w_${w},h_${h},q_90/${id}`;
}

export const APP = 'https://app.yeahmel.com';
export const PLUGIN = 'https://github.com/YEAHMEL-INC-L-L-C/foundation/releases/latest';
export const SOURCE = 'https://github.com/YEAHMEL-INC-L-L-C/foundation';
export const EMAIL = 'hello@yeahmel.com';
/** The store server (Stripe checkout, downloads, sign-ups) lives with the app. */
export const STORE = `${APP}/api`;

/**
 * The YeahMel universe: every site around the music, in order. When a site
 * moves to its own address (cheatcodes.yeahmel.com, merch.yeahmel.com,
 * shop.yeahmel.com), change its href here and the home page and footer follow.
 * `status: 'soon'` shows a "Coming soon" tag on the card.
 */
export const UNIVERSE = [
  { id: 'beats', name: 'Beats', tagline: 'Finished beats, produced by YeahMel', text: 'Every beat made start to finish by me. Preview it, pick a license, record tonight.', href: 'https://beats.yeahmel.com/', cta: 'Shop beats', color: 'var(--red)', status: 'live' },
  { id: 'cheatcodes', name: 'CHEATCODES', tagline: 'Sound kits, samples & loops', text: 'Drums, 808s, one-shots and loops so hard it feels like cheating. It isn’t.', href: 'https://beats.yeahmel.com/cheatcodes.html', cta: 'Get CHEATCODES', color: '#8b3dff', status: 'live' },
  { id: 'app', name: 'Seeing Sounds', tagline: 'Hear it in Transcend. See it in Infinity.', text: 'Transcend to record and make the music. Infinity to turn it into visuals and lyric videos.', href: '/seeing-sounds', cta: 'Explore the app', color: 'var(--hot)', status: 'live' },
  { id: 'shop', name: 'Shop', tagline: 'Albums, vinyl, CDs & exclusives', text: 'Own the music: albums, physical copies and exclusive drops you won’t find on streaming.', href: 'https://yeahmel.bandcamp.com/', cta: 'Visit the shop', color: 'var(--amber)', status: 'live' },
  { id: 'merch', name: 'Merch', tagline: 'Wear the sound', text: 'Seeing Sounds tees, hoodies and beanies, printed to order and shipped to you.', href: 'https://beats.yeahmel.com/merch.html', cta: 'Shop merch', color: 'var(--yellow)', status: 'live' },
] as const;

export const NAV = [
  { href: '/music', label: 'Music' },
  { href: '/beats', label: 'Beats' },
  { href: '/zeal', label: 'ZEAL' },
  { href: '/work-with-me', label: 'Work with me' },
  { href: '/blog', label: 'Blog' },
  { href: '/press', label: 'Press' },
  { href: '/support', label: 'Support' },
];

export const SOCIALS = [
  { label: 'Spotify', href: 'https://open.spotify.com/artist/02suoZGlrp0Of5RzqAE18w' },
  { label: 'Apple Music', href: 'https://music.apple.com/us/artist/yeahmel/1445798954' },
  { label: 'YouTube', href: 'https://www.youtube.com/@yeahmelmusic' },
  { label: 'Instagram', href: 'https://www.instagram.com/yeahmel/' },
  { label: 'TikTok', href: 'https://www.tiktok.com/@yeeeahmel' },
  { label: 'SoundCloud', href: 'https://on.soundcloud.com/FwKP1ctWYCTKh5JT9' },
  { label: 'Bandcamp', href: 'https://yeahmel.bandcamp.com/' },
  { label: 'Facebook', href: 'https://www.facebook.com/share/1FBC6SKxfG/' },
  { label: 'LinkedIn', href: 'https://www.linkedin.com/in/yeahmel/' },
];

/** The Seeing Sounds trailer, on Wix's media servers. The section stays hidden until both videos are set. */
export const TRAILER = {
  vertical: '',
  verticalPoster: '',
  wide: '',
  widePoster: '',
};

export const LOGO = 'c4e6f7_17d246214e9340d8ba10fd8d7bf62cc0~mv2.png';

export const RELEASES = [
  {
    slug: 'if-only-you-knew',
    title: 'If Only You Knew',
    kind: 'EP',
    year: 2021,
    price: 10.99,
    image: 'c4e6f7_29da7f7e2ac44c48b85e58d2ac327d6f~mv2.jpg',
    blurb: 'An EP from the mind of YeahMel.',
  },
  {
    slug: 'excuse-my-absence',
    title: 'Excuse My Absence',
    kind: 'Album',
    year: null,
    price: 10.99,
    image: 'c4e6f7_29fcffae237b4faea88ca526d9f2e251~mv2.jpg',
    blurb: "YeahMel's third release, an album from the mind of YeahMel.",
  },
];

export const BEATS = [
  { slug: 'letsgo', title: '!LETSGO', price: 30, image: 'c4e6f7_a5119ede249a41cdaf9180d9a36f9d84~mv2.png' },
  { slug: 'mrclean', title: '!MRCLEAN', price: 30, image: 'c4e6f7_a5119ede249a41cdaf9180d9a36f9d84~mv2.png' },
  { slug: 'outer', title: '!OUTER', price: 30, image: 'c4e6f7_2cbef23ca23e40acacc984e9d31920da~mv2.png' },
  { slug: 'step-right-here', title: '!STEP RIGHT HERE', price: 30, image: 'c4e6f7_2cbef23ca23e40acacc984e9d31920da~mv2.png' },
  { slug: 'cmon', title: '!CMON', price: 30, image: 'c4e6f7_2cbef23ca23e40acacc984e9d31920da~mv2.png' },
];

export const SERVICES = [
  { title: 'Production / beat feedback session', time: '30 min', price: '$30' },
  { title: 'FL Studio / music workflow help', time: '30 min', price: '$35' },
  { title: 'Beat restoration assessment', time: '30 min', price: '$15' },
  { title: 'Songwriting & creative development', time: '45 min', price: '$50' },
  { title: 'Release readiness review', time: '45 min', price: '$50' },
  { title: 'Artist creative direction session', time: '45 min', price: '$50' },
  { title: 'Beats on demand', time: 'Custom', price: 'From $150' },
  { title: 'Feature collaboration', time: 'Verse or hook', price: 'From $200' },
];

export const BIG_SERVICES = [
  {
    title: 'Beats on demand',
    text: 'Custom production built around your sound, not a template. Tell me the mood, references, tempo, influences and direction, and I’ll develop an original beat for your project. Pricing depends on scope, revisions, stems, usage rights and exclusivity; I review the vision before sending a final quote.',
  },
  {
    title: 'Custom music production',
    text: 'Original production from the ground up: composition, arrangement, sound design, revisions and stems, depending on scope. Send your references, goals and direction and I’ll come back with an approach and a quote.',
  },
  {
    title: 'Live performance',
    text: 'Book YeahMel for shows, showcases, private and community events, and creative programs. Send the date, location, set length, audience, budget and technical details.',
  },
  {
    title: 'Artist feature',
    text: 'Request a YeahMel verse or hook for your song. Send the track, concept, references, release plans and deadline; requests are reviewed for creative fit first.',
  },
  {
    title: 'Brand partnership',
    text: 'Campaigns, sponsored content, music integrations, product promotion and events. Share your goals, deliverables, timeline, platforms and budget.',
  },
  {
    title: 'Content & UGC',
    text: 'Short-form content for brands, artists, products and music campaigns, from product demos to music-driven videos.',
  },
];

export const PRESS = [
  {
    outlet: 'Voyage Ohio',
    title: 'Meet YeahMel',
    text: 'Exploring the creative journey and musical roots.',
    href: 'https://voyageohio.com/interview/meet-yeahmel/',
  },
  {
    outlet: 'Bold Journey',
    title: 'Meet YeahMel',
    text: 'A deep dive into independence and integrity.',
    href: 'https://boldjourney.com/meet-yeahmel/',
  },
];

export const COMMUNITY = [
  { id: 'c4e6f7_6625a44ffd4242289259acb57a4681e8~mv2.jpg', alt: 'YeahMel performing live at No Class in Lakewood, Ohio' },
  { id: 'c4e6f7_0ef2f26779ba42df8bcb7d4b207d57c0~mv2.jpg', alt: 'YeahMel live at The Grog Shop in Cleveland, Ohio' },
  { id: 'c4e6f7_6e3e16d9cef8432cab5a9f3319b92177~mv2.jpeg', alt: 'Mel with his close friend and photographer Shawn' },
  { id: 'c4e6f7_160c82e4bbe94217ab1babe6ca60f978~mv2.jpeg', alt: 'Close friend and collaborator Hoodie BK' },
  { id: 'c4e6f7_bd24888492114c2da7e229aa26a4edb2~mv2.jpeg', alt: 'Dean, a close supporter of YeahMel' },
  { id: 'c4e6f7_d3deb760fb1a46d79f56e13d4ad30ae0~mv2.jpeg', alt: 'Gavin, a huge supporter of YeahMel, in YeahMel gear' },
];

/** Beat licenses. Prices must match LEASES in seeingsounds/api/store.py. */
export const LICENSES = [
  { id: 'mp3', name: 'MP3 Lease', price: 30, files: 'MP3 (320 kbps, untagged)', units: '2,500', streams: '50,000', videos: '1', shows: 'Non-profit only', radio: 'None', term: '5 years' },
  { id: 'wav', name: 'WAV Lease', price: 50, files: 'WAV + MP3', units: '5,000', streams: '150,000', videos: '1', shows: 'Yes', radio: '2 stations', term: '5 years' },
  { id: 'trackout', name: 'Trackout Lease', price: 100, files: 'WAV + MP3 + stems (trackouts)', units: '10,000', streams: '500,000', videos: '2', shows: 'Yes', radio: 'Unlimited', term: '10 years' },
  { id: 'premium', name: 'Premium Lease (Unlimited)', price: 250, files: 'WAV + MP3 + stems (trackouts)', units: 'Unlimited', streams: 'Unlimited', videos: 'Unlimited', shows: 'Yes', radio: 'Unlimited', term: 'Lifetime' },
];
