# YeahMel

The look shared by yeahmel.com, the Seeing Sounds app and plug-in, and the beat store at beats.yeahmel.com: a black or midnight ground lit by hot pink and red light, wide heavy Archivo for the voice, DM Serif Display italic for elegant moments, and a dripping-paint wordmark. These pages are built from YEAHMEL INC LLC's own code. Names and logos are trademarks of YEAHMEL INC LLC.

## Two themes, one system

- **yeahmel.com** (`yeahmel`, the default): near-black `bg` #050304 with three slow red and pink glows drifting behind it and a fine film grain on top.
- **Seeing Sounds** (`vice`): the "Vice City night" used by the Seeing Sounds app and the beat store. A midnight-purple sky runs `bg` → `bg-2` → `bg-3` and adds `violet`, `sunset` and `cyan` light, with a sunset on the horizon.

Both themes use the same token names. Switch the theme and the whole page moves from black to night sky. `red` and `pink` are the logo colours and are identical in both themes.

## Voice

- Plain, warm and first-person: Mel speaks to artists directly ("Work with me", "What do you need?").
- Short lines that can stand on their own: "See exactly what you hear." "Hear the frame. See the sound."
- **Math first.** Claims about sound are measured, and the numbers have to add up.
- **The artist decides.** Copy never implies the tool writes lyrics or changes someone's voice.
- Any AI-made content is labelled as AI-made, and it stays off until the artist turns it on.

## Colour

- Text: `ink` for all primary text, `muted` for ledes and body copy in cards, `faint` for captions and table headers. All three pass 5.9:1 or better on every ground in both themes.
- Accent: `hot` for links, eyebrows, tags, focus rings and active states. `accent` aliases it, and inside a full pink band it becomes white.
- **The brand gradient** runs `red` → `pink` → `blush` at 120°: `linear-gradient(120deg, #fc0111 0%, #fb046e 55%, #ff5fae 100%)`. It fills primary buttons, selected chips, the pink band, the eyebrow rule and gradient headline text (`.hot`).
- **The Vice gradient** (Seeing Sounds) runs `red` → `hot` → `violet` at 100°. It is the 2px rule on the player and the edge of the email-capture panel.
- Surfaces are glass. Use `card` / `card-2` over the glow with a 14px backdrop blur, bordered by `line`, and `line-2` on hover or for controls.
- Glows are always pink: see the `glow-*` shadows. Nothing casts a grey drop shadow.
- `amber` and `yellow` are warm accents. `notice-ground` with `notice-ink` is reserved for Mel's creative-focus reminder: a yellow box with dark red text and a `red` border, shown before any AI suggestion.

### ZEAL

The ZEAL mixtape page is a high-contrast collage: `zeal-ink` black, `zeal-paper` white frames (10px), cut-out labels, a halftone texture, and pops of the logo colours `zeal-red`, `zeal-pink`, `yellow`, `zeal-teal` and `zeal-green`. Headlines are set in Bungee and body text in Archivo. Focus rings there are 3px `yellow`.

## Type

- **Archivo** carries everything. Headings use it at its widest and heaviest: `font-stretch: 125%`, weight 900, tracking −0.02em, leading 1.04 (styles `display-xl`, `display-l`, `price`). Body text is 17px/1.6.
- The plug-in ships the two static cuts in `fonts/` (Archivo Regular and Archivo Expanded Black, SIL OFL, see `fonts/OFL.txt`). The web loads Archivo Variable with its width axis from Fontsource or Google Fonts.
- **DM Serif Display italic** sits beside the wide headings for elegant moments, such as door titles, step numerals and dialog subtitles. Never set it in bold.
- **Rubik Wet Paint** is the `wordmark`: "YeahMel" in dripping paint, like the logo's lettering.
- **Bodoni Moda italic 700** is the beat store's `ym-signature`. It has a polished-chrome fill that turns hot pink at the horizon line: `linear-gradient(180deg, #ffffff 0%, #fff0f7 42%, #ffc2df 49%, #ff2d95 52.5%, #fc0111 100%)`, clipped to text.
- Eyebrows are 12.5px uppercase, tracked 0.22em, in `hot`, and led by a 28px gradient rule. In the beat store they switch to `serif-eyebrow`.

