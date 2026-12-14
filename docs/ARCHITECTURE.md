# Arquitectura de SpotMel

SpotMel combina reproducción offline-first con **múltiples fuentes de catálogo** (**Spotify** vía sesión WebView/`sp_dc` o **YouTube Music** vía InnerTube) y reproducción nativa optimizada (`yt-dlp` + `mpv` en Linux; Media3 / ExoPlayer + NewPipeExtractor en Android).

## 1. Comportamiento y flujos clave
1. **Drag & Drop y gestos de cola (`src/components/TrackList.tsx`, `PlayerBar.tsx`, `Sidebar.tsx`, `RightPanel.tsx`)**:
   - Arrastrar pistas sobre el **botón de Cola** abre el panel tras pausa sostenida y las añade a *Siguiente en la cola*.
   - Soltar entre filas de la Cola inserta en esa posición exacta (`insertIntoQueue`); arrastrar dentro de *Siguiente en la cola* reordena (`reorderQueue`).
   - Arrastrar pistas sobre **`+ Crear playlist`** abre la creación con esas pistas; soltar sobre una playlist existente o *Me gusta* las añade.
2. **Cola en dos niveles + Historial (`src/components/RightPanel.tsx`, `src-tauri/src/state.rs`)**:
   - *En reproducción*, *Siguiente en la cola* (con botón *Limpiar* y diálogo de confirmación), *Siguiente desde `<contexto>`* y pestaña *Historial reciente*.
3. **Shuffle avanzado (`src-tauri/src/state.rs`, `src/components/RightPanel.tsx`)**:
   - **Clásico**: permutación determinista con semilla persistida (atrás/adelante preserva el orden).
   - **Menos repeticiones (`fewer_repeats`)**: prioriza pistas que no han sonado recientemente usando historial SQLite.
   - **Smart Shuffle**: intercala recomendaciones de YouTube Music con opción para quitarlas (`removeFromQueue`) y *Deshacer* (`undoRemoveRecommendation`).
4. **Me gusta + Auto-descarga y Modo Offline (`src-tauri/src/downloads.rs`, `src-tauri/src/db.rs`, `src/components/Views.tsx`)**:
   - Antes de reproducir, se verifica `downloads` y `local_tracks` (prioridad offline local sin tocar la red).
   - Deduplicación de descargas (`waiting | downloading | completed`) con escritura atómica `.part` → archivo final y transacciones por lotes en SQLite WAL.
   - Colecciones sincronizadas (*Canciones que te gustan* o playlists marcadas para offline) + opción de **auto-descargar automáticamente al dar Me gusta**.
   - **Modo Offline**: filtra a contenido descargado + archivos locales y marca pistas sin caché local.
5. **Reproductores retro, Atmósferas y Fondos propios (`src/components/hardware/`, `src/utils/customBackgrounds.ts`)**:
   - 8 carcasas fotorrealistas con botón `LIKE` LED de dos estados, rueda giratoria táctil de volumen (`TactileWheel.tsx`), Vista Moderna (`SpotifyNowPlaying.tsx`) y 12 acentos nocturnos.
   - 24 escenarios pixel art en 4 colecciones más grupos de fondos personalizados (`customGroups`) con crossfade doble-buffer.
6. **Perfil local, Muro interactivo y *SpotMel Resumen* (`src/components/ProfileView.tsx`, `src-tauri/src/db.rs`)**:
   - Perfil local editable (`update_local_profile`), muro con física de adornos 3D/pixel-art y estadísticas de escucha (*SpotMel Resumen* vía `get_profile_stats` y `record_usage_event`) que se conservan tras cerrar sesión de Spotify.
7. **Bienvenida, Compartir y Deep Links (`src/components/WelcomeScreen.tsx`, `ShareTrackModal.tsx`, `MainActivity.kt`, `AndroidManifest.xml`)**:
   - Pantalla inicial (`WelcomeScreen`) para conectar Google Drive o continuar en modo local.
   - Tarjeta para compartir pistas (`share_track_native`) y manejo nativo de enlaces `spotmel://`, `spotify:`, `open.spotify.com`, `spotify.link`, `spoti.fi`, `music.youtube.com` y `youtu.be`.
8. **Jam (`src-tauri/src/jam.rs`)**:
   - Sesiones Host/Invitado en red local (puerto `43892`) mediante servidor HTTP autenticado (código de sala + token `Bearer` individual por invitado + sanitización estricta de pistas y polling sincronizado).
9. **Actualizaciones y Diagnósticos (`src-tauri/src/updater.rs`, `src/components/UpdateModal.tsx`, `src-tauri/src/diagnostics.rs`)**:
   - Comprobación de nuevas versiones en GitHub Releases al iniciar/ajustes mediante modal portalizado (`UpdateModal`) y diagnóstico de dependencias del entorno (`check_environment`).

## 2. Metadata Dual, Seguridad Local y Respaldo en la Nube
- **Cifrado de sesión (`src-tauri/src/crypto.rs`)**: los secretos de sesión en SQLite se almacenan cifrados con AES-256-GCM usando una clave local de 256 bits (`0600`).
- **Modelos unificados (`src-tauri/src/models.rs`)**: `Track`, `PlaylistSummary/Detail`, `AlbumSummary/Detail`, `ArtistSummary/Detail`, `SearchResult`, `BrowseSection` etiquetados con `provider: "spotify" | "ytmusic" | "local"`.
- **`SpotifyClient` (`src-tauri/src/providers/spotify.rs`, `src-tauri/src/commands.rs`, `SpotifyLoginActivity.kt`)**: captura de cookie `sp_dc` vía WebView (Android/Desktop) o ingreso manual sin requerir `Client ID`, intercambio por token web (`open.spotify.com/api/token` + TOTP) y consulta de catálogo/playlists mediante `pathfinder/v2` y `spclient.wg.spotify.com` (manteniendo refresco legacy si existe `spotify_refresh_token`).
- **`YtMusicClient` (`src-tauri/src/providers/ytmusic.rs`)**: InnerTube (`WEB_REMIX`) en Rust para Inicio, Búsqueda, Álbumes, Playlists, Artistas y Radio/*Up Next*.
- **`GoogleDriveClient` (`src-tauri/src/providers/google_drive.rs`, `src/components/CloudSyncAgent.tsx`, `GoogleDriveSettingsSection.tsx`)**: respaldo y restauración automática en `appDataFolder` (`spotmel-backup-v1.json`) mediante Google Play Services en Android y OAuth 2.0 Loopback + PKCE (`http://127.0.0.1:43893/callback`) en Linux.

## 3. Audio YouTube Music + Backends Nativos
- **Matcher + `yt-dlp` (`src-tauri/src/resolver.rs`)**: scoring multi-etapa (título, artista/uploader, duración, álbum, `- Topic`) guardado en SQLite `track_matches` con soporte de alternativas manuales.
- **Reproducción Linux (`src-tauri/src/audio/mpv.rs`)**: `mpv` vía socket IPC Unix con gapless, pre-resolución de la siguiente pista ~20s antes del final, crossfade suave, ecualizador de 10 bandas y normalización (`loudnorm`).
- **Desktop Linux (`src-tauri/src/desktop/`)**: **MPRIS v2** D-Bus (`mpris.rs`) y **System Tray** (`tray.rs`, ocultar sin detener audio).
- **Backend Android (`src-tauri/src/audio/android.rs`, `SpotMelAudioBridge.kt`, `SpotMelPlaybackService.kt`, `SpotMelDownloadService.kt`)**: Media3 / ExoPlayer en servicio en primer plano, NewPipeExtractor, controles de sesión multimedia y puente JNI.
