#!/usr/bin/env bash
set -euo pipefail

echo "Instalando dependencias de sistema para SpotMel (Tauri v2 + mpv + ffmpeg)..."
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libxdo-dev \
  patchelf \
  mpv \
  yt-dlp \
  ffmpeg

echo "Listo. Ahora puedes ejecutar: pnpm tauri dev"
