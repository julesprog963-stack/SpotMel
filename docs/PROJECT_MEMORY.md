# SpotMel · Memoria del proyecto y decisiones persistentes

## Intro de inicio (restaurado en `v1.0.12`)

- **Decisión confirmada por el usuario (2026-12-13):** Mantener exactamente el intro original de `v1.0.11` (commit `f5179b4`): `SplashScreen.tsx` con firma SVG + wordmark, `drawMs = 1260`, fade `280ms ease` (`scale(1.015)`), y montaje simultáneo de `.app-shell` detrás durante la carga (`bootstrap()` hidratando en paralelo). No diferir `.app-shell` ni añadir `appShellFadeReveal`.
- Referencia histórica del intro clásico `v1.0.10`: commit `ea96c5a` (`spotmelLogo` + `.spinner-xs.lg`).

## Nomenclatura de estadísticas (v1.0.13+)

- **No usar la palabra `"Wrapped"`** en textos visibles, traducciones ni notas de release. Usar siempre **"SpotMel Resumen"** (ES) y **"SpotMel Summary"** (EN).

## App de desarrollo paralela (`SpotMel Dev`) en Android

- El `buildType("debug")` en `src-tauri/gen/android/app/build.gradle.kts` usa `applicationIdSuffix = ".dev"` (`com.spotmel.app.dev`) y nombre **"SpotMel Dev"**, permitiendo instalar builds de prueba junto a la app de usuario (`com.spotmel.app`) sin tocar sus descargas ni sesión (se compila con `pnpm tauri android build --debug --target aarch64` o `pnpm tauri android dev`).
- Nota: verificar si `strings.xml` ya define `app_name` / `main_activity_title`; si hay conflicto de recursos al compilar `--debug`, eliminar esos `<string>` duplicados de `src/main/res/values/strings.xml` o usar `manifestPlaceholders`.

## Pendientes para `v1.0.21`

- **Optimizar tamaño del APK sin quitar funciones** — **hecho (`41.6 MB → 22.7 MB`, `-45.5%`):**
  - `packaging { jniLibs.useLegacyPackaging = true }` en `release` (`build.gradle.kts`), los 6 fondos `.jpg` convertidos a WebP (`2,841.5 KB → 216.9 KB`, `-92.4%`) y `opt-level = "z"` + `lto = "fat"` en `Cargo.toml` (`libspotmel_lib.so`: `17.23 MB → 13.63 MB` raw / `8.87 MB` en APK; `libtranslate_jni.so`: `15.60 MB → 6.47 MB` en APK).
  - Opcional pendiente: evaluar subconjunto latino/símbolos de `AdwaitaMono` (2 × `1.4 MB`, requiere `pyftsubset`/`fonttools`).
- **Crossfade real superpuesto** (doble instancia ExoPlayer + `mpv`) — **hecho** (ping-pong A/B perezoso, curva equal-power `sin`/`cos`, AudioFocus centralizado en Android y disparo automático al final de pista con prefetch anticipado).
- **Verificación OAuth de Google Drive (`spotmel.me`)** — **aprobada por Google** (2026-12-29).
- **24 fondos pixel art animados** (`a63918b`) — **hecho** (`91.59 MB → 8.10 MB` MP4 `540×960@12fps` + `0.81 MB` pósters WebP = `8.91 MB`, un solo decoder hardware, pausa en segundo plano y fallback estático en `data-low-spec` / `prefers-reduced-motion`).
- **Buffering / Range por bloques en Android** (`85be3af`) — **hecho** (`DefaultLoadControl` 5 min / 16 MB + `ChunkedGoogDataSource` 1.5 MB para `googlevideo.com`).
- **Fix subida de GIFs en Android WebView** (`af01f45`) — **hecho** (passthrough hasta 20 MB por MIME/extensión/magic bytes, copia en memoria y timeouts de 15 s).
- Prueba física en el Moto G55 5G (escaneo 3k+, memoria de `local_covers`, caché `SkinImage = 6` y modo `data-low-spec`).
- **Resiliencia de fuentes externas (sin servidor propio)** — **hecho:**
  - Fallback a búsqueda `www.youtube.com` (`WEB`) en `ytmusic.rs` + `resolver.rs` cuando `WEB_REMIX` no supera `0.75`.
  - Workflow canary semanal (`schedule` lunes 14:00 UTC + `workflow_dispatch`) en `.github/workflows/source-canary.yml` ejecutando `scripts/source_canary.py` contra YT Music `US/en`, YouTube `WEB`, Spotify oEmbed y `LRCLIB` (abre/comenta Issue automático si algo falla).