## Shape and space

- Controls are pills (`radius-pill`) at least `control-height` (50px) tall. Cards use `radius-xl`, rows `radius-lg`, and dialogs `radius-3xl`.
- Content sits in a `wrap-max` column with a `max(5vw, 20px)` gutter. Bands breathe between `space-section-min` and `space-section-max`.
- Grids use `space-grid`. Card padding is `space-card` on yeahmel.com and `space-card-roomy` in the store.

## Motion

- Motion is everywhere, and all of it uses one easing, `cubic-bezier(0.2, 0.8, 0.2, 1)`: drifting glows (26–38s), a shine across headline text, a light sweep across primary buttons every 3.8s, cards that tilt toward the pointer, a pointer spotlight, a scrolling ticker, and reveals on scroll (up, side, zoom, blur).
- Page changes on yeahmel.com use view transitions (rise, slide, zoom, wipe, iris, blur). The app opens as a circle of light.
- **The calm version is mandatory.** Under `prefers-reduced-motion: reduce`, every animation and transition stops, hidden reveals show at once, and the spotlight is removed.

## Iconography and marks

- The **Seeing Sounds mark** is a pair of glossy dripping "S" letters, one red and one pink (see Logos). Use the glass version over dark grounds, the rounded tile for app icons and headers, and the flat version where gloss won't read. In a header it sits at 38px with a pink drop-shadow glow.
- There is no icon set. Play and pause are drawn in CSS (a white triangle and two bars on a gradient disc).
- Never redraw or recolour a mark.

## Accessibility

- Focus: a 2px `hot` outline offset by 3px. Inside a pink band the outline is white.
- Hit targets are 44px or larger.
- **Known gap, kept from the source:** white labels on the brand gradient (primary buttons, selected chips) measure only 2.8–4.1:1. Real copy needs 4.5:1, so keep these labels short and bold, or put the label on the white button variant.

## Not synced

- Taken from YEAHMEL-INC-L-L-C/foundation@98ff660 (`yeahmel/`, `seeingsounds/`), YEAHMEL-INC-L-L-C/beats@750b854, and the Seeing Sounds marks also present in YEAHMEL-INC-L-L-C/seeingsounds@2d4f503.
- Skipped values:
  - `--grad`, `--vice` and `--neon` are gradients and are written out above instead.
  - `--ease` has no token family, so it's described under Motion.
  - `--max: 1200px` from the store differs from the 1180px of yeahmel.com.
  - The section paddings use `clamp()`, so only their ends are recorded.
- Fonts not fetched: Archivo Variable, DM Serif Display, Rubik Wet Paint, Bodoni Moda and Bungee come from npm or Google Fonts, not files in the repos, so they are named in the families only.
- The main YeahMel logo is hosted on Wix and is not in the repositories, so it was not copied.
- Left out on purpose:
  - The Rocket League toolkit overlay (rl-yeahmel-toolkit) has its own blue and orange look in Rajdhani and Inter.
  - The warm mastering page in the seeingsounds repo uses #0e0d0b and #f0e4cd in Inter.
  - Forks and private repositories.
  - yeahmel, audiotools, analyticalprecision and multidimensional, which hold only a README.
- Components: static renditions only. The sites are Astro and plain HTML/CSS with no component library, so there is no JavaScript bundle. Button, Chip, Card, Tag, Note, BeatRow and FocusNotice are plain markup styled by `components/bundle.css`, copied from `yeahmel/src/styles/global.css` and `beats:assets/css/style.css` with values swapped for tokens. Pointer-following light, card tilt, playback and the notice's saved tick are left out.

