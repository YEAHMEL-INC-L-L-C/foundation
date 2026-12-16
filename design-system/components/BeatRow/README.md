# BeatRow

One beat in the beat store list: artwork with a play button, number, title, facts, tags and a buy button. This is a static rendition of the `.beat` row that `beats:assets/js/store.js` builds from `data/beats.js`.

- **Artwork:** a 68px square with a two-colour gradient. The store derives its hue from the title (`radial-gradient` over `linear-gradient(135deg, hsl(h 95% 52%), hsl(h+320 80% 22%))`).
- **Play button:** a 44px disc with a CSS-drawn triangle. While playing, the row has `.is-playing` and the icon becomes two bars.
- **No preview:** when a beat has no preview yet, disable the play button, say so in its `aria-label`, and add a `Preview soon` dashed tag.
- **`.is-current`:** the playing beat gets a `hot` border, a red-to-violet wash, a glow and a gradient title.
- **Facts:** BPM and key, joined with " · ". Hide either one when it's unknown.
- **Buy button:** the primary small button, "From $<lowest license>", or "Licenses" when there's no price.
- **Phones:** under 520px the buy button moves to its own full-width line.
