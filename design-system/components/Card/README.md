# Card

A glass card over the glow, for services, releases and options. This is a static rendition of `.card` from `yeahmel/src/styles/global.css` and the beat store.

- Fill is `card`, border `line`, corners `radius-xl`, padding `space-card`, with a 14px backdrop blur.
- On hover the border goes to `line-2`, the card lifts 3px and `glow-card-hover` appears. On the live sites a pink light also follows the pointer (`--mx`/`--my` set by script) and the card tilts slightly; neither is in this static version.
- Contents, in order: an optional `.tag`, an `h3`, a `p` in `muted`, a `.price` (wide, 850 weight) and a small button.
- Lay cards out in a grid with a `space-grid` gap.