- Opcionales menores:
  - Reintento único en `track_matches` (`duration_retry_done`) para matches no fijados con diferencia `> 60s` — **hecho**.
  - Warnings `dead_code` en target Android (`16 → 0`) + `cargo clippy` informativo en CI — **hecho**.
  - Slider de crossfade en Ajustes (`input[type="range"]` excluido de `.field input`) — **hecho**.
  - DNS pinning con OkHttp en `SpotMelWidgetProvider.kt` y allowlists en `shouldOverrideUrlLoading` de WebViews — **ya implementados en `main`**.
  - Pendientes opcionales: marquee alternativo en widgets compatible con One UI, y subconjunto latino de `AdwaitaMono` (requiere `fonttools`/`pyftsubset`).

## Pendientes para `v1.0.22` (intermedia antes de `v1.1.0`)

- **Modularización de archivos grandes en Rust** (`741c84e`, `d2b2a69`, `c762c92`) — **hecho**: `db.rs`, `providers/spotify.rs` y `commands.rs` divididos en 23 submódulos cohesivos (0 warnings en Linux y Android).
- **Arquitectura desacoplada de proveedores (Fase 2)** (`acae70a`) — **hecho**: traits `MetadataProvider` y `AudioSourceProvider`, `ProviderRegistry` (`Spotify`, `YtMusic`, `Local`) y `AudioSourceChain` (`ytmusic_songs → ytmusic_us_en → ytmusic_broad → youtube_web`) conectados en `AudioResolver`, `lib.rs` y `commands/library.rs`, con tests offline con mocks (66/66 tests Rust).
- **Nivel 1 y 2 deuda técnica (`#1`–`#6`)** — **hecho**:
  - `cargo clippy --all-targets -- -D warnings`: 16 → 0 avisos y enforcement estricto en CI (`2473330`).
  - `AdwaitaMono` recortado a WOFF2 (`2.8 MB → 209 KB`, `-92.6%`, `6820a60`).
  - Tests unitarios Kotlin/JUnit (`src-tauri/gen/android/app/src/test`): 3 suites / 9 tests (`89b5f8e`).
  - CI Android (`android-verify` en `.github/workflows/ci.yml`): `aarch64-linux-android` con `-D warnings` + `./gradlew :app:testUniversalDebugUnitTest` (`a07365b`).
  - `src/components/Views.tsx` (2,054 lín.) partido en 12 componentes bajo `src/components/views/` (`7f073cd`).
  - `src-tauri/src/state.rs` (2,076 lín.) partido en 7 submódulos bajo `src-tauri/src/state/`.
- **Nivel 3 deuda técnica (`#7`–`#8`)** — **hecho**:
  - `src-tauri/src/downloads.rs` (1,359 lín.) partido en 5 submódulos bajo `src-tauri/src/downloads/`, `src-tauri/src/providers/ytmusic.rs` (1,245 lín.) en 5 submódulos bajo `src-tauri/src/providers/ytmusic/`, y `src/store/useSpotMelStore.ts` (1,224 lín.) en 5 módulos + composición bajo `src/store/` (`b7c47fa`).
  - Segunda fuente de audio independiente (`PipedInvidiousAudioSource` en `src-tauri/src/providers/piped.rs`) integrada como etapa 5 en `AudioSourceChain` (`ytmusic_songs → ytmusic_us_en → ytmusic_broad → youtube_web → piped_invidious`), con failover multi-instancia (Piped → Invidious), timeout 3.5 s y tests offline con servidor HTTP mock (`8768d8b`).
  - `SpotMelAudioBridge.kt` (1,789 lín.) partido en 6 módulos cohesivos (`ChunkedGoogDataSource`, `NewPipeExtractorBridge`, `AudioEffectsController`, `CrossfadeDeckController`, `AndroidLocalAudioScanner`, `AndroidPlatformBridge`) + fachada JNI delgada (`SpotMelAudioBridge.kt`), con suite JUnit `BridgeHelpersTest` que además valida por reflexión las 29 firmas JNI `@JvmStatic` usadas desde Rust (`1c572ca`).
  - `src/index.css` (3,499 lín.) y `src/hardware.css` (5,647 lín.) partidos en 20 módulos ordenados (`src/styles/app/*` y `src/styles/hardware/*`) con bundle compilado **byte-a-byte idéntico** (`158,707 B`, SHA-256 `44127e03...`) y verificado en dispositivo físico (`SpotMel Dev` en S22+, `2b04cdb`).
