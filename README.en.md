# SpotMel

**🌐 [Español](README.md) | English**

**Cross-platform music player (Android + Linux)** built with **Tauri v2, Rust, React/TypeScript, SQLite, and Media3**, crafted from the ground up to combine a clean, atmospheric interface with **instant offline playback**, **optional library & Google Drive sync**, and a collection of **photorealistic retro MP3 hardware players** switchable in real time.

[![Version](https://img.shields.io/badge/version-v1.0.19--beta-4aa8ff?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/tag/v1.0.19)
[![License](https://img.shields.io/badge/license-MIT-8b5cf6?style=flat-square)](LICENSE)
[![Download APK](https://img.shields.io/badge/1--Click%20Download-Android%20APK%20(arm64)-34d399?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-android-arm64.apk)
[![Download Linux .deb](https://img.shields.io/badge/1--Click%20Download-Linux%20.deb%20(amd64)-1f6feb?style=flat-square)](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-linux-amd64.deb)
[![Landing Page](https://img.shields.io/badge/Landing-spotmel.me-38bdf8?style=flat-square)](https://spotmel.me/en/)

<table>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/spotmel-demo.gif" alt="SpotMel — Switching photorealistic retro MP3 skins, rotary volume wheel and tactile LED LIKE button" width="230" /><br />
      <b>Retro MP3 &amp; Rotary Wheel</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/atmosphere-demo.gif" alt="SpotMel — Live Pixel Art Atmosphere switcher and backdrop opacity slider" width="230" /><br />
      <b>Live Pixel Art Atmospheres</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/lyrics-demo.gif" alt="SpotMel — Synced lyrics with live Spotify-style translation" width="230" /><br />
      <b>Synced Lyrics &amp; Translation</b>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/welcome-demo.gif" alt="SpotMel v1.0.16 — Animated splash and welcome screen with Google Drive sign-in or local mode" width="230" /><br />
      <b>Welcome &amp; Sign-In</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/profile-wall-demo.gif" alt="SpotMel v1.0.16 — Interactive Profile Wall with 3D/pixel-art physics ornaments and SpotMel Summary carousel" width="230" /><br />
      <b>Profile Wall &amp; SpotMel Summary</b>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/custom-backgrounds-demo.gif" alt="SpotMel v1.0.16 — My backgrounds tab for custom photo/GIF groups and backdrop visibility slider" width="230" /><br />
      <b>Custom Backgrounds</b>
    </td>
  </tr>
</table>

---

## Quick Download (1-Click · Android & Linux)

> **Functional Beta (`v1.0.19`)** — Signed, optimized release binaries with zero debug overhead.

### Android (`arm64-v8a`)
1. **1-click direct APK:** [**`SpotMel-v1.0.19-android-arm64.apk`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-android-arm64.apk) (~40 MB) · or open [**Releases (`v1.0.19`)**](https://github.com/julesprog963-stack/SpotMel/releases/latest) (also works out of the box with **Obtainium** by pasting this repository URL).
2. Install the APK on your device (allow *"Install unknown apps"* if prompted). SpotMel automatically checks for new GitHub releases on launch and resume.

### Linux Desktop (`amd64` / `x86_64`)
- **Debian / Ubuntu / Mint (`.deb`):** [**`SpotMel-v1.0.19-linux-amd64.deb`**](https://github.com/julesprog963-stack/SpotMel/releases/latest/download/SpotMel-v1.0.19-linux-amd64.deb) (~13 MB) → `sudo apt install ./SpotMel-v1.0.19-linux-amd64.deb`
- **Other distros (Arch / Fedora / `.AppImage`):** only `.deb` binaries are published in `v1.0.19`; to build a local `.AppImage`, compile from source with `NO_STRIP=1 pnpm tauri build --bundles appimage` (see [Building from Source](#building-from-source)).
- Make sure `mpv` and `yt-dlp` are installed (`./scripts/setup-linux-deps.sh` or via your distro package manager). For building from source, see [Building from Source](#building-from-source).

---

## Preview

<table>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/widget-dmg.webp" alt="SpotMel DMG retro home-screen widget on Android" width="260" /><br />
      <b>Retro Android Widget</b><br />
      <sub>4 skins synced to your active shell</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mini-players-grid.webp" alt="8 retro mini-player bars synced with the active hardware shell" width="260" /><br />
      <b>8 Retro Mini-Players</b><br />
      <sub>Physical bottom bar synced to your skin</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/lyrics-translated.webp" alt="Spotify-style live translated lyrics" width="230" /><br />
      <b>Spotify-Style Lyric Translations</b><br />
      <sub>Live translation with offline cache</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/home.webp" alt="SpotMel Home with Night Rainy Atmosphere" width="230" /><br />
      <b>Home &amp; Catalog</b><br />
      <sub>Playlists, mixes &amp; downloads</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mp3-dmg.webp" alt="SpotMel DMG retro MP3 player over blurred app backdrop" width="230" /><br />
      <b>Retro MP3 (SpotMel DMG)</b><br />
      <sub>Rotary volume wheel &amp; blurred app backdrop</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/mp3-atomic.webp" alt="Atomic Purple 98 transparent hardware skin" width="230" /><br />
      <b>Atomic // 98 Shell</b><br />
      <sub>8 hardware skins + modern view</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="33%">
      <img src="docs/screenshots/quick-drawer.webp" alt="Quick profile drawer and 12 nocturnal color accents" width="230" /><br />
      <b>Quick Drawer &amp; 12 Accents</b><br />
      <sub>Nocturnal themes, Jam, queue &amp; players</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/settings-spotify.webp" alt="Bilingual language selector and Spotify login without API keys" width="230" /><br />
      <b>No-API Spotify &amp; Bilingual</b><br />
      <sub>WebView / sp_dc login &amp; instant language switch</sub>
    </td>
    <td align="center" width="33%">
      <img src="docs/screenshots/settings-drive.webp" alt="Spotify/YouTube Music deep links and private Google Drive backup settings" width="230" /><br />
      <b>Deep Links &amp; Google Drive</b><br />
      <sub>Direct links &amp; private drive.appdata backup</sub>
    </td>
  </tr>
</table>

---

## Key Features

### Hybrid Playback & Tactile Skins
- **8 Photorealistic Retro MP3 Players + Modern View:** switch instantaneously via the **Style** button or **Settings** between a clean modern full-cover player and 8 tactile physical hardware skins featuring **two-state physical `LIKE` button artwork** (unlit outline vs. LED-backlit pressed state):
  - *SpotMel DMG* · *Cyber Glass* · *Walkman Obsidian* · *Studio Modern* · *Atomic // 98* · *Classic Silver* · *Tape Deck 84* · *Titanium Hi-Fi*
- **8 Retro Mini-Players & Android Widgets:** the bottom bar matches your active shell with pixel LCD fonts; on Android, **home-screen widgets** ship in 4 retro skins with marquee titles plus playback and *Like* controls.
- **12 Nocturnal Color Accents:** customize the entire UI accent across *Ice Blue*, *Neon Pink*, *Emerald*, *Warm Amber*, *Violet*, *Mono Silver*, *Crimson*, *Electric Cyan*, *Fire Coral*, *Acid Lime*, *Indigo*, and *Rose Gold*.
- **Rotary Touch Volume Wheel & Crossfade (up to 12 s):** spin the MP3's center ring to dial volume smoothly (`VOL XX%`) and enable a smooth fade-in of up to **12 s** between tracks.
- **Smooth Scrubber & 3-Mode Shuffle:** instant seeking without stutter and clear cycling between **Normal**, **Shuffle** (fresh rotation prioritizing fewer repeats via `FewerRepeats`), and **Shuffle + Recommendations** (`Recs`).
- **Resilient Android Background Playback:** unified HTTP User-Agent, `WAKE_MODE_NETWORK`, `m4a` stream preference, and automatic retries on `403` / source errors.
- **Exact Position Resume & Native Gestures:** saves playback position per track across restarts, 120 FPS swipe-to-queue, and swipe-down/up player transitions over a live blurred app backdrop.

### Account Sync, Google Drive Backup & Offline Mode
- **Spotify Connection Without Developer App:** sign in via the integrated WebView (or paste a manual `sp_dc` cookie) in Settings to load your playlists and sync *Liked Songs* in both directions; local library caches stay on device after signing out.
- **Private Google Drive Backup (OAuth `drive.appdata`):** automatically backs up and restores your local profile, local playlists, *Liked Songs*, playback history, stats, and preferences inside your hidden Google Drive app data folder with zero intermediate servers.
- **Instant Local Playback:** downloaded tracks and local audio files start immediately from device storage without waiting on the network.
- **Automatic Offline Mode:** detects connection drops and switches your library filter seamlessly to locally cached/downloaded tracks.
- **Resilient Background Downloads, Wi-Fi-Only & Embedded Tags:** atomic file writes (`.part` → final track), **Download on Wi-Fi only** toggle to save mobile data, and embedded cover art/title/artist/album/lyrics (`lofty`) ready for USB drives or car stereos.
- **Accent-Insensitive Search & Source Switcher:** accent-insensitive filtering across your library, a direct **Spotify / YouTube Music** switcher inside Search, and fixed *Liked Songs* ordering.

### Pixel Art Atmospheres, Profile & Extras
- **24 Pixel Art Scenes + Custom Photo Groups:** 4 pixel-art packs (*Rainy Night*, *Folklórico*, *Coastal*, *Nightlife / Clubs*, 6 scenes each) plus **My backgrounds**, where you can organize uploaded photos or animated GIFs into custom groups, pick a fixed wallpaper, rotate per view, or enable **Auto-transition slideshow** (`8s–30s`) with continuous opacity control (`0%–100%`).
- **Profile Wall & *SpotMel Summary*:** editable local profile with physics-enabled ornaments, listening statistics summary, onboarding welcome screen, track share cards, and direct Spotify/YouTube Music deep-link opening.
- **Animated signature Splash & Loaders:** stroke-drawn SpotMel vector signature on app launch and internal loading screens.
- **Auto-Scrolling Synced Lyrics with Spotify-Style Translations, 10-Band EQ & Jam:** live highlighted lyrics with a **Translate / Original** toggle powered by **unlimited offline on-device translation on Android (ML Kit)** after a one-time language model download (MyMemory fallback on Linux), permanent SQLite caching, improved accent-insensitive fallback (`lrclib` + `lyrics.ovh`), 10-band equalizer, and local Wi-Fi Jam rooms with per-guest auth tokens.
- **Bilingual UI (English / Español):** automatic OS locale detection with instant switching from **Settings** or the quick mobile profile drawer.
- **Hardened Security & Auto-Update Prompts:** encrypted token storage on device, strict WebView CSP, Android WebView renderer/activity recovery (`onRenderProcessGone` + `ActivityRequested`), and automatic update alerts when a new GitHub release ships.

---

## Architecture

SpotMel separates the React/Zustand UI, Rust state/storage core, and native platform audio engines ([see `docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for details):

| Layer | Stack | Responsibility |
| :--- | :--- | :--- |
| **UI / Frontend** | React 19, TypeScript, Zustand, Vite | Responsive mobile/desktop UI, interactive MP3 skins, modern view, profile wall, windowed 3k+ track lists |
| **Core & State** | Rust (Tauri v2), Tokio, Reqwest, `rusqlite` | Deterministic queue, shuffle modes, encrypted SQLite cache (`spotmel.db`), Google Drive sync, lyrics, Jam rooms |
| **Catalog & Matching** | Spotify (WebView / `sp_dc`) + YouTube Music | Dual metadata resolution and automatic multi-source public audio matching |
| **Android Backend** | Kotlin, Media3 / ExoPlayer, NewPipeExtractor, JNI | Background foreground service playback, MediaSession controls, deep links, resilient downloads |
| **Linux Backend** | `mpv` (IPC socket), `yt-dlp`, MPRIS v2 D-Bus | Gapless playback, system tray icon, desktop media keys |

---

## Building from Source

### Prerequisites
- **Node.js 22+** (`22.22.2+` to run `pnpm test`) and **pnpm**
- **Rust (`rustup`)** stable toolchain (plus `aarch64-linux-android` target for Android)
- **Linux:** `./scripts/setup-linux-deps.sh` (`mpv`, `yt-dlp`, GTK/WebKit libs for Tauri)
- **Android:** Android SDK + NDK + JDK 21

### Common Commands

```bash
# Install JS dependencies
pnpm install

# Run desktop app (Linux)
pnpm tauri dev

# Run on Android device over USB (adb)
pnpm tauri android dev

# Build release Android APK (arm64)
pnpm tauri android build --target aarch64 --apk
```

---

## Acknowledgments

> Special thanks to my beloved girlfriend Melissa, who opened up my musical horizon — every beautiful song sounds like her.

---

## Disclaimer & Project Nature

SpotMel is a **personal, open-source, educational project** built to explore cross-platform audio architecture and hardware-inspired UI design. **It does not host, redistribute, or monetize copyrighted media**, ships no bundled audio, stores no credentials on third-party servers, and does not circumvent DRM: it operates strictly as a local client on the user's device interacting with public streams and user-authorized libraries.
