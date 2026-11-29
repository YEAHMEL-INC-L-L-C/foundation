#!/usr/bin/env bash
# Make streaming copies of the ZEAL WAVs for the /zeal/ page.
#
#   scripts/make-zeal-streams.sh /path/to/folder/with/wavs
#
# Converts every "NN - TITLE.wav" in the folder to "NN - TITLE.m4a" (AAC,
# 256 kbps) in public/zeal/audio/. Your WAVs are not changed or uploaded.
# Uses afconvert (built into macOS) or ffmpeg if available.
set -euo pipefail
src="${1:?usage: scripts/make-zeal-streams.sh /path/to/wavs}"
out="$(cd "$(dirname "$0")/.." && pwd)/public/zeal/audio"
mkdir -p "$out"
shopt -s nullglob
count=0
for wav in "$src"/*.wav "$src"/*.WAV; do
  name="$(basename "${wav%.*}")"
  dest="$out/$name.m4a"
  if command -v afconvert >/dev/null 2>&1; then
    afconvert -f m4af -d aac -b 256000 "$wav" "$dest"
  elif command -v ffmpeg >/dev/null 2>&1; then
    ffmpeg -loglevel error -y -i "$wav" -c:a aac -b:a 256k -movflags +faststart "$dest"
  else
    echo "Needs afconvert (macOS) or ffmpeg." >&2
    exit 1
  fi
  echo "made $(basename "$dest") ($(du -h "$dest" | cut -f1))"
  count=$((count + 1))
done
echo "$count file(s) in $out"
