# ZEAL audio

The /zeal/ page plays files from this folder. They are not committed to git;
upload them to the private media bucket (docs/cloud-run.md, "ZEAL files");
every deploy copies them in.

Name each file `<NN> - <TITLE>.m4a`, exactly as in `zeal/app.js`, for example:

    01 - EACH ONE.m4a
    04 - GDB (feat. HOODIE BK).m4a
    10 - JUST CHATTIN’ 3.m4a

`.m4a` (AAC) is preferred, then `.mp3`; a `.wav` with the same name also
plays, but large WAVs are slow to load and publish the master. Make the
streaming copies from your WAVs with:

    scripts/make-zeal-streams.sh /path/to/your/wavs

A track without a file shows a preview of its motion instead.
