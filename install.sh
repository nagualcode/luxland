#!/bin/bash
# Luxland · macOS installer. Jardim Sonoro, 2026.
set -e
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
AU="$HOME/Library/Audio/Plug-Ins/Components"
VST3="$HOME/Library/Audio/Plug-Ins/VST3"
CLAP="$HOME/Library/Audio/Plug-Ins/CLAP"
echo "Luxland: drawing the curtains…"
for b in Luxland.component:"$AU" Luxland.vst3:"$VST3" Luxland.clap:"$CLAP"; do
  name="${b%%:*}"; dest="${b#*:}"
  if [ -d "$DIR/$name" ]; then
    mkdir -p "$dest"
    rm -rf "${dest:?}/$name"
    ditto "$DIR/$name" "$dest/$name"
    # Downloaded, and not notarised by Apple: take the quarantine label off,
    # and sign it again as something made here.
    xattr -cr "$dest/$name" 2>/dev/null || true
    codesign --force --sign - "$dest/$name" 2>/dev/null || true
    echo "  -> $dest/$name"
  fi
done
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Done. Restart your DAW; it is lovely out."
