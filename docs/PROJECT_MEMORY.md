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
- Crossfade real superpuesto (doble instancia ExoPlayer + `mpv`).
- Verificación OAuth de Google Drive (`spotmel.me`) — esperando respuesta de Google Trust & Safety.
- Prueba física en el Moto G55 5G (escaneo 3k+, memoria de `local_covers`, caché `SkinImage = 6` y modo `data-low-spec`).
- **Resiliencia de fuentes externas (sin servidor propio):**
  - Añadir fallback a búsqueda `www.youtube.com` (`WEB`) detrás de YouTube Music `WEB_REMIX` (`MX/es` → `US/en` sin tildes → `search()` sin filtro).
  - Crear workflow "canary" semanal/diario en GitHub Actions (`schedule`) que valide ~5 pistas fijas (*Dancing Queen*, *Almohada*, *Getting Better*, *La Media Vuelta*, etc.) contra YT Music, YouTube `WEB`, Spotify y `LRCLIB`, y avise automáticamente si cambia alguna respuesta.
- Opcionales menores: marca de reintento único en `track_matches` para matches no fijados con diferencia `> 60s` (p. ej. *When You're Gone* `4:57` vs `3:52`), y marquee alternativo en widgets compatible con One UI.

## Pendientes para `v1.1.0`

- **SpotMel Connect v1** (incluyendo TLS / pinning en Jam LAN y sacar tokens de eventos globales en Android).
