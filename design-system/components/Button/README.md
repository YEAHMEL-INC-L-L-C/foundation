# Button

The pill-shaped link or button used across yeahmel.com, Seeing Sounds and the beat store. This is a static rendition of `.btn` from `yeahmel/src/styles/global.css` and `beats:assets/css/style.css`.

- **`.btn.primary`**: the brand gradient with a light that sweeps across every 3.8s and a pink glow (`glow-primary`). Use one per view for the main action.
- **`.btn`** (default): glass with a `line-2` border; on hover it lifts 2px and the gradient shows faintly through.
- **`.btn.ghost`**: transparent. **`.btn.small`**: `control-height-small` for rows and cards. **`.btn.white`**: the primary inside a full pink band.
- Disabled: `aria-disabled="true"` (or `disabled`) at 50% opacity.
- You supply the label and the `href` or click handler. Keep labels short: white on the gradient only reaches 2.8–4.1:1.
- Group several in a `.btns` row (`space-buttons` gap).
