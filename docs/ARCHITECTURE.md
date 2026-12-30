# Arquitectura de SpotMel

SpotMel combina reproducción offline-first con una **arquitectura modular de proveedores de catálogo y fuentes de audio** (**Spotify** vía sesión WebView/`sp_dc`, **YouTube Music** vía InnerTube, **YouTube Web**, respaldo independiente **Piped/Invidious** y archivos locales) junto a backends nativos optimizados (`yt-dlp` + `mpv` en Linux; Media3 / ExoPlayer doble-deck + NewPipeExtractor en Android).

---

## 1. Mapa de módulos

### Frontend (`src/` — React 19, TypeScript, Zustand, Vite)
- **Arranque y Code-Splitting (`src/main.tsx`, `src/App.tsx`, `src/components/SplashScreen.tsx`)**:
  - `SplashScreen` carga de forma inmediata (*eager*) mientras `bootstrap()` hidrata estado en paralelo.
  - Vistas secundarias, paneles y modales (`ProfileView`, `SettingsView`, `AlbumView`, `ArtistView`, `DownloadsView`, `LocalFilesView`, `LyricsView`, `PlaylistView`, `SceneDrawer`, `SkinDrawer`, `Modals`, `RightPanel`, `UpdateModal`, `WelcomeScreen`) se cargan bajo demanda con `React.lazy()` + `Suspense`.
- **Vistas (`src/components/views/`)**: `MainView`, `HomeView`, `SearchView`, `LibraryView`, `LikedView`, `AlbumView`, `ArtistView`, `PlaylistView`, `DownloadsView`, `LocalFilesView`, `LyricsView` y helpers compartidos (`shared.tsx`).
- **Estado global (`src/store/`)**: `useSpotMelStore.ts` compone `librarySlice.ts`, `sceneSlice.ts`, `uiSlice.ts`, `persistence.ts` y `types.ts`.
- **Reproductores retro y vista moderna (`src/components/hardware/`, `src/components/SpotifyNowPlaying.tsx`)**: 8 carcasas fotorrealistas con botón `LIKE` LED de dos estados, rueda giratoria táctil de volumen (`TactileWheel.tsx`), Vista Moderna y 12 acentos nocturnos.
- **Estilos modulares (`src/styles/`)**:
  - `src/styles/app/` (9 módulos ordenados desde `src/index.css`): `base`, `layout`, `shell-nav`, `views-cards`, `tracks-panels`, `settings-downloads`, `dialogs-overlays`, `mobile-utilities`, `update-lowspec`.
  - `src/styles/hardware/` (11 módulos ordenados desde `src/hardware.css`): `tokens-fonts`, `chassis-oled`, `controls-dpad`, `pixel-backdrop`, `scene-drawer`, `sprite-stage`, `modern-player`, `profile-resumen`, `share-cloud-welcome`, `loader-sheets-explore`, `mobile-shell-keyframes`.

### Core Rust (`src-tauri/src/` — Tauri v2, Tokio, Reqwest, `rusqlite` / SQLite WAL)
- **Estado y motor de cola (`src-tauri/src/state/`)**: `mod.rs`, `queue.rs`, `playback.rs`, `transport.rs`, `events.rs`, `recommendations.rs`, `tests.rs`.
- **Comandos Tauri (`src-tauri/src/commands/`)**: `mod.rs`, `auth.rs`, `library.rs`, `playback.rs`, `downloads_local.rs`, `settings.rs`, `google_drive.rs`, `external.rs`, `tests.rs`.
- **Base de datos SQLite (`src-tauri/src/db/`)**: `mod.rs`, `library.rs`, `downloads.rs`, `cache.rs`, `settings.rs`, `stats.rs`, `backup.rs`, `tests.rs`.
- **Descargas y escaneo local (`src-tauri/src/downloads/`)**: `mod.rs`, `transfer.rs`, `metadata.rs` (etiquetas embebidas con `lofty`), `local_scan.rs`, `tests.rs`.
- **Proveedores desacoplados (`src-tauri/src/providers/`)**:
  - Contratos y enrutador: `traits.rs` (`MetadataProvider`, `AudioSourceProvider`) y `registry.rs` (`ProviderRegistry`, `AudioSourceChain`).
  - **Spotify (`providers/spotify/`)**: `mod.rs`, `auth.rs`, `transport.rs`, `catalog.rs`, `library.rs`, `parsers.rs`.
  - **YouTube Music (`providers/ytmusic/`)**: `mod.rs`, `auth.rs`, `catalog.rs`, `parsers.rs`, `tests.rs`.
  - **Respaldo independiente (`providers/piped.rs`)**: `PipedInvidiousAudioSource` con failover multi-instancia (Piped `music_songs` → Invidious `video`, timeout 3.5 s por espejo).
  - **Respaldo en la nube (`providers/google_drive.rs`)**: sincronización en `appDataFolder`.
