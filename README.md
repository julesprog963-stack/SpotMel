# SpotMel

**🌐 Español | [English](README.en.md)**

**Reproductor de música multiplataforma (Android + Linux)** construido con **Tauri v2, Rust, React/TypeScript, SQLite y Media3**, diseñado desde cero para combinar una interfaz limpia e inmersiva con **reproducción offline instantánea**, **conexión OAuth opcional** y una colección de **reproductores MP3 retro fotorrealistas** intercambiables en tiempo real.

[![Versión](https://img.shields.io/badge/version-v1.0.11--alpha-4aa8ff?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.11)
[![Licencia](https://img.shields.io/badge/license-MIT-8b5cf6?style=flat-square)](LICENSE)
[![Descargar APK](https://img.shields.io/badge/Descargar%201--clic-Android%20APK%20(arm64)-34d399?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.11-android-arm64.apk)
[![Descargar Linux .deb](https://img.shields.io/badge/Descargar%201--clic-Linux%20.deb%20(amd64)-1f6feb?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.11-linux-amd64.deb)
[![Descargar AppImage](https://img.shields.io/badge/Descargar%201--clic-Linux%20.AppImage-0ea5e9?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.11-linux-x86_64.AppImage)
[![Web Oficial](https://img.shields.io/badge/Landing-SpotMel%20Web-38bdf8?style=flat-square)](https://julesprog963-stack.github.io/SpotMel/)

<table>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/spotmel-demo.gif" alt="SpotMel v1.0.10 — Cambio de reproductores MP3 retro, rueda táctil de volumen y botón LED LIKE" width="230" /><br />
      <b>MP3 Retro &amp; Rueda Táctil</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/atmosphere-demo.gif" alt="SpotMel v1.0.10 — Cambio de Atmósferas Pixel Art y control de opacidad en vivo" width="230" /><br />
      <b>Atmósferas Pixel Art en vivo</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/lyrics-demo.gif" alt="SpotMel v1.0.10 — Letras sincronizadas con seguimiento automático" width="230" /><br />
      <b>Letras sincronizadas</b>
    </td>
  </tr>
</table>

---

## Descarga rápida (1 clic · Android & Linux)

> **Versión Alfa endurecida (`v1.0.11`)** — Binarios de usuario firmados y optimizados, sin código de depuración.

### Android (`arm64-v8a`)
1. **Descarga directa (1 clic):** [**`SpotMel-v1.0.11-android-arm64.apk`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.11-android-arm64.apk) (~18 MB) · o explora [**Releases (`v1.0.11`)**](https://github.com/julesprog963-stack/SpotMel/releases/latest) (compatible directo con **Obtainium** pegando la URL de este repositorio).
2. Instala el APK en tu dispositivo Android (habilita *"Instalar aplicaciones desconocidas"* si tu teléfono lo solicita). A partir de aquí SpotMel te avisará automáticamente al abrir cuando haya una nueva versión disponible.

### Linux escritorio (`amd64` / `x86_64`)
- **Debian / Ubuntu / Mint (`.deb`):** [**`SpotMel-v1.0.11-linux-amd64.deb`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.11-linux-amd64.deb) (~10.4 MB) → `sudo apt install ./SpotMel-v1.0.11-linux-amd64.deb`
- **Arch / Fedora / cualquier distro (`.AppImage`):** [**`SpotMel-v1.0.11-linux-x86_64.AppImage`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.11-linux-x86_64.AppImage) (~88 MB) → `chmod +x SpotMel-v1.0.11-linux-x86_64.AppImage && ./SpotMel-v1.0.11-linux-x86_64.AppImage`
- Si te falta `mpv` o `yt-dlp` en tu sistema, ejecuta `./scripts/setup-linux-deps.sh` (o instálalos desde tu gestor de paquetes). Para compilar desde fuente, consulta [Compilación para desarrolladores](#compilaci%C3%B3n-para-desarrolladores).

---

## Vista previa

<table>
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
- **8 Reproductores MP3 Fotorrealistas + Vista Moderna:** alterna al instante desde el botón **Estilo** o en **Ajustes** entre una vista moderna de portada grande y 8 carcasas físicas interactivas con **botón físico `LIKE` de dos estados reales** (apagado en contorno y presionado con retroiluminación LED):
  - *SpotMel DMG* · *Cyber Glass* · *Walkman Obsidian* · *Studio Modern* · *Atomic // 98* · *Classic Silver* · *Tape Deck 84* · *Titanium Hi-Fi*
- **12 estilos de color nocturnos:** personaliza el acento de toda la app entre *Azul hielo*, *Rosa neón*, *Esmeralda*, *Ámbar cálido*, *Violeta*, *Plata mono*, *Carmesí*, *Cian eléctrico*, *Coral fuego*, *Lima ácida*, *Índigo* y *Oro rosa*.
- **Rueda giratoria táctil de volumen:** gira el anillo central del MP3 para subir o bajar el volumen con indicador visual progresivo (`VOL XX%`).
- **Barra de progreso fluida y Aleatorio en 3 modos:** adelanta o retrocede sin tirones y alterna entre **Normal** (continúa exactamente en la siguiente pista de tu lista), **Aleatorio** (mezcla estrictamente dentro de la lista actual) y **Aleatorio + Recomendaciones** (`Recs`).
- **Reanudación exacta y gestos nativos:** recuerda el segundo exacto donde dejaste la canción incluso al cerrar la app, desliza horizontalmente a 120 FPS para añadir canciones a la cola y arrastra para abrir/minimizar el reproductor con fondo difuminado de tu app.

### Conexión OAuth, descargas offline y biblioteca
- **Inicio de sesión OAuth y sincronización de Me gusta:** conecta tu cuenta de Spotify mediante OAuth desde Ajustes para traer tus playlists y sincronizar tus *Me gusta* en ambos sentidos.
- **Reproducción offline instantánea:** cualquier canción ya descargada o archivo local se reproduce al instante desde tu dispositivo sin esperar la red.
- **Modo Offline automático:** detecta pérdida de conexión y filtra instantáneamente a tus descargas y archivos locales disponibles.
- **Descargas en segundo plano:** escritura atómica (`.part` → pista final) con indicadores visuales claros en cada fila.

### Atmósferas Pixel Art y experiencia extra
- **24 escenarios Pixel Art + Grupos con tus propios fondos:** 4 colecciones pixel art (*Noche lluviosa*, *Folklórico*, *Playero* y *Fiestas / Antros*, 6 escenas cada una) más la pestaña **Mis fondos**, donde puedes crear grupos personalizados (por ejemplo, álbumes de fotos o GIFs animados), elegir una imagen fija, rotarlas por pantalla o activar **Transición automática** (`8s–30s`) con deslizador continuo de visibilidad (`0%–100%`).
- **Splash y pantallas de carga con logo dibujado:** firma vectorial animada de SpotMel al iniciar y en las pantallas de carga internas.
- **Letras sincronizadas con auto-seguimiento, Ecualizador de 10 bandas y Jam:** letras en tiempo real que avanzan y resaltan automáticamente con la canción, ecualizador de 10 bandas y sesiones compartidas por HTTP local con token por invitado en red Wi-Fi.
- **Interfaz bilingüe (Español / English):** detección automática según el idioma del dispositivo con cambio instantáneo desde **Ajustes** o el cajón rápido de perfil.
- **Seguridad y actualizaciones automáticas:** credenciales guardadas cifradas en el dispositivo, política CSP en WebView y aviso instantáneo al abrir cuando existe una nueva versión en GitHub Releases.

---

## Arquitectura

SpotMel separa claramente la interfaz, el motor de estado/datos en Rust y los backends nativos de audio por plataforma ([ver detalle en `docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)):

| Capa | Tecnología | Responsabilidad |
| :--- | :--- | :--- |
| **UI / Frontend** | React 19, TypeScript, Zustand, Vite | Navegación móvil/escritorio, carcasas MP3 interactivas, vista moderna y atmósferas |
| **Core & Estado** | Rust (Tauri v2), Tokio, Reqwest, `rusqlite` | Cola determinista, aleatorio, caché SQLite (`spotmel.db`), letras y sesiones Jam |
| **Catálogo & Audio** | OAuth (Spotify) + YouTube Music | Catálogo unificado y emparejamiento inteligente de pistas |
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

## Aviso legal y naturaleza del proyecto

SpotMel es un proyecto **open-source de carácter personal y educativo** construido con fines de estudio e interoperabilidad multiplataforma. **No aloja, redistribuye ni comercializa archivos protegidos por derechos de autor**, no incluye contenido multimedia integrado, no almacena credenciales en servidores externos y no elude sistemas DRM: funciona estrictamente como cliente local en el dispositivo del usuario conectándose directamente con flujos públicos y bibliotecas propias del usuario.
