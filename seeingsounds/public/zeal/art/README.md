# ZEAL cover art

The /zeal/ page builds the ZEAL cover from these files and uses the pieces
on the stage. They are not committed to git (the repository is public);
upload them to the private media bucket (docs/cloud-run.md, "ZEAL files");
every deploy copies them in. Anything missing is
skipped.

    public/zeal/art/
      PREVIEW.jpg        contact sheet of the layers (not used by the page)
      README.txt         your notes (not used by the page)
      Full_Canvas/       cover-sized transparent layers, each piece in place
      Cropped/           the same pieces trimmed to their edges

- **Full_Canvas/** layers that are exactly the cover's size (the most
  common square size, 2100 x 2100 for ZEAL) are stacked in the hero in place.
- Full-canvas files of any other size (exports that include the part of a
  piece hanging off the cover) can't be aligned from their size, so the
  **Cropped/** version of that piece is placed by hand to match the cover.
- **Cropped/** pieces are drawn on the stage. A piece with only a
  full-canvas layer is trimmed in the browser instead.
- `zeal-cover.jpg` in public/zeal/, if present, is shown instead of both.

Pieces are recognised by name, ignoring case, spaces and dashes
("Piece of Sky 2.png" is PIECE_OF_SKY_2), as PNG, WebP or JPG:

| Name | Piece | On the stage |
|---|---|---|
| CROWN | ink crown | hops on the kick in radial bursts |
| TOUNGE | mouth and tongue | centre of #10; stamp in cuts |
| WORLD_ON_FIRE | flaming globe in the COLD hand | centre of #12; stamp in cuts |
| MUSHROOMS | coloured mushrooms | stamp in cuts |
| CROSS, HANDS, BULLETS | ink pieces | cut-outs in cuts |
| CARDS, CARDS_2, CLOUDS, FLOWERS | cards, etched cloud, lilies | cut-outs in cuts |
| PIECE_OF_SKY, _2, _3 | torn sky pieces | drift behind particles |
| PIECE_OF_SKY_4 | blue wave swirls | drifts; top border for bars |
| BLUE_WAVE | torn fireworks and wave strip | drifts behind particles |
| WATER_WAVE | torn rope / plaster edge | drifts behind particles |
| ROSES, ROSES_2 | torn rose strips | the border the bars rise from |
| EXPLICIT_LOGO (or PARENTAL_ADVISORY) | Parental Advisory label | collage only |
| BACKGROUND, BACKGROUND_2 | background layers | collage only |

Files with other names are still used: extra Full_Canvas layers join the
collage and extra Cropped pieces join the stage cut-outs. JPGs have no
transparency, so they are blended with multiply and their white drops out.
Large layers make the page slow on phones; around 1600 px per side is
plenty.