- **Resolución, letras, Jam y utilidades**: `resolver.rs`, `lyrics.rs`, `local_enrich.rs`, `jam.rs`, `crypto.rs`, `updater.rs`, `diagnostics.rs`, `models.rs`.

### Backend Android (`src-tauri/gen/android/app/src/main/java/com/spotmel/app/` — Kotlin, Media3 / ExoPlayer, JDK 17)
- **Fachada JNI y módulos de audio**:
  - `SpotMelAudioBridge.kt`: fachada `@JvmStatic` consumida desde `src-tauri/src/audio/android.rs`.
  - `CrossfadeDeckController.kt`: doble instancia ExoPlayer (ping-pong A/B perezoso, curva *equal-power* `sin`/`cos`, `AudioFocus` centralizado, `DefaultLoadControl` de 5 min / 16 MB).
  - `ChunkedGoogDataSource.kt`: lectura HTTP por rangos de 1.5 MB para `googlevideo.com` contra throttling/stalls a mitad de pista.
  - `NewPipeExtractorBridge.kt`: extracción de streams directos y preferencia `m4a`.
  - `AudioEffectsController.kt`: ecualizador de 10 bandas y efectos nativos.
  - `AndroidLocalAudioScanner.kt`: escaneo de biblioteca local y extracción de carátulas.
  - `AndroidPlatformBridge.kt`: notificaciones, Wi-Fi/red, archivos, compartir nativo y soporte de traducción.
- **Servicios, login, widgets y actividad principal**: `MainActivity.kt`, `SpotMelPlaybackService.kt`, `SpotMelDownloadService.kt`, `SpotifyLoginActivity.kt`, `YtMusicLoginActivity.kt`, `SpotMelLyricsTranslator.kt` (ML Kit On-Device), `SpotMelWidgetProvider.kt` y `WidgetFace.kt`.

---

## 2. Flujos clave

1. **Drag & Drop y gestos de cola (`TrackList.tsx`, `PlayerBar.tsx`, `Sidebar.tsx`, `RightPanel.tsx`)**:
   - Arrastrar pistas sobre el botón de Cola abre el panel y las añade a *Siguiente en la cola*; soltar entre filas inserta en posición exacta (`insertIntoQueue`) o reordena (`reorderQueue`).
   - Arrastrar pistas sobre **`+ Crear playlist`** o sobre una playlist existente / *Me gusta* las añade directamente.
2. **Cola en dos niveles + Shuffle avanzado (`src-tauri/src/state/`, `RightPanel.tsx`)**:
   - *En reproducción*, *Siguiente en la cola*, *Siguiente desde `<contexto>`* e *Historial reciente*.
   - Modos **Clásico** (permutación determinista con semilla), **Menos repeticiones (`fewer_repeats`)** usando historial SQLite y **Smart Shuffle** con recomendaciones de YouTube Music y *Deshacer*.
3. **Resolución multi-etapa de audio (`resolver.rs`, `providers/registry.rs`, `providers/piped.rs`)**:
   - Prioridad offline: verifica `downloads` y `local_tracks` antes de tocar la red.
   - Cadena `AudioSourceChain`: `ytmusic_songs → ytmusic_us_en → ytmusic_broad → youtube_web → piped_invidious`.
   - Scoring multi-señal (título normalizado sin tildes, artista/uploader, duración, álbum, canal `- Topic`, rechazo de remixes/covers) persistido en SQLite `track_matches`, con reintento único automático si una pista cacheada (no fijada) supera `60s` de diferencia y selector manual de fuentes alternativas.
4. **Crossfade real superpuesto y reproducción nativa**:
   - **Android**: `CrossfadeDeckController` mantiene dos decks ExoPlayer (A/B) con pre-resolución anticipada, fundido *equal-power* configurable hasta 12 s y `ChunkedGoogDataSource`.
   - **Linux (`src-tauri/src/audio/mpv.rs`, `src-tauri/src/desktop/`)**: `mpv` vía socket IPC Unix con gapless, prefetch ~20 s antes del final, crossfade suave, EQ de 10 bandas, normalización (`loudnorm`), **MPRIS v2** (`mpris.rs`) y **System Tray** (`tray.rs`).
