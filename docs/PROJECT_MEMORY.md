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

- **Optimizar tamaño del APK sin quitar funciones** (desde los `41.6 MB` de `v1.0.20`):
  - `packaging { jniLibs { useLegacyPackaging = true } }` en `src-tauri/gen/android/app/build.gradle.kts` para comprimir los `33.81 MB` de `.so` (`libspotmel_lib.so`, `libtranslate_jni.so`, `liblanguage_id_l2c_jni.so`) dentro del APK.
  - Convertir los 6 fondos `.jpg` (`rooftop`, `lighthouse`, `mountains`, `lake`, `station`, `rain` ≈ `2.9 MB`) a **WebP**.
  - Evaluar subconjunto latino/símbolos de `AdwaitaMono` (2 × `1.4 MB`; conservar `dotgothic16.ttf` completa si se usan glifos CJK) y `opt-level = "z"` + `lto = "fat"` en `src-tauri/Cargo.toml`.
- Crossfade real superpuesto (doble instancia ExoPlayer + `mpv`).
- Verificación OAuth de Google Drive (`spotmel.me`) — esperando respuesta de Google Trust & Safety.
- Prueba física en el Moto G55 5G (escaneo 3k+, memoria de `local_covers`, caché `SkinImage = 6` y modo `data-low-spec`).
- **Resiliencia de fuentes externas (sin servidor propio):**
  - Añadir fallback a búsqueda `www.youtube.com` (`WEB`) detrás de YouTube Music `WEB_REMIX` (`MX/es` → `US/en` sin tildes → `search()` sin filtro).
  - Crear workflow "canary" semanal/diario en GitHub Actions (`schedule`) que valide ~5 pistas fijas (*Dancing Queen*, *Almohada*, *Getting Better*, *La Media Vuelta*, etc.) contra YT Music, YouTube `WEB`, Spotify y `LRCLIB`, y avise automáticamente si cambia alguna respuesta.
- Opcionales menores: marca de reintento único en `track_matches` para matches no fijados con diferencia `> 60s` (p. ej. *When You're Gone* `4:57` vs `3:52`), y marquee alternativo en widgets compatible con One UI.

## Pendientes para `v1.1.0`

- **SpotMel Connect v1** (incluyendo TLS / pinning en Jam LAN y sacar tokens de eventos globales en Android).
