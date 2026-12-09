# SpotMel

**Reproductor de música multiplataforma (Android + Linux)** construido con **Tauri v2, Rust, React/TypeScript, SQLite y Media3**, diseñado desde cero para combinar la fluidez del diseño tipo Spotify con **metadata dual** (Spotify + YouTube Music), **reproducción offline real** y una colección de **reproductores MP3 retro fotorrealistas** intercambiables en tiempo real.

[![Versión](https://img.shields.io/badge/version-v1.0.2--alpha-4aa8ff?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.2)
[![Plataformas](https://img.shields.io/badge/Android%20%7C%20Linux-Tauri%20v2-1f6feb?style=flat-square)](#instalaci%C3%B3n)
[![Descargar APK](https://img.shields.io/badge/Descargar-APK%20Android%20(arm64)-34d399?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest)

---

## Descarga rápida (Android)

> **Versión Alfa endurecida (`v1.0.2`)** — APK de usuario firmado, optimizado y compilado específicamente para teléfonos Android modernos (`arm64-v8a`), sin código de depuración.

1. Ve a [**Releases → Última versión (`v1.0.2`)**](https://github.com/julesprog963-stack/SpotMel/releases/latest).
2. Descarga el archivo **`SpotMel-v1.0.2-android-arm64.apk`**.
3. Instala el APK en tu dispositivo Android (habilita *"Instalar aplicaciones desconocidas"* si tu teléfono lo solicita).

---

## Vista previa

<table>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/home.webp" alt="Inicio de SpotMel con Atmósfera Nocturna" width="230" /><br />
      <b>Inicio &amp; Catálogo Dual</b><br />
      <sub>Metadata Spotify + YouTube Music</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mp3-dmg.webp" alt="Reproductor MP3 SpotMel DMG sobre app difuminada" width="230" /><br />
      <b>MP3 Retro (SpotMel DMG)</b><br />
      <sub>Rueda giratoria de volumen y fondo difuminado</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mp3-atomic.webp" alt="Reproductor Atomic Purple 98" width="230" /><br />
      <b>Carcasa Atomic // 98</b><br />
      <sub>8 estilos fotorrealistas + modo Spotify</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/atmosphere-night.webp" alt="Atmósfera Noche Lluviosa" width="230" /><br />
      <b>Atmósfera · Noche lluviosa</b><br />
      <sub>6 escenarios pixel art nocturnos</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/atmosphere-folklorico.webp" alt="Atmósfera Estilo Folklórico" width="230" /><br />
      <b>Atmósfera · Folklórico</b><br />
      <sub>Plaza, cempasúchil, callejón y feria</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/atmosphere-playero.webp" alt="Atmósfera Estilo Playero" width="230" /><br />
      <b>Atmósfera · Playero</b><br />
      <sub>Atardeceres, fogata, muelle y bioluminiscencia</sub>
    </td>
  </tr>
</table>

---

## Características principales

### Reproducción híbrida y modos visuales
- **8 Reproductores MP3 Fotorrealistas + Modo Spotify Normal:** alterna al instante desde el botón **Estilo** o en **Ajustes** entre un reproductor moderno estilo Spotify (con color dinámico de portada) y 8 carcasas físicas interactivas:
  - *SpotMel DMG* · *Cyber Glass* · *Walkman Obsidian* · *Studio Modern* · *Atomic // 98* · *Classic Silver* · *Tape Deck* · *Titanium Hi-Fi*
- **Rueda giratoria táctil de volumen:** gira el anillo central del MP3 para subir o bajar el volumen con indicador visual progresivo (`VOL XX%`).
- **Scrubber fluido y botón Aleatorio directo:** adelanta o retrocede arrastrando la barra sin bloqueos, con interruptor rápido **Aleatorio ON / OFF** integrado.
- **Gestos nativos y fondo difuminado:** desliza el mini-reproductor hacia arriba para abrir y arrastra hacia abajo para minimizar suavemente viendo tu app real difuminada detrás.

### Metadata dual, Offline Local-First y sesión Spotify
- **Inicio de sesión directo con Spotify y YouTube Music:** accede a tus *Me gusta*, playlists, artistas y recomendaciones sin configuración complicada.
- **Prioridad Local-First real:** cualquier canción ya descargada se reproduce de inmediato desde almacenamiento local sin esperar red, incluso estando en modo online.
- **Modo Offline automático:** detecta pérdida de conexión y filtra instantáneamente a tus descargas y archivos locales disponibles.
- **Descargas en segundo plano (`SpotMelDownloadService`):** escritura atómica (`.part` → pista final) registrada en SQLite con indicadores visuales claros en cada fila.

### Atmósferas Pixel Art y experiencia extra
- **Paquetes de Atmósfera Pixel Art:** cambia entre *Noche lluviosa*, *Folklórico*, *Playero* y *Fiestas / Antros*, con opción **Variado por pantalla** o escenario fijo e intensidad de luminancia (*Sutil*, *Normal*, *Intensa*).
- **Cola en dos niveles + Historial + Drag & Drop:** reordena *Siguiente en la cola*, consulta tu historial y arrastra canciones directo a la cola o playlists.
- **Letras sincronizadas, Ecualizador de 10 bandas y Jam:** soporte de letras LRC en tiempo real, transición suave entre pistas, ecualizador y sesiones compartidas por HTTP local autenticado con token por invitado en red Wi-Fi.
- **Seguridad local en reposo:** credenciales de sesión cifradas localmente con **AES-256-GCM** y **Content Security Policy (CSP)** habilitada en el WebView.
- **Notificaciones de actualización:** comprobación automática contra GitHub Releases con detalle de mejoras y bugs corregidos, descarga directa y botón manual en **Ajustes**.

---

## Arquitectura

SpotMel separa claramente la interfaz, el motor de estado/datos en Rust y los backends nativos de audio por plataforma ([ver detalle en `docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)):

| Capa | Tecnología | Responsabilidad |
| :--- | :--- | :--- |
| **UI / Frontend** | React 19, TypeScript, Zustand, Vite | Navegación móvil/escritorio, skins MP3 interactivos, reproductor Spotify y atmósferas |
| **Core & Estado** | Rust (Tauri v2), Tokio, Reqwest, `rusqlite` | Cola determinista, shuffle, caché SQLite (`spotmel.db`), letras y sesiones Jam |
| **Metadata & Audio** | Spotify API/Web + YouTube Music InnerTube | Catálogo dual y emparejamiento inteligente de pistas |
| **Backend Android** | Kotlin, Media3 / ExoPlayer, NewPipeExtractor, JNI | Reproducción nativa en segundo plano, controles multimedia y descargas |
| **Backend Linux** | `mpv` (IPC socket), `yt-dlp`, MPRIS v2 D-Bus | Reproducción gapless, tray icon y teclas multimedia |

---

## Compilación para desarrolladores

### Requisitos previos
- **Node.js 20+** y **pnpm**
- **Rust (`rustup`)** con toolchain estable (y target `aarch64-linux-android` para Android)
- **En Linux:** `./scripts/setup-linux-deps.sh` (`mpv`, `yt-dlp`, librerías GTK/WebKit de Tauri)
- **En Android:** Android SDK + NDK + JDK 21

### Comandos principales

```bash
# Instalar dependencias JS
pnpm install

# Ejecutar versión escritorio (Linux)
pnpm tauri dev

# Ejecutar en dispositivo Android vía USB (adb)
pnpm tauri android dev

# Compilar APK de usuario (arm64)
pnpm tauri android build --target aarch64 --apk
```

---

## Agradecimientos

> Especial agradecimiento a mi amada novia Melissa, quien fue la responsable de abrir mi horizonte musical, y cada hermosa canción suena a ella.

---

## Aviso

SpotMel no incluye ni redistribuye contenido con derechos de autor ni almacena credenciales de usuario en servidores externos; funciona como cliente local interactuando directamente desde el dispositivo del usuario.