- **Endurecimiento de seguridad, arranque y tooling para `v1.0.22`** — **hecho**:
  - **Jam LAN con TLS 1.3 + certificate pinning SHA-256** (`src-tauri/src/jam.rs`): certificado efímero ECDSA P-256 por sesión (`rcgen` + `tokio-rustls` + `ring`), enlace `https://<ip>:43892#pin=<sha256>` y verificador `PinnedJamCertVerifier` que rechaza tráfico en claro (`http://`) y pines alterados (MITM).
  - **Tokens fuera de eventos globales en Android** (`src-tauri/src/audio/android.rs`, `commands/auth.rs`, `commands/google_drive.rs`, `App.tsx`, `CloudSyncAgent.tsx`): JNI almacena cookies/códigos/tokens OAuth únicamente en memoria Rust (`PENDING_*`) y emite señales vacías (`*-ready`); los comandos Rust los consumen en un solo uso sin que ningún secreto pase por el bus de eventos WebView.
  - **Code-splitting JS (`React.lazy` + `Suspense`)**: chunk inicial bajó de `599.58 KB` a `473.17 KB` (`-21.1%`, gzip `138.95 KB`, sin aviso de chunk > 500 KB), manteniendo `SplashScreen` eager.
  - **CI + Gradle + Canario**: acciones actualizadas (`checkout@v5`, `setup-node@v5`, `setup-java@v5`), auditorías automáticas (`pnpm audit --prod` + `taiki-e/install-action@cargo-audit` con `cargo audit -f src-tauri/Cargo.lock`), parches de 9 advisories Rust (`rusqlite 0.44.0` / `libsqlite3-sys 0.41.0`, `serde 1.0.230`, `serde_json 1.0.157`, `zbus 5.19.2`/`6.11.0`, `zvariant 5.15.2`), Android Java/Kotlin subido a **JDK 17** (0 avisos `source value 8 is obsolete`) y `scripts/source_canary.py` ampliado para verificar espejos Piped/Invidious (42/42 checks en verde).
- **Documentación de arquitectura sincronizada** (`docs/ARCHITECTURE.md`): actualizada con los módulos nuevos de Rust, Frontend y Kotlin, `ProviderRegistry` / `AudioSourceChain` / Piped-Invidious, crossfade doble-deck, Jam LAN TLS 1.3 + pinning, aislamiento de tokens JNI y pipeline CI/canario.
- **Radio Mátalo, resiliencia Android y sync bidireccional Drive ↔ Spotify (`1eb5950`, `235baf7`, `c13f776`, `e2ec253`)** — **hecho**:
  - **Radio Mátalo** (`src-tauri/src/discovery.rs`, `db/radio.rs`, `commands/radio.rs`, `RadioMataloCard.tsx`, `RadioMataloView.tsx`, `radio-matalo.css`): motor Deezer Public API + radio multi-semilla YT Music + SQLite en 4 cubos (*Favs, Lados B, Nuevos, Afines*) con boombox WebP animado (`287×225`, 50f @ 25 fps, 625 KB + póster 14 KB para `data-low-spec`).
  - **Segundo plano y crossfade temprano** (`235baf7`): `PARTIAL_WAKE_LOCK` + `WifiLock` + `AudioFocus` sostenidos durante transiciones, `callTimeout(25s)` en `NewPipeExtractorBridge`, prefetch a los `6 s` (TTL `10 min`, cooldown `30 s`) y reintento ante errores de red recuperables.
  - **`NewPipeExtractor v0.27.2` + `Kotlin 2.5.0` + caché en memoria de likes** (`c13f776`): corrige `HTTP 403` por clientes/n-sig rotos, añade fallback directo sin `Range` forzado en `ChunkedGoogDataSource.kt` ante `403`/`416`, agrega `spotify_liked_mem`, `toggleLike` optimista en `0 ms`, elimina `blur(8px)` en `.radio-matalo-hero` e infiere/respalda `spotify_liked_head_at` tras restaurar desde Drive.
  - **Sync bidireccional Drive ↔ Spotify** (`e2ec253`): tablas `liked_tombstones` y `pending_spotify_sync` (`schema_version = 1`, campos opcionales `#[serde(default)]` compatibles con `v1.0.21`), LWW, invalidación de `spotify_liked_mem` al importar, protección en `prune_stale_local_spotify_likes`, `resolve_track_for_library_checked` estricto y `flush_pending_spotify_sync` automático.
