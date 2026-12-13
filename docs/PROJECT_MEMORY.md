# SpotMel · Memoria del proyecto y decisiones persistentes

## Intro de inicio (restaurado en `v1.0.12`)

- **Decisión confirmada por el usuario (2026-12-13):** Mantener exactamente el intro original de `v1.0.11` (commit `f5179b4`): `SplashScreen.tsx` con firma SVG + wordmark, `drawMs = 1260`, fade `280ms ease` (`scale(1.015)`), y montaje simultáneo de `.app-shell` detrás durante la carga (`bootstrap()` hidratando en paralelo). No diferir `.app-shell` ni añadir `appShellFadeReveal`.
- Referencia histórica del intro clásico `v1.0.10`: commit `ea96c5a` (`spotmelLogo` + `.spinner-xs.lg`).

## Nomenclatura de estadísticas (v1.0.13+)

- **No usar la palabra `"Wrapped"`** en textos visibles, traducciones ni notas de release. Usar siempre **"SpotMel Resumen"** (ES) y **"SpotMel Summary"** (EN).

## App de desarrollo paralela (`SpotMel Dev`) en Android

- El `buildType("debug")` en `src-tauri/gen/android/app/build.gradle.kts` usa `applicationIdSuffix = ".dev"` (`com.spotmel.app.dev`) y nombre **"SpotMel Dev"**, permitiendo instalar builds de prueba junto a la app de usuario (`com.spotmel.app`) sin tocar sus descargas ni sesión (se compila con `pnpm tauri android build --debug --target aarch64` o `pnpm tauri android dev`).
- Nota: verificar si `strings.xml` ya define `app_name` / `main_activity_title`; si hay conflicto de recursos al compilar `--debug`, eliminar esos `<string>` duplicados de `src/main/res/values/strings.xml` o usar `manifestPlaceholders`.
