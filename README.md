# SpotMel

**🌐 Español | [English](README.en.md)**

**Reproductor de música multiplataforma (Android + Linux)** construido con **Tauri v2, Rust, React/TypeScript, SQLite y Media3**, diseñado desde cero para combinar una interfaz limpia e inmersiva con **reproducción offline instantánea**, **sincronización opcional de biblioteca y respaldo en Google Drive** y una colección de **reproductores MP3 retro fotorrealistas** intercambiables en tiempo real.

[![Versión](https://img.shields.io/badge/version-v1.0.19--beta-4aa8ff?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.19)
[![Licencia](https://img.shields.io/badge/license-MIT-8b5cf6?style=flat-square)](LICENSE)
[![Descargar APK](https://img.shields.io/badge/Descargar%201--clic-Android%20APK%20(arm64)-34d399?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-android-arm64.apk)
[![Descargar Linux .deb](https://img.shields.io/badge/Descargar%201--clic-Linux%20.deb%20(amd64)-1f6feb?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-linux-amd64.deb)
[![Web Oficial](https://img.shields.io/badge/Landing-spotmel.me-38bdf8?style=flat-square)](https://spotmel.me/)

<table>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/spotmel-demo.gif" alt="SpotMel — Cambio de reproductores MP3 retro, rueda táctil de volumen y botón LED LIKE" width="230" /><br />
      <b>MP3 Retro &amp; Rueda Táctil</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/atmosphere-demo.gif" alt="SpotMel — Cambio de Atmósferas Pixel Art y control de opacidad en vivo" width="230" /><br />
      <b>Atmósferas Pixel Art en vivo</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/lyrics-demo.gif" alt="SpotMel — Letras sincronizadas con traducción en vivo estilo Spotify" width="230" /><br />
      <b>Letras sincronizadas &amp; Traducción</b>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/welcome-demo.gif" alt="SpotMel v1.0.16 — Splash animado y pantalla de bienvenida con inicio de sesión en Google Drive o modo local" width="230" /><br />
      <b>Bienvenida &amp; Inicio de sesión</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/profile-wall-demo.gif" alt="SpotMel v1.0.16 — Muro de perfil con física de adornos 3D/pixel art y carrusel SpotMel Resumen" width="230" /><br />
      <b>Muro Musical &amp; SpotMel Resumen</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/custom-backgrounds-demo.gif" alt="SpotMel v1.0.16 — Pestaña Mis fondos para grupos personalizados de fotos y GIFs con control de visibilidad" width="230" /><br />
      <b>Mis fondos personalizados</b>
    </td>
  </tr>
</table>

---

## Descarga rápida (1 clic · Android & Linux)

> **Beta funcional (`v1.0.19`)** — Binarios de usuario firmados y optimizados, sin código de depuración.

### Android (`arm64-v8a`)
1. **Descarga directa (1 clic):** [**`SpotMel-v1.0.19-android-arm64.apk`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-android-arm64.apk) (~40 MB) · o explora [**Releases (`v1.0.19`)**](https://github.com/julesprog963-stack/SpotMel/releases/latest) (compatible directo con **Obtainium** pegando la URL de este repositorio).
2. Instala el APK en tu dispositivo Android (habilita *"Instalar aplicaciones desconocidas"* si tu teléfono lo solicita). A partir de aquí SpotMel te avisará automáticamente al abrir cuando haya una nueva versión disponible.

### Linux escritorio (`amd64` / `x86_64`)
- **Debian / Ubuntu / Mint (`.deb`):** [**`SpotMel-v1.0.19-linux-amd64.deb`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-linux-amd64.deb) (~13 MB) → `sudo apt install ./SpotMel-v1.0.19-linux-amd64.deb`
- **Otras distros (Arch / Fedora / `.AppImage`):** actualmente solo se publica `.deb` en `v1.0.19`; para generar un `.AppImage` local compila desde fuente con `NO_STRIP=1 pnpm tauri build --bundles appimage` (ver [Compilación para desarrolladores](#compilaci%C3%B3n-para-desarrolladores)).
- Si te falta `mpv` o `yt-dlp` en tu sistema, ejecuta `./scripts/setup-linux-deps.sh` (o instálalos desde tu gestor de paquetes). Para compilar desde fuente, consulta [Compilación para desarrolladores](#compilaci%C3%B3n-para-desarrolladores).

---

## Vista previa

<table>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/widget-dmg.webp" alt="Widget retro de SpotMel DMG en la pantalla de inicio de Android" width="260" /><br />
      <b>Widget retro en Android</b><br />
      <sub>4 estilos adaptados a tu carcasa</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mini-players-grid.webp" alt="8 mini-reproductores retro sincronizados con la carcasa activa" width="260" /><br />
      <b>8 Mini-reproductores retro</b><br />
      <sub>Barra inferior física sincronizada</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/lyrics-translated.webp" alt="Traducciones de letras estilo Spotify en tiempo real" width="230" /><br />
      <b>Traducciones estilo Spotify</b><br />
      <sub>En vivo y con caché offline</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/home.webp" alt="Inicio de SpotMel con Atmósfera Nocturna" width="230" /><br />
      <b>Inicio &amp; Catálogo</b><br />
      <sub>Playlists, mixes y descargas</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mp3-dmg.webp" alt="Reproductor MP3 SpotMel DMG sobre app difuminada" width="230" /><br />
      <b>MP3 Retro (SpotMel DMG)</b><br />
      <sub>Rueda giratoria de volumen y fondo difuminado</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mp3-atomic.webp" alt="Reproductor Atomic Purple 98" width="230" /><br />
      <b>Carcasa Atomic // 98</b><br />
      <sub>8 estilos fotorrealistas + vista moderna</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/quick-drawer.webp" alt="Cajón rápido de perfil y 12 acentos de color nocturno" width="230" /><br />
      <b>Cajón rápido &amp; 12 acentos</b><br />
      <sub>Colores nocturnos, Jam, cola y reproductores</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/settings-spotify.webp" alt="Ajustes de idioma bilingüe e inicio de sesión de Spotify sin claves API" width="230" /><br />
      <b>Spotify sin API &amp; Bilingüe</b><br />
      <sub>Sesión WebView / sp_dc e idioma al instante</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/settings-drive.webp" alt="Ajustes de enlaces directos de Spotify/YouTube Music y respaldo privado en Google Drive" width="230" /><br />
      <b>Deep Links &amp; Google Drive</b><br />
      <sub>Enlaces directos y respaldo privado drive.appdata</sub>
    </td>
  </tr>
</table>

---

## Características principales

### Reproducción híbrida y modos visuales
- **8 Reproductores MP3 Fotorrealistas + Vista Moderna:** alterna al instante desde el botón **Estilo** o en **Ajustes** entre una vista moderna de portada grande y 8 carcasas físicas interactivas con **botón físico `LIKE` de dos estados reales** (apagado en contorno y presionado con retroiluminación LED):
  - *SpotMel DMG* · *Cyber Glass* · *Walkman Obsidian* · *Studio Modern* · *Atomic // 98* · *Classic Silver* · *Tape Deck 84* · *Titanium Hi-Fi*
- **8 Mini-reproductores retro & Widgets de Android:** la barra inferior adopta la carcasa activa con pantallas LCD y fuentes pixel; en Android incluye **widgets de pantalla de inicio** (4 diseños retro con título en marquesina y controles de reproducción y *Me gusta*).
- **12 estilos de color nocturnos:** personaliza el acento de toda la app entre *Azul hielo*, *Rosa neón*, *Esmeralda*, *Ámbar cálido*, *Violeta*, *Plata mono*, *Carmesí*, *Cian eléctrico*, *Coral fuego*, *Lima ácida*, *Índigo* y *Oro rosa*.
- **Rueda giratoria táctil de volumen y Crossfade (hasta 12 s):** gira el anillo central del MP3 para subir o bajar el volumen (`VOL XX%`) y configura un fundido suave de hasta **12 s** al cambiar de pista.
- **Barra de progreso fluida y Aleatorio en 3 modos:** adelanta o retrocede sin tirones y alterna entre **Normal**, **Aleatorio** (rotación fresca priorizando pistas menos escuchadas / `FewerRepeats`) y **Aleatorio + Recomendaciones** (`Recs`).
- **Reproducción en segundo plano más resiliente (Android):** User-Agent HTTP unificado, `WAKE_MODE_NETWORK`, preferencia por flujos `m4a` y reintento automático ante errores `403` o de fuente.
- **Reanudación exacta y gestos nativos:** recuerda el segundo exacto donde dejaste la canción incluso al cerrar la app, desliza horizontalmente a 120 FPS para añadir canciones a la cola y arrastra para abrir/minimizar el reproductor con fondo difuminado de tu app.

### Conexión de biblioteca, respaldo en Google Drive y modo offline
- **Inicio de sesión de Spotify sin app de desarrollador:** conecta tu cuenta de Spotify mediante WebView integrado (o cookie `sp_dc` manual) desde Ajustes para traer tus playlists y sincronizar tus *Me gusta* en ambos sentidos; al cerrar sesión se conserva la copia local en el dispositivo.
- **Respaldo privado en Google Drive (OAuth `drive.appdata`):** sincroniza automáticamente tu perfil local, playlists locales, *Me gusta*, historial, estadísticas y preferencias en tu carpeta oculta privada de Google Drive sin servidores intermedios.
- **Reproducción offline instantánea:** cualquier canción ya descargada o archivo local se reproduce al instante desde tu dispositivo sin esperar la red.
- **Modo Offline automático:** detecta pérdida de conexión y filtra instantáneamente a tus descargas y archivos locales disponibles.
- **Descargas en segundo plano, solo con Wi-Fi y etiquetas embebidas:** escritura atómica (`.part` → pista final), opción **Descargar solo con Wi-Fi** para cuidar datos móviles, y metadatos embebidos (carátula, título, artista, álbum y letra guardada mediante `lofty`) listos para USB o estéreo del carro.
- **Búsqueda sin acentos y selector Spotify / YouTube Music:** filtros tolerantes a tildes en toda la biblioteca, selector directo de fuente en el buscador y orden corregido en *Tus Me gusta*.

### Atmósferas Pixel Art, Perfil y experiencia extra
- **24 escenarios Pixel Art + Grupos con tus propios fondos:** 4 colecciones pixel art (*Noche lluviosa*, *Folklórico*, *Playero* y *Fiestas / Antros*, 6 escenas cada una) más la pestaña **Mis fondos**, donde puedes crear grupos personalizados (por ejemplo, álbumes de fotos o GIFs animados), elegir una imagen fija, rotarlas por pantalla o activar **Transición automática** (`8s–30s`) con deslizador continuo de visibilidad (`0%–100%`).
- **Muro de perfil y *SpotMel Resumen*:** perfil local editable con adornos interactivos con física, resumen de estadísticas de escucha, pantalla de bienvenida y tarjeta para compartir canciones junto con apertura directa de enlaces de Spotify y YouTube Music (`deep links`).
- **Splash y pantallas de carga con logo dibujado:** firma vectorial animada de SpotMel al iniciar y en las pantallas de carga internas.
- **Letras sincronizadas con traducciones estilo Spotify, EQ de 10 bandas y Jam:** seguimiento automático en tiempo real, botón **Traducir / Original** con **traducción local ilimitada y offline en Android (ML Kit On-Device)** tras descargar el modelo del idioma una vez (respaldo MyMemory en Linux) y caché permanente en SQLite, respaldo mejorado insensible a acentos (`lrclib` + `lyrics.ovh`), ecualizador de 10 bandas y sesiones compartidas por HTTP local en Wi-Fi.
- **Interfaz bilingüe (Español / English):** detección automática según el idioma del dispositivo con cambio instantáneo desde **Ajustes** o el cajón rápido de perfil.
- **Seguridad y actualizaciones automáticas:** credenciales guardadas cifradas en el dispositivo, política CSP en WebView y aviso instantáneo al abrir cuando existe una nueva versión en GitHub Releases.

---

## Arquitectura

SpotMel separa claramente la interfaz, el motor de estado/datos en Rust y los backends nativos de audio por plataforma ([ver detalle en `docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)):

| Capa | Tecnología | Responsabilidad |
| :--- | :--- | :--- |
| **UI / Frontend** | React 19, TypeScript, Zustand, Vite | Navegación móvil/escritorio, carcasas MP3 interactivas, vista moderna, perfil y atmósferas |
| **Core & Estado** | Rust (Tauri v2), Tokio, Reqwest, `rusqlite` | Cola determinista, aleatorio, caché SQLite (`spotmel.db`), respaldo Google Drive, letras y Jam |
| **Catálogo & Audio** | Spotify (WebView / `sp_dc`) + YouTube Music | Catálogo unificado y emparejamiento inteligente de pistas |
| **Backend Android** | Kotlin, Media3 / ExoPlayer, NewPipeExtractor, JNI | Reproducción nativa en segundo plano, controles multimedia, deep links y descargas |
| **Backend Linux** | `mpv` (IPC socket), `yt-dlp`, MPRIS v2 D-Bus | Reproducción gapless, tray icon y teclas multimedia |

---

## Compilación para desarrolladores

### Requisitos previos
- **Node.js 22+** (`22.22.2+` para ejecutar `pnpm test`) y **pnpm**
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

## Aviso legal y naturaleza del proyecto

SpotMel es un proyecto **open-source de carácter personal y educativo** construido con fines de estudio e interoperabilidad multiplataforma. **No aloja, redistribuye ni comercializa archivos protegidos por derechos de autor**, no incluye contenido multimedia integrado, no almacena credenciales en servidores externos y no elude sistemas DRM: funciona estrictamente como cliente local en el dispositivo del usuario conectándose directamente con flujos públicos y bibliotecas propias del usuario.
