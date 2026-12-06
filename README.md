# SpotMel

Reproductor multiplataforma (Linux + Android) construido con **Tauri v2 + Rust + React/TypeScript**, diseñado para evitar los bugs clásicos de Spotube:

- **Audio estable en Linux:** `yt-dlp` directo (actualizable sin esperar releases) + `mpv` vía IPC para reproducción continua, gapless y buffer confiable.
- **Cola y shuffle deterministas:** estado único persistido en Rust + SQLite (sin saltos ni remezclas aleatorias al retroceder).
- **Offline real:** descargas atómicas (`*.part` -> verificación -> SQLite) con prioridad de reproducción local.
- **Integración nativa Linux:** MPRIS v2 (teclas multimedia y widget de escritorio), tray icon y notificaciones.
- **Spotify OAuth PKCE:** con tu propio `Client ID` (`http://127.0.0.1:43891/callback` en escritorio y `spotmel://callback` en Android).

## Requisitos de sistema pendientes en Linux Mint / Ubuntu

Ejecuta una sola vez:

```bash
./scripts/setup-linux-deps.sh
```

## Comandos principales

```bash
pnpm install
pnpm tauri dev            # Ejecutar en Linux
pnpm tauri android init   # Inicializar proyecto Android (una vez)
pnpm tauri android dev    # Ejecutar en tu Samsung vía USB (adb)
```
