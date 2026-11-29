# ZEAL cover art

The /zeal/ page builds the ZEAL cover from these files and uses the pieces
on the stage. They are not committed to git (the repository is public);
add them on the machine you deploy from, then deploy. Anything missing is
skipped.

    public/zeal/art/
      PREVIEW.jpg        the composed cover; shown if there are no layers
      README.txt         your notes (not used by the page)
      Full_Canvas/       cover-sized transparent layers, each piece in place
      Cropped/           the same pieces trimmed to their edges

- **Full_Canvas/** layers are stacked in the hero to rebuild the cover.
- **Cropped/** pieces are drawn on the stage. A piece with only a
  full-canvas layer is trimmed in the browser instead; a piece with only a
  cropped file is placed in the collage by hand.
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
| PIECE_OF_SKY, _2, _3, _4 | torn sky pieces | drift behind particles |
| WATER_WAVE, BLUE_WAVE | wave pieces | drift behind particles; top border for bars if wide |
| ROSES, ROSES_2 | torn rose strips | the border the bars rise from |
| PARENTAL_ADVISORY | label | collage only |

Files with other names are still used: extra Full_Canvas layers join the
collage and extra Cropped pieces join the stage cut-outs. JPGs have no
transparency, so they are blended with multiply and their white drops out.
Large layers make the page slow on phones; around 1600 px per side is
plenty.
