#!/bin/bash
# Luxland · macOS uninstaller. The sun goes down.
rm -rf "$HOME/Library/Audio/Plug-Ins/Components/Luxland.component" \
       "$HOME/Library/Audio/Plug-Ins/VST3/Luxland.vst3" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/Luxland.clap"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Luxland is closed. The lights were left on for whoever comes next."