- **Pendientes para cerrar `v1.0.22`**: ajustes visuales de **Radio Mátalo**, mejora opcional de **Recs** (`state/recommendations.rs` conectado a `discovery.rs`), limpiar espejo `yewtu.be` si sigue devolviendo JSON inválido, prueba física en Moto G55 5G y corte/release de `v1.0.22`.

## Pendientes para `v1.1.0`

- **SpotMel Connect v1**.
- **Resiliencia semiautomática de fuentes externas (sin servidor propio, solo distribución GitHub Releases)**:
  - **`sources.json` firmado con Ed25519 (100% automático):** cron en GitHub Actions cada 6–12 h que valida y publica instancias vivas de `Piped`/`Invidious`, orden de clientes `InnerTube` y hashes GQL de Spotify (verificación con `ring::signature::ED25519`, ya incluido en `Cargo.toml`).
  - **Fallback real en `extract_stream_url` (Android):** `NewPipeExtractor` → `Piped/Invidious` (y evaluar `SoundCloud` vía `NewPipeExtractor`, 0 MB extra, filtrando previews `< 60 s` y validando duración).
  - **Canario diario + vigilancia de `NewPipeExtractor`:** distinguir bloqueo por IP de datacenter (*bot-check*) de cambios reales de cliente/`n-sig`.
- **Resiliencia offline y de sistema operativo**:
  - **Caché LRU de streaming** (tope configurable, ej. 500 MB–1 GB).
  - **Circuit breaker en cola** (pausar y avisar claro ante 3 fallos seguidos de proveedor).
  - **Backup local en 1 clic** (`.spotmel-backup`) además de Google Drive.
  - Detección/guía para desactivar optimización agresiva de batería en fabricantes Android (One UI / MIUI).

## Roadmap posterior (`v1.2.0+` — usuarios avanzados y autonomía total)

- **Addons JS en sandbox `QuickJS` (`rquickjs`, ~0.5–1.5 MB, Linux + Android)** — **nunca en el WebView de Tauri**:
  - Contexto vacío sin acceso a archivos, SQLite ni tokens (`spotify_sp_dc`, `ytmusic_cookie`, `google_refresh_token`); único puente `__spotmel_http` con allowlist HTTPS fija en Rust, `32 MB` RAM, timeout `8 s` y tope `4 MB` por respuesta.
  - **Canal oficial `extractor.js` (para usuarios normales, 1 clic de aprobación):** firmado con Ed25519 + `SHA-256` + `version` monótona (sin *downgrade*); bot en GitHub Actions detecta bump upstream, compila, corre canary `HTTP 206` en 3 casos (video normal, canal *Topic*, pista >4 min) y prepara PR/release pendiente con rollback automático y promoción `dev` → `latest`. *Checklist de aprobación:* repo oficial, cuarentena 24–48 h, notas claras, sin deps nuevas ni `postinstall`, tamaño estable y sin dominios/código ofuscado sospechoso.
  - **Addons de terceros (sección opcional en Ajustes para usuarios avanzados):** instalación manual (`.spotmel-ext` / URL), nunca preinstalados ni auto-actualizados sin permiso, con `allowedHosts` declarados y visibles al usuario (separación legal/técnica respecto al repo principal, estilo Spotube/Mihon).
- **Fuentes independientes fuera de YouTube:** `Audius` (API oficial gratuita), `SoundCloud` (vía `NewPipeExtractor` con filtro estricto de duración), `OpenSubsonic` / `Navidrome` / `Jellyfin` (opcional para *power users*) y `Radio Browser` (estaciones en vivo como extra de **Radio Mátalo**).
