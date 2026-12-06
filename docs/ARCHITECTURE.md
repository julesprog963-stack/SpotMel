# Arquitectura de SpotMel

SpotMel combina las funciones y flujos reales de Spotify (verificados con REA sobre `/usr/share/spotify/Apps/xpui.spa`) con la abstracción de **metadata dual** de Spotube (**Spotify Web API** o **YouTube Music InnerTube**) y **YouTube Music** como proveedor de audio (`yt-dlp` + `mpv` en Linux; puente Media3/NewPipeExtractor en Android).

## 1. Funciones reales extraídas de Spotify (`xpui.spa`)
1. **Drag & Drop integral (`dwp-panel-section.js`, `dwp-now-playing-bar.js`, `xpui-routes-your-library-x.js`)**:
   - Arrastrar pistas o álbumes sobre el **botón de Cola** abre el panel tras pausa breve (`onLongDragOver`) y las añade a *Siguiente en la cola*.
   - Soltar entre filas de la Cola inserta en esa posición exacta; arrastrar dentro de *Siguiente en la cola* reordena (`reorderQueue`).
   - Arrastrar pistas o álbumes sobre **`+ Crear playlist`** crea una nueva playlist con ese contenido; soltar sobre una playlist existente o *Me gusta* las añade.
2. **Cola en dos niveles + Historial (`dwp-panel-section.js`)**:
   - *En reproducción*, *Siguiente en la cola* (con botón *Limpiar* y diálogo de confirmación), *Siguiente desde `<contexto>`* y pestaña *Historial reciente*.
3. **Shuffle avanzado (`3690.js`, `9184.js`, `xpui-routes-desktop-settings.js`)**:
   - **Clásico**: permutación determinista con semilla persistida (atrás/adelante preserva el orden).
   - **Menos repeticiones (`fewer_repeats`)**: prioriza pistas que no han sonado recientemente usando historial SQLite.
   - **Smart Shuffle**: intercala recomendaciones de YouTube Music con acciones `+` (añadir), `-` (quitar) y *Deshacer*.
4. **Me gusta + Auto-descarga y Modo Offline (`4093.js`, `183.js`, `xpui-routes-offline-browse.js`, `xpui-routes-collection-songs.js`)**:
   - Antes de reproducir, se verifica `downloads` y `local_tracks` (prioridad offline local sin tocar la red).
   - Deduplicación de descargas (`waiting | downloading | completed`) con escritura atómica `.part` → renombrado.
   - Colecciones sincronizadas (*Canciones que te gustan* o playlists marcadas para offline) + opción de **auto-descargar automáticamente al dar Me gusta**.
   - **Modo Offline**: filtra a contenido descargado + archivos locales y marca pistas sin caché local.
5. **Jam (`4499.js`, `dwp-panel-section.js`, `JamProtocol`)**:
   - Sesiones Host/Invitado en red local (servidor WebSocket integrado en SpotMel) o servidor externo, compartiendo cola con etiqueta `queued_by`, `video_id` de YouTube Music y sincronización de ancla temporal.

## 2. Metadata Dual (diseño limpio inspirado en Spotube)
- **Modelos unificados (`src-tauri/src/models.rs`)**: `Track`, `PlaylistSummary/Detail`, `AlbumSummary/Detail`, `ArtistSummary/Detail`, `SearchResult`, `BrowseSection` etiquetados con `provider: "spotify" | "ytmusic" | "local"`.
- **`SpotifyClient` (`src-tauri/src/providers/spotify.rs`)**: OAuth 2.0 PKCE con tu propio `Client ID` (`http://127.0.0.1:43891/callback` en Linux, `spotmel://callback` en Android).
- **`YtMusicClient` (`src-tauri/src/providers/ytmusic.rs`)**: InnerTube (`WEB_REMIX`) en Rust para Inicio, Búsqueda, Álbumes, Playlists, Artistas y Radio/*Up Next*.

## 3. Audio YouTube Music + Linux Desktop
- **Matcher + `yt-dlp` (`src-tauri/src/resolver.rs`)**: scoring multi-etapa (título, artista/uploader, duración, álbum, `- Topic`) guardado en SQLite `track_matches` con soporte de alternativas manuales.
- **Reproducción Linux (`src-tauri/src/audio/mpv.rs`)**: `mpv` vía socket IPC Unix con gapless, pre-resolución de la siguiente pista ~20s antes del final, crossfade suave, ecualizador de 10 bandas y normalización.
- **Desktop Linux (`src-tauri/src/desktop/`)**: **MPRIS v2** D-Bus y **System Tray** (ocultar sin detener audio).