5. **Descargas, Me gusta y Modo Offline (`src-tauri/src/downloads/`, `src-tauri/src/db/`)**:
   - Deduplicación (`waiting | downloading | completed`), escritura atómica `.part` → archivo final, opción solo Wi-Fi, metadatos/carátulas/letras embebidos con `lofty` y auto-descarga opcional al dar *Me gusta*.
   - **Modo Offline** filtra automáticamente al contenido descargado y archivos locales.
6. **Atmósferas animadas, Fondos propios y *SpotMel Resumen***:
   - **24 fondos pixel art animados** en 4 colecciones (MP4 ligero `540×960@12fps` + póster WebP, un solo decoder hardware, pausa en segundo plano y fallback estático automático en `data-low-spec` / `prefers-reduced-motion`) más grupos personalizados (**Mis fondos**, incluyendo soporte passthrough de GIFs hasta 20 MB en Android WebView).
   - Perfil local editable (`ProfileView.tsx`), muro interactivo con física y estadísticas persistentes (**SpotMel Resumen**).
7. **Bienvenida, Deep Links y Actualizaciones (`WelcomeScreen.tsx`, `ShareTrackModal.tsx`, `UpdateModal.tsx`, `updater.rs`)**:
   - Apertura nativa de enlaces `spotmel://`, `spotify:`, `open.spotify.com`, `spotify.link`, `spoti.fi`, `music.youtube.com` y `youtu.be`.
   - Comprobación de nuevas versiones en GitHub Releases y diagnósticos del entorno (`diagnostics.rs`).

---

## 3. Seguridad y privacidad

- **Cifrado de credenciales en reposo (`src-tauri/src/crypto.rs`)**: los secretos de sesión en SQLite se cifran con AES-256-GCM y clave local de 256 bits (`0600`).
- **Aislamiento de tokens en Android (`audio/android.rs`, `commands/auth.rs`, `commands/google_drive.rs`)**: los callbacks JNI (`sp_dc`, código OAuth de Spotify, cookie de YouTube Music y token de Google Drive) almacenan secretos únicamente en buffers `PENDING_*` de Rust y emiten señales vacías (`*-ready`) al WebView; los comandos Tauri los consumen de un solo uso sin exponer secretos en el bus de eventos global.
- **Jam LAN con TLS 1.3 + Certificate Pinning (`src-tauri/src/jam.rs`)**: cada sesión Host (puerto `43892`) genera un certificado efímero ECDSA P-256 (`rcgen` + `tokio-rustls`/`rustls` con `ring`) y comparte un enlace `https://<ip>:43892#pin=<sha256>`. Los invitados exigen HTTPS y verifican el pin DER SHA-256 en tiempo constante (`PinnedJamCertVerifier`) además del código de sala y token `Bearer` por invitado.
- **Endurecimiento WebView y Widgets Android**: allowlists estrictas en `shouldOverrideUrlLoading` (`SpotifyLoginActivity.kt`, `YtMusicLoginActivity.kt`) y DNS pinning / validación HTTPS con OkHttp en `SpotMelWidgetProvider.kt`.
- **Respaldo en Google Drive (`providers/google_drive.rs`, `CloudSyncAgent.tsx`)**: respaldos en `appDataFolder` (`spotmel-backup-v1.json`) con verificación OAuth aprobada (`spotmel.me`), usando Google Play Services en Android y OAuth 2.0 Loopback + PKCE en Linux.

---

## 4. Pruebas, CI y monitoreo de fuentes

- **CI en GitHub Actions (`.github/workflows/ci.yml`)**:
  - **Linux / Frontend / Seguridad**: `pnpm build` (TypeScript + Vite), `pnpm test:ui` (Vitest), `pnpm audit --prod --audit-level=high`, `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings` y `cargo audit -f src-tauri/Cargo.lock`.
  - **Android**: `cargo check --locked --target aarch64-linux-android` con `RUSTFLAGS="-D warnings"` y pruebas unitarias Kotlin/JUnit (`./gradlew :app:testUniversalDebugUnitTest` con JDK 17) en `src-tauri/gen/android/app/src/test/java/com/spotmel/app/` (`AudioCrossfadeAndChunkTest`, `BridgeHelpersTest` con validación reflexiva de las 29 firmas JNI, `LoginAllowlistTest` y `SpotMelWidgetSecurityTest`).
- **Canario semanal de fuentes (`.github/workflows/source-canary.yml` + `scripts/source_canary.py`)**: sondea periódicamente YouTube Music `US/en`, YouTube `WEB`, Spotify oEmbed, `LRCLIB` y los espejos Piped/Invidious configurados, abriendo/actualizando un Issue automático ante caídas.
