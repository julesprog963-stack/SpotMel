const english = document.documentElement.lang === "en";
const assetRoot = new URL("./assets/", document.currentScript.src);
const language = english ? "en" : "es";
const messages = english
  ? {
      skin: (name) => `${name} player skin`,
      paused: "Paused",
      playing: "Playing",
      play: "Play audio preview",
      pause: "Pause audio preview",
      audioError: "Audio unavailable",
    }
  : {
      skin: (name) => `Carcasa ${name} de SpotMel`,
      paused: "En pausa",
      playing: "Reproduciendo",
      play: "Reproducir muestra de audio",
      pause: "Pausar muestra de audio",
      audioError: "Audio no disponible",
    };

// Screen and wheel positions from src/components/hardware/skinLayouts.json.
const skins = [
  { file: "atomic", name: "Atomic // 98", ratio: 0.53966, screen: [5.5679, 8.774, 87.9733, 32.4519], wheel: [49.444, 70.433] },
  { file: "walkman", name: "Walkman Obsidian", ratio: 0.54783, screen: [7.7098, 9.8137, 85.941, 32.1739], wheel: [50.34, 70.559] },
  { file: "cassette", name: "Tape Deck 84", ratio: 0.53571, screen: [10.1075, 9.9078, 82.1505, 37.6728], wheel: [50.753, 72.811] },
  { file: "classic", name: "Classic Silver", ratio: 0.53358, screen: [5.492, 9.6459, 88.3295, 32.6007], wheel: [49.657, 70.941] },
  { file: "cyber", name: "Cyber Glass", ratio: 0.55607, screen: [9.3555, 10.4046, 81.9127, 30.7514], wheel: [49.895, 69.712] },
  { file: "minimal", name: "Studio Modern", ratio: 0.50451, screen: [8.5011, 9.0293, 85.906, 45.7111], wheel: [51.454, 76.298] },
  { file: "titanium", name: "Titanium Hi-Fi", ratio: 0.5447, screen: [7.6586, 9.5352, 86.2144, 32.3004], wheel: [50.766, 70.799] },
  { file: "dmg", name: "SpotMel DMG", ratio: 0.60388, screen: [18.5383, 15.8235, 63.1016, 26.803], wheel: [50.089, 71.151] },
];

// Hit regions used by the physical buttons in the app.
const hardwareButtons = {
  dmg: [[72.906, 6.351, 17.112, 3.445], [45.455, 87.729, 9.269, 4.952]],
  cyber: [[70.686, 4.277, 20.374, 3.931], [44.491, 87.168, 10.811, 4.855]],
  walkman: [[71.655, 4.596, 20.408, 3.975], [44.218, 88.447, 11.791, 4.472]],
  minimal: [[74.049, 3.499, 19.016, 3.499], [45.638, 91.196, 11.633, 4.402]],
  atomic: [[70.824, 2.644, 20.935, 4.087], [43.653, 88.101, 11.581, 4.808]],
  classic: [[71.167, 3.541, 20.595, 3.907], [43.707, 88.523, 11.899, 4.884]],
  cassette: [[72.258, 4.032, 19.785, 3.802], [46.022, 88.825, 11.183, 4.839]],
  titanium: [[72.21, 3.814, 19.912, 3.814], [45.295, 88.796, 11.379, 4.768]],
};
const shellKeyRects = {
  dmg: [[14.26, 50.054, 11.408, 6.889], [74.332, 50.054, 11.408, 6.889], [13.725, 87.729, 9.269, 4.952], [29.59, 87.729, 9.269, 4.952], [61.319, 87.729, 9.269, 4.952], [77.184, 87.729, 9.269, 4.952], [30.62368, 68.07293, 10.196119999999999, 6.15714], [59.3582, 68.07293, 10.196119999999999, 6.15714], [44.990939999999995, 59.117090000000005, 10.196119999999999, 6.15714], [44.990939999999995, 77.02877, 10.196119999999999, 6.15714]],
  cyber: [[8.732, 46.127, 12.89, 7.168], [78.17, 46.127, 12.89, 7.168], [8.732, 87.168, 10.811, 4.855], [26.611, 87.168, 10.811, 4.855], [62.37, 87.168, 10.811, 4.855], [80.249, 87.168, 10.811, 4.855], [26.49436, 66.30337, 12.25774, 6.81626], [61.0389, 66.30337, 12.25774, 6.81626], [43.76663, 56.38881, 12.25774, 6.81626], [43.76663, 76.21793, 12.25774, 6.81626]],
  walkman: [[7.937, 46.087, 13.152, 7.205], [79.138, 46.087, 13.152, 7.205], [8.163, 88.447, 11.791, 4.472], [26.304, 88.447, 11.791, 4.472], [62.358, 88.447, 11.791, 4.472], [80.272, 88.447, 11.791, 4.472], [27.864199999999997, 67.33463, 11.7733, 6.44974], [61.043499999999995, 67.33463, 11.7733, 6.44974], [44.45385, 57.953190000000006, 11.7733, 6.44974], [44.45385, 76.71607, 11.7733, 6.44974]],
  minimal: [[8.725, 57.901, 12.528, 6.321], [81.432, 57.901, 12.528, 6.321], [8.949, 91.196, 11.633, 4.402], [27.293, 91.196, 11.633, 4.402], [63.982, 91.196, 11.633, 4.402], [82.327, 91.196, 11.633, 4.402], [30.03156, 73.46726, 11.22154, 5.66148], [61.655899999999995, 73.46726, 11.22154, 5.66148], [45.84373, 65.23237999999999, 11.22154, 5.66148], [45.84373, 81.70214, 11.22154, 5.66148]],
  atomic: [[6.459, 45.192, 13.363, 7.212], [79.287, 45.192, 13.363, 7.212], [6.682, 88.101, 11.581, 4.808], [25.167, 88.101, 11.581, 4.808], [62.138, 88.101, 11.581, 4.808], [80.624, 88.101, 11.581, 4.808], [24.74876, 66.94209000000001, 12.93534, 6.9808200000000005], [61.2029, 66.94209000000001, 12.93534, 6.9808200000000005], [42.97583, 56.78817, 12.93534, 6.9808200000000005], [42.97583, 77.09601, 12.93534, 6.9808200000000005]],
  classic: [[7.094, 46.154, 13.272, 7.082], [78.719, 46.154, 13.272, 7.082], [7.323, 88.523, 11.899, 4.884], [25.4, 88.523, 11.899, 4.884], [61.785, 88.523, 11.899, 4.884], [79.863, 88.523, 11.899, 4.884], [25.43728, 67.55591, 12.68652, 6.7691799999999995], [61.19019999999999, 67.55591, 12.68652, 6.7691799999999995], [43.31374, 57.70983, 12.68652, 6.7691799999999995], [43.31374, 77.40199, 12.68652, 6.7691799999999995]],
  cassette: [[10.323, 49.309, 12.903, 6.912], [80.0, 49.309, 12.903, 6.912], [10.753, 88.825, 11.183, 4.839], [28.387, 88.825, 11.183, 4.839], [63.656, 88.825, 11.183, 4.839], [81.29, 88.825, 11.183, 4.839], [27.630319999999998, 69.56727, 12.111880000000001, 6.48846], [61.763799999999996, 69.56727, 12.111880000000001, 6.48846], [44.69706, 60.129509999999996, 12.111880000000001, 6.48846], [44.69706, 79.00502999999999, 12.111880000000001, 6.48846]],
  titanium: [[10.284, 46.484, 12.691, 6.913], [80.088, 46.484, 12.691, 6.913], [10.503, 88.796, 11.379, 4.768], [27.79, 88.796, 11.379, 4.768], [63.02, 88.796, 11.379, 4.768], [80.306, 88.796, 11.379, 4.768], [27.973360000000003, 67.54701, 11.938740000000001, 6.50298], [61.6189, 67.54701, 11.938740000000001, 6.50298], [44.796130000000005, 58.08813, 11.938740000000001, 6.50298], [44.796130000000005, 77.00589, 11.938740000000001, 6.50298]],
};
const likedTracks = new Set();
const shellStyle = document.querySelector(".shell-style");
const shellLike = document.querySelector(".shell-like");

const skinControls = document.querySelectorAll(".carousel-controls");
const skinStrip = document.querySelector(".skin-strip");
const thumbnails = [...skinStrip.querySelectorAll(".skin-thumb")];
const galleryPhoto = document.querySelector("#gallery-photo");
const galleryName = document.querySelector("#gallery-name");
const galleryCount = document.querySelector("#gallery-count");
const device = document.querySelector(".player-device");
const playerPhoto = document.querySelector("#player-photo");
const skinName = document.querySelector("#skin-name");
const skinCount = document.querySelector("#skin-count");
const playback = document.querySelector("#player-audio");
const playButton = document.querySelector(".wheel-play");
const playIcon = playButton.querySelector("use");
const audioState = document.querySelector("#audio-state");
const progress = document.querySelector("#audio-progress");
const showcase = document.querySelector(".demo video");
const formatIndex = (index) => String(index).padStart(2, "0");

let activeSkin = 0;
skinControls.forEach((controls) => { controls.hidden = false; });
playButton.hidden = false;

function selectSkin(index) {
  activeSkin = index;
  const { file, name, ratio, screen, wheel } = skins[index];
  const [left, top, width, height] = screen;
  const [wheelX, wheelY] = wheel;

  device.dataset.skin = file;
  device.style.setProperty("--device-ratio", ratio);
  device.style.setProperty("--screen-left", `${left}%`);
  device.style.setProperty("--screen-top", `${top}%`);
  device.style.setProperty("--screen-width", `${width}%`);
  device.style.setProperty("--screen-height", `${height}%`);
  device.style.setProperty("--wheel-x", `${wheelX}%`);
  device.style.setProperty("--wheel-y", `${wheelY}%`);
  const position = `${formatIndex(index + 1)} / ${formatIndex(skins.length)}`;
  const picture = new URL(`skins/${file}.webp`, assetRoot);
  playerPhoto.src = picture;
  for (const [button, rect] of [[shellStyle, hardwareButtons[file][0]], [shellLike, hardwareButtons[file][1]]]) {
    const [left, top, width, height] = rect;
    Object.assign(button.style, { left: `${left}%`, top: `${top}%`, width: `${width}%`, height: `${height}%` });
  }
  device.querySelectorAll("[data-shell-key]").forEach((button, i) => {
    const [left, top, width, height] = shellKeyRects[file][i];
    Object.assign(button.style, { left: `${left}%`, top: `${top}%`, width: `${width}%`, height: `${height}%` });
  });
  galleryPhoto.src = picture;
  playerPhoto.alt = messages.skin(name);
  galleryPhoto.alt = playerPhoto.alt;
  skinCount.textContent = position;
  galleryCount.textContent = position;
  skinName.textContent = name;
  galleryName.textContent = name;
  thumbnails.forEach((thumbnail, itemIndex) => {
    thumbnail.setAttribute("aria-pressed", String(itemIndex === index));
  });
}

selectSkin(activeSkin);

skinControls.forEach((controls) => {
  controls.addEventListener("click", (event) => {
    const button = event.target.closest("button[data-direction]");
    if (!button) return;

    const next = (activeSkin + Number(button.dataset.direction) + skins.length) % skins.length;
    moveShell(next, Number(button.dataset.direction));

    if (controls.closest(".gallery-preview")) {
      const track = skinStrip.getBoundingClientRect();
      const thumbnail = thumbnails[next].getBoundingClientRect();
      const delta = thumbnail.left < track.left
        ? thumbnail.left - track.left
        : Math.max(0, thumbnail.right - track.right);
      skinStrip.scrollBy({ left: delta });
    }
  });
});

thumbnails.forEach((thumbnail, index) => {
  thumbnail.disabled = false;
  thumbnail.addEventListener("pointerenter", (event) => {
    if (event.pointerType === "mouse" && index !== activeSkin) moveShell(index, Math.sign(index - activeSkin));
  });
  thumbnail.addEventListener("click", () => moveShell(index, Math.sign(index - activeSkin)));
});

playButton.addEventListener("click", async () => {
  if (!playback.paused) {
    playback.pause();
    return;
  }

  try {
    await playback.play();
  } catch {
    audioState.textContent = messages.audioError;
  }
});

function renderPlayback() {
  const playing = !playback.paused && !playback.ended;
  playIcon.setAttribute("href", playing ? "#pause-icon" : "#play-icon");
  playButton.setAttribute("aria-label", playing ? messages.pause : messages.play);
  audioState.textContent = playing ? messages.playing : messages.paused;
}

playback.addEventListener("play", () => {
  showcase.pause();
  renderPlayback();
});
playback.addEventListener("pause", renderPlayback);
playback.addEventListener("ended", renderPlayback);
playback.addEventListener("loadedmetadata", () => { progress.max = playback.duration; });
playback.addEventListener("timeupdate", () => { progress.value = playback.currentTime; });
showcase.addEventListener("play", () => playback.pause());

async function loadLatestRelease() {
  const repository = "julesprog963-stack/SpotMel";
  const githubRepo = `https://github.com/${repository}`;
  const response = await fetch(`https://api.github.com/repos/${repository}/releases/latest`, {
    cache: "no-cache",
  });

  if (!response.ok) return;

  const release = await response.json();
  const tag = release.tag_name;
  if (typeof tag !== "string" || !Array.isArray(release.assets)) return;

  const tagUrl = `${githubRepo}/releases/tag/${encodeURIComponent(tag)}`;
  document.querySelectorAll("[data-latest-release]").forEach((link) => { link.href = tagUrl; });

  const asset = release.assets.find(({ name, browser_download_url: url }) =>
    typeof name === "string"
    && /(?:arm64(?:-v8a)?|aarch64)\.apk$/i.test(name)
    && typeof url === "string"
    && url.startsWith(`${githubRepo}/releases/download/`)
  );
  const debAsset = release.assets.find(({ name, browser_download_url: url }) =>
    typeof name === "string"
    && /\.deb$/i.test(name)
    && typeof url === "string"
    && url.startsWith(`${githubRepo}/releases/download/`)
  );
  const appImageAsset = release.assets.find(({ name, browser_download_url: url }) =>
    typeof name === "string"
    && /\.AppImage$/i.test(name)
    && typeof url === "string"
    && url.startsWith(`${githubRepo}/releases/download/`)
  );

  if (debAsset) {
    document.querySelectorAll("[data-latest-deb]").forEach((link) => { link.href = debAsset.browser_download_url; });
    const debLabel = document.querySelector("[data-deb-label]");
    if (debLabel) debLabel.textContent = `Linux .deb (${tag})`;
  }
  if (appImageAsset) {
    document.querySelectorAll("[data-latest-appimage]").forEach((link) => {
      link.href = appImageAsset.browser_download_url;
      link.hidden = false;
    });
    const aiLabel = document.querySelector("[data-appimage-label]");
    if (aiLabel) aiLabel.textContent = `Linux .AppImage (${tag})`;
  }

  if (!asset) {
    document.querySelector("#release-info").textContent = `${tag} · GitHub Releases`;
    return;
  }

  document.querySelectorAll("[data-latest-apk]").forEach((link) => { link.href = asset.browser_download_url; });

  const details = [tag];
  if (Number.isFinite(asset.size) && asset.size > 0) {
    const size = new Intl.NumberFormat(language, { maximumFractionDigits: 1 }).format(asset.size / 1_000_000);
    details.push(`${size} MB`);
  }
  document.querySelector("#release-info").textContent = [...details, debAsset ? "Android & Linux" : "Android ARM64"].join(" · ");
  document.querySelector("[data-download-label]").textContent = english ? `Download APK (${tag})` : `Descargar APK (${tag})`;
  document.querySelector("[data-release-name]").textContent = asset.name;
  document.querySelector("[data-release-meta]").textContent = details.join(" · ");
  document.querySelector(".release-file").hidden = false;

  const digest = typeof asset.digest === "string" && /^sha256:[a-f0-9]{64}$/i.test(asset.digest)
    ? asset.digest.slice(7)
    : null;
  if (digest) {
    document.querySelector("[data-release-digest]").textContent = digest;
    document.querySelector(".release-digest").hidden = false;
  }
}

// The links in the HTML already lead to GitHub's latest release if the API is unavailable.
loadLatestRelease().catch(() => {});

document.querySelector(".release-copy").addEventListener("click", async () => {
  const checksum = document.querySelector("[data-release-digest]");
  const status = document.querySelector(".copy-status");
  try {
    await navigator.clipboard.writeText(checksum.textContent);
    status.textContent = english ? "Checksum copied" : "SHA-256 copiado";
  } catch {
    const selection = window.getSelection();
    const range = document.createRange();
    range.selectNodeContents(checksum);
    selection.removeAllRanges();
    selection.addRange(range);
    status.textContent = english ? "Checksum selected" : "SHA-256 seleccionado";
  }
});

const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");
const tracks = [...document.querySelectorAll("[data-track]")];
const trackTitle = document.querySelector("#track-title");
const deckDownload = document.querySelector("#deck-download");
const deckSeek = document.querySelector("#deck-seek");
const deckVolume = document.querySelector("#deck-volume");
const deckPlay = document.querySelector(".deck-play");
const deckFavorite = document.querySelector(".deck-favorite");
let trackIndex = 0;
playback.volume = Number(deckVolume.value) / 100;

async function selectTrack(index, shouldPlay = !playback.paused) {
  if (index !== trackIndex) {
    trackIndex = index;
    const track = tracks[index];
    const file = new URL(`classical/${track.dataset.track}.mp3`, assetRoot);
    playback.src = file;
    deckDownload.href = file;
    trackTitle.textContent = track.querySelector("strong").textContent;
    deckSeek.value = progress.value = 0;
    tracks.forEach((button, i) => button.setAttribute("aria-pressed", String(i === index)));
    updateLike();
    updateLcd();
  }
  if (shouldPlay && playback.paused) {
    try {
      await playback.play();
    } catch (error) {
      if (trackIndex === index && error.name !== "AbortError") audioState.textContent = messages.audioError;
    }
  }
}

tracks.forEach((button, index) => button.addEventListener("click", () => selectTrack(index, true)));
document.querySelectorAll("[data-track-step]").forEach((button) => {
  button.addEventListener("click", () => {
    selectTrack((trackIndex + Number(button.dataset.trackStep) + tracks.length) % tracks.length);
  });
});
deckPlay.addEventListener("click", () => playButton.click());
deckFavorite.addEventListener("click", () => shellLike.click());
const panelButtons = [...document.querySelectorAll("[data-deck-panel]")];
panelButtons.forEach((button) => {
  button.addEventListener("click", () => {
    const opening = button.getAttribute("aria-expanded") === "false";
    panelButtons.forEach((control) => {
      const visible = control === button && opening;
      control.setAttribute("aria-expanded", String(visible));
      document.getElementById(control.dataset.deckPanel).hidden = !visible;
    });
  });
});
const deckScenes = [...document.querySelectorAll("[data-preview-scene]")];
deckScenes.forEach((button) => button.addEventListener("click", () => {
  const artwork = new URL(`${button.dataset.previewScene}.webp`, assetRoot);
  document.querySelector(".player-display").style.setProperty("--deck-scene", `url("${artwork}")`);
  deckScenes.forEach((scene) => scene.setAttribute("aria-pressed", String(scene === button)));
}));
deckVolume.addEventListener("input", () => {
  playback.volume = Number(deckVolume.value) / 100;
});
deckSeek.addEventListener("input", () => {
  if (Number.isFinite(playback.duration)) playback.currentTime = Number(deckSeek.value);
});
playback.addEventListener("loadedmetadata", () => { deckSeek.max = playback.duration; });
playback.addEventListener("timeupdate", () => { deckSeek.value = playback.currentTime; });


const deck = document.querySelector(".player-display");
const wrapSkin = (index) => (index + skins.length) % skins.length;
let swipe;
let shellGhost;

function paintGhost(direction, offset) {
  const skin = skins[wrapSkin(activeSkin + direction)];
  if (!shellGhost) {
    shellGhost = new Image();
    shellGhost.className = "shell-ghost";
    shellGhost.alt = "";
    deck.append(shellGhost);
  }
  const src = new URL(`skins/${skin.file}.webp`, assetRoot).href;
  if (shellGhost.src !== src) shellGhost.src = src;
  shellGhost.style.width = `${device.offsetHeight * skin.ratio}px`;
  shellGhost.style.transform = `translateX(calc(-50% + ${direction * deck.clientWidth + offset}px))`;
}

function clearShellDrag() {
  shellGhost?.remove();
  shellGhost = null;
  device.style.removeProperty("transform");
  device.style.removeProperty("opacity");
}

function moveShell(index, direction, offset = 0, galleryOffset = 0) {
  if (index === activeSkin) return;
  const clone = device.cloneNode(true);
  const outgoingGallery = galleryDevice.cloneNode(true);
  const width = deck.clientWidth;
  const easing = "cubic-bezier(.22,1,.36,1)";
  clearShellDrag();
  device.getAnimations().forEach((animation) => animation.cancel());
  selectSkin(index);
  updateLike();
  syncGallery();
  if (reduceMotion.matches) return;
  animateGallery(outgoingGallery, direction, galleryOffset);
  clone.classList.add("shell-outgoing");
  clone.removeAttribute("style");
  clone.style.cssText = device.style.cssText;
  const previous = skins.find((skin) => skin.file === clone.dataset.skin);
  clone.style.setProperty("--device-ratio", previous.ratio);
  const [left, top, screenWidth, height] = previous.screen;
  for (const [name, value] of Object.entries({left, top, width: screenWidth, height})) {
    clone.style.setProperty(`--screen-${name}`, `${value}%`);
  }
  clone.style.setProperty("--wheel-x", `${previous.wheel[0]}%`);
  clone.style.setProperty("--wheel-y", `${previous.wheel[1]}%`);
  clone.inert = true;
  clone.setAttribute("aria-hidden", "true");
  clone.querySelectorAll("[id]").forEach((element) => element.removeAttribute("id"));
  deck.querySelector(".shell-outgoing")?.remove();
  deck.append(clone);
  const duration = 420;
  clone.animate([
    { transform: `translateX(calc(-50% + ${offset}px))`, opacity: 1 },
    { transform: `translateX(calc(-50% - ${direction * width}px))`, opacity: 0 },
  ], { duration, easing }).finished.then(() => clone.remove(), () => clone.remove());
  device.animate([
    { transform: `translateX(${direction * width + offset}px)`, opacity: .38 },
    { transform: "translateX(0)", opacity: 1 },
  ], { duration, easing });
}

deck.addEventListener("pointerdown", (event) => {
  if (!event.isPrimary || event.button !== 0 || event.target.closest("button, input, progress")) return;
  swipe = { id: event.pointerId, x: event.clientX, y: event.clientY, offset: 0 };
});
deck.addEventListener("pointermove", (event) => {
  if (swipe?.id !== event.pointerId) return;
  const x = event.clientX - swipe.x;
  const y = event.clientY - swipe.y;
  if (!swipe.offset && Math.abs(x) < Math.max(9, Math.abs(y))) return;
  deck.setPointerCapture(event.pointerId);
  swipe.offset = Math.max(-deck.clientWidth, Math.min(deck.clientWidth, x));
  if (reduceMotion.matches) return;
  device.style.transform = `translateX(${swipe.offset}px)`;
  device.style.opacity = String(1 - Math.abs(swipe.offset) / deck.clientWidth * .55);
  paintGhost(x < 0 ? 1 : -1, swipe.offset);
});
function endSwipe(event) {
  if (swipe?.id !== event.pointerId) return;
  const { offset } = swipe;
  swipe = null;
  if (event.type === "pointerup" && Math.abs(offset) > Math.min(64, deck.clientWidth * .18)) {
    const direction = offset < 0 ? 1 : -1;
    moveShell(wrapSkin(activeSkin + direction), direction, offset);
    return;
  }
  clearShellDrag();
  if (offset && !reduceMotion.matches) device.animate(
    [{ transform: `translateX(${offset}px)` }, { transform: "translateX(0)" }],
    { duration: 200, easing: "ease-out" },
  );
}
for (const event of ["pointerup", "pointercancel", "lostpointercapture"]) deck.addEventListener(event, endSwipe);

const lcdShuffle = document.querySelector("#lcd-shuffle");
const elapsed = document.querySelector("#lcd-elapsed");
const remaining = document.querySelector("#lcd-remaining");
const timeLabel = (seconds) => `${Math.floor(seconds / 60)}:${formatIndex(Math.floor(seconds % 60))}`;
function updateLcd() {
  elapsed.textContent = timeLabel(playback.currentTime);
  remaining.textContent = `−${timeLabel(Number.isFinite(playback.duration) ? Math.max(0, playback.duration - playback.currentTime) : 0)}`;
  document.querySelector("#lcd-vol").textContent = `${Math.round(playback.volume * 100)}%`;
  document.querySelector("#lcd-count").textContent = `${formatIndex(trackIndex + 1)} / ${formatIndex(tracks.length)}`;
  const track = tracks[trackIndex];
  const artist = track.querySelector("small").textContent;
  document.querySelector("#lcd-artist").textContent = artist;
  const cover = document.querySelector("#lcd-cover");
  const coverUrl = new URL(`${track.dataset.cover}.webp`, assetRoot).href;
  if (cover.src !== coverUrl) cover.src = coverUrl;
  document.querySelector("#deck-title").textContent = trackTitle.textContent;
  document.querySelector("#deck-artist").textContent = artist;
  document.querySelector("#deck-elapsed").textContent = elapsed.textContent;
  document.querySelector("#deck-remaining").textContent = remaining.textContent;
  const volumeLabel = document.querySelector("#lcd-vol").textContent;
  document.querySelector("#deck-volume-value").textContent = volumeLabel;
  deckVolume.style.setProperty("--fill", volumeLabel);
  deckSeek.style.setProperty("--fill", `${Number.isFinite(playback.duration) ? playback.currentTime / playback.duration * 100 : 0}%`);
  deckPlay.querySelector("use").setAttribute("href", playIcon.getAttribute("href"));
  deckPlay.setAttribute("aria-label", playButton.getAttribute("aria-label"));
  device.dataset.playing = String(!playback.paused && !playback.ended);
  syncGalleryLcd();
}
lcdShuffle.addEventListener("click", () => {
  const shuffle = lcdShuffle.getAttribute("aria-pressed") === "true";
  lcdShuffle.setAttribute("aria-pressed", String(!shuffle));
  document.querySelector(".deck-shuffle").setAttribute("aria-pressed", String(!shuffle));
  syncGalleryLcd();
});
playback.addEventListener("ended", () => {
  const random = lcdShuffle.getAttribute("aria-pressed") === "true";
  if (!random && trackIndex === tracks.length - 1) return;
  const step = random ? 1 + Math.floor(Math.random() * (tracks.length - 1)) : 1;
  selectTrack((trackIndex + step) % tracks.length, true);
});
for (const event of ["play", "pause", "ended", "timeupdate", "volumechange", "loadedmetadata"]) playback.addEventListener(event, updateLcd);
function updateLike() {
  const liked = likedTracks.has(trackIndex);
  shellLike.setAttribute("aria-pressed", String(liked));
  deckFavorite.setAttribute("aria-pressed", String(liked));
  const suffix = liked ? "_liked" : "";
  playerPhoto.src = new URL(`skins/${skins[activeSkin].file}${suffix}.webp`, assetRoot);
  galleryDevice.querySelector(".gallery-shell-photo").src = playerPhoto.src;
  galleryDevice.querySelector(".shell-like").setAttribute("aria-pressed", String(liked));
}
shellStyle.addEventListener("click", openStyles);
shellLike.addEventListener("click", () => {
  const index = trackIndex;
  if (!likedTracks.delete(index)) likedTracks.add(index);
  updateLike();
});

const galleryStage = document.querySelector(".gallery-display");
galleryStage.classList.add("player-display");
const galleryDevice = device.cloneNode(true);
galleryDevice.querySelectorAll("[id]").forEach((node) => {
  node.dataset.mirror = node.id;
  node.removeAttribute("id");
});
galleryDevice.querySelector('[data-mirror="player-photo"]').classList.add("gallery-shell-photo");
galleryPhoto.hidden = true;
galleryStage.append(galleryDevice);

function syncGalleryLcd() {
  galleryDevice.dataset.playing = device.dataset.playing;
  for (const node of galleryDevice.querySelectorAll("[data-mirror]")) {
    const source = document.getElementById(node.dataset.mirror);
    if (node.matches("progress")) {
      node.max = source.max;
      node.value = source.value;
    } else if (node.matches("img")) {
      if (node.src !== source.src) node.src = source.src;
    } else if (node.matches("button")) {
      node.setAttribute("aria-pressed", source.getAttribute("aria-pressed"));
    } else {
      node.textContent = source.textContent;
    }
  }
  const galleryPlay = galleryDevice.querySelector(".wheel-play");
  galleryPlay.setAttribute("aria-label", playButton.getAttribute("aria-label"));
  galleryPlay.querySelector("use").setAttribute("href", playIcon.getAttribute("href"));
}

function syncGallery() {
  galleryDevice.style.cssText = device.style.cssText;
  galleryDevice.dataset.skin = device.dataset.skin;
  galleryDevice.querySelector(".gallery-shell-photo").alt = playerPhoto.alt;
  for (const type of [".shell-style", ".shell-like"]) {
    galleryDevice.querySelector(type).style.cssText = device.querySelector(type).style.cssText;
  }
  galleryDevice.querySelectorAll("[data-shell-key]").forEach((button, i) => {
    button.style.cssText = device.querySelectorAll("[data-shell-key]")[i].style.cssText;
  });
  syncGalleryLcd();
}

function animateGallery(outgoing, direction, offset) {
  galleryStage.querySelector(".shell-outgoing")?.remove();
  outgoing.classList.add("shell-outgoing");
  outgoing.inert = true;
  outgoing.setAttribute("aria-hidden", "true");
  galleryStage.append(outgoing);
  const distance = direction * galleryStage.clientWidth;
  const timing = { duration: 460, easing: "cubic-bezier(.22,1,.36,1)" };
  outgoing.animate([
    { transform: `translateX(calc(-50% + ${offset}px))`, opacity: 1 },
    { transform: `translateX(calc(-50% - ${distance}px))`, opacity: .15 },
  ], timing).finished.then(() => outgoing.remove(), () => outgoing.remove());
  galleryDevice.getAnimations().forEach((animation) => animation.cancel());
  galleryDevice.animate([
    { transform: `translateX(${distance + offset}px) rotateY(${-direction * 12}deg)`, opacity: .15 },
    { transform: "translateX(0)", opacity: 1 },
  ], timing);
}

galleryDevice.addEventListener("click", (event) => {
  const button = event.target.closest("button");
  if (!button) return;
  if (button.matches(".wheel-play")) playButton.click();
  if (button.matches(".shell-style")) shellStyle.click();
  if (button.matches(".shell-like")) shellLike.click();
  if (button.dataset.shellKey) runShellKey(button.dataset.shellKey);
  if (button.matches('[data-mirror="lcd-shuffle"]')) {
    lcdShuffle.click();
    syncGalleryLcd();
  }
});
let galleryStart;
galleryStage.addEventListener("pointerdown", (event) => {
  if (event.isPrimary && event.button === 0 && !event.target.closest("button, progress")) {
    galleryStart = { x: event.clientX, y: event.clientY };
    galleryStage.setPointerCapture(event.pointerId);
  }
});
galleryStage.addEventListener("pointermove", (event) => {
  if (!galleryStart || reduceMotion.matches) return;
  const dx = event.clientX - galleryStart.x;
  const dy = event.clientY - galleryStart.y;
  if (Math.abs(dx) > Math.max(8, Math.abs(dy))) {
    galleryDevice.style.transform = `translateX(${dx * .72}px)`;
  }
});
galleryStage.addEventListener("pointerup", (event) => {
  if (!galleryStart) return;
  const dx = event.clientX - galleryStart.x;
  const dy = event.clientY - galleryStart.y;
  galleryStart = undefined;
  galleryDevice.style.removeProperty("transform");
  if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy)) {
    const direction = dx < 0 ? 1 : -1;
    moveShell(wrapSkin(activeSkin + direction), direction, 0, dx * .72);
  }
});
galleryStage.addEventListener("pointercancel", () => {
  galleryStart = undefined;
  galleryDevice.style.removeProperty("transform");
});
updateLcd();

function mountImmersiveStage(stage, panels, prefix, onChange) {
  const back = stage.querySelector(`[data-${prefix}-step="-1"]`);
  const next = stage.querySelector(`[data-${prefix}-step="1"]`);
  const position = stage.querySelector(`#${prefix === "chapter" ? "story" : prefix}-position`);
  let index = 0;
  let moving = false;
  let lastWheel = -Infinity;
  let wheelUsed = false;
  let wheelDistance = 0;
  let touch;

  function update() {
    panels.forEach((panel, i) => {
      panel.inert = i !== index;
      panel.classList.toggle("is-current", i === index);
    });
    position.textContent = `${formatIndex(index + 1)} / ${formatIndex(panels.length)}`;
    back.disabled = index === 0;
    next.disabled = index === panels.length - 1;
    onChange(index);
  }

  function go(to) {
    if (moving || to === index || to < 0 || to >= panels.length) return;
    alignStage();
    const previous = panels[index];
    const direction = Math.sign(to - index);
    index = to;
    update();
    if (reduceMotion.matches || !previous.animate) return;

    moving = true;
    previous.classList.add("is-exiting");
    const timing = { duration: 635, easing: "cubic-bezier(.25,.7,.22,1)" };
    const outgoing = previous.animate([
      { transform: "translateY(0)", opacity: 1 },
      { transform: `translateY(${direction * -32}%)`, opacity: .44 },
    ], timing);
    const incoming = panels[index].animate([
      { transform: `translateY(${direction * 100}%)` },
      { transform: "translateY(0)" },
    ], timing);
    Promise.allSettled([outgoing.finished, incoming.finished]).then(() => {
      previous.classList.remove("is-exiting");
      moving = false;
    });
  }

  function canMove(direction) {
    return index + direction >= 0 && index + direction < panels.length;
  }

  function interactive(target) {
    return target instanceof Element && Boolean(target.closest("input, button, select, textarea, a, summary, video[controls]"));
  }

  function withinStage() {
    const rect = stage.getBoundingClientRect();
    const viewport = window.visualViewport?.height ?? innerHeight;
    return rect.top <= 30 && rect.bottom >= Math.min(viewport, rect.height) - 40;
  }

  function alignStage() {
    const offset = stage.getBoundingClientRect().top;
    if (Math.abs(offset) > 1) scrollBy({ top: offset, behavior: "instant" });
  }

  stage.addEventListener("wheel", (event) => {
    if (event.ctrlKey || Math.abs(event.deltaX) > Math.abs(event.deltaY) || interactive(event.target)) return;
    const now = performance.now();
    if (now - lastWheel > 210) {
      wheelUsed = false;
      wheelDistance = 0;
    }
    lastWheel = now;
    if (!withinStage()) return;
    const direction = Math.sign(event.deltaY);
    if (!direction || (!wheelUsed && !moving && !canMove(direction))) return;
    event.preventDefault();
    if (wheelUsed || moving) return;
    wheelDistance += event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? innerHeight : 1);
    if (Math.abs(wheelDistance) < 32) return;
    wheelUsed = true;
    go(index + Math.sign(wheelDistance));
  }, { passive: false });

  stage.addEventListener("touchstart", (event) => {
    if (event.touches.length !== 1 || interactive(event.target) || !withinStage()) return;
    const point = event.touches[0];
    touch = { x: point.clientX, y: point.clientY, captured: false, moved: false };
  }, { passive: true });

  stage.addEventListener("touchmove", (event) => {
    if (!touch || event.touches.length !== 1) return;
    const point = event.touches[0];
    const dx = touch.x - point.clientX;
    const dy = touch.y - point.clientY;
    if (!touch.captured) {
      if (Math.abs(dx) > Math.abs(dy) + 4) {
        touch = undefined;
        return;
      }
      if (!dy || (!moving && !canMove(Math.sign(dy)))) return;
      touch.captured = true;
    }
    if (event.cancelable) event.preventDefault();
    if (touch.moved || Math.abs(dy) < 48) return;
    touch.moved = true;
    go(index + Math.sign(dy));
  }, { passive: false });

  for (const event of ["touchend", "touchcancel"]) {
    stage.addEventListener(event, () => { touch = undefined; }, { passive: true });
  }

  back.addEventListener("click", () => go(index - 1));
  next.addEventListener("click", () => go(index + 1));
  stage.addEventListener("keydown", (event) => {
    if (interactive(event.target)) return;
    const direction = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (!direction || !canMove(direction)) return;
    event.preventDefault();
    go(index + direction);
  });
  stage.classList.add("immersive-ready");
  update();
  return go;
}

const storyStage = document.querySelector(".story-stage");
const storyPanels = [...storyStage.querySelectorAll(".story-visual")];
let activeStory = 0;
let storyInView = false;
function syncStoryVideo() {
  storyPanels.forEach((panel, index) => {
    const clip = panel.querySelector("video");
    if (!clip) return;
    if (index === activeStory && storyInView && !reduceMotion.matches) clip.play().catch(() => {});
    else clip.pause();
  });
}
mountImmersiveStage(storyStage, storyPanels, "chapter", (index) => {
  activeStory = index;
  storyStage.querySelector(".story-meter span").style.transform = `scaleX(${(index + 1) / storyPanels.length})`;
  syncStoryVideo();
});
new IntersectionObserver(([entry]) => {
  storyInView = entry.isIntersecting;
  syncStoryVideo();
}, { threshold: .35 }).observe(storyStage);
reduceMotion.addEventListener("change", syncStoryVideo);

const atmosStage = document.querySelector(".atmospheres");
const atmosPanels = [...atmosStage.querySelectorAll(".atmos-panel")];
const atmosThumbs = [...atmosStage.querySelectorAll("[data-atmos-index]")];
const selectAtmosphere = mountImmersiveStage(atmosStage, atmosPanels, "atmos", (index) => {
  atmosThumbs.forEach((button, i) => button.setAttribute("aria-pressed", String(i === index)));
});
atmosThumbs.forEach((button, i) => button.addEventListener("click", () => selectAtmosphere(i)));

const eqBands = [...document.querySelectorAll("[data-band]")];
const eqPlay = document.querySelector("#eq-play");
const eqGraph = [];
let audioContext;

async function enableEqualizer() {
  if (!audioContext) {
    audioContext = new AudioContext();
    const source = audioContext.createMediaElementSource(playback);
    let previous = source;
    for (const band of eqBands) {
      const filter = audioContext.createBiquadFilter();
      filter.type = "peaking";
      filter.frequency.value = Number(band.dataset.band);
      filter.gain.value = Number(band.value);
      previous.connect(filter);
      eqGraph.push(filter);
      previous = filter;
    }
    previous.connect(audioContext.destination);
  }
  await audioContext.resume();
}
eqPlay.addEventListener("click", async () => {
  if (!playback.paused) {
    playback.pause();
    return;
  }
  try {
    await enableEqualizer();
    await playback.play();
  } catch {
    audioState.textContent = messages.audioError;
  }
});
for (const event of ["play", "pause", "ended"]) playback.addEventListener(event, () => {
  eqPlay.textContent = playback.paused || playback.ended
    ? (english ? "Play sample" : "Reproducir muestra")
    : (english ? "Pause sample" : "Pausar muestra");
});
eqBands.forEach((band, index) => band.addEventListener("input", () => {
  if (eqGraph[index]) eqGraph[index].gain.value = Number(band.value);
  band.setAttribute("aria-valuetext", `${band.value} dB`);
}));
document.querySelector("#eq-reset").addEventListener("click", () => {
  eqBands.forEach((band) => {
    band.value = 0;
    band.dispatchEvent(new Event("input"));
  });
});
document.querySelector("[data-jam]").addEventListener("click", () => {
  const code = document.querySelector("#jam-code");
  code.hidden = !code.hidden;
});

const faqFilm = document.querySelector(".faq-film");
const faqSlides = [...faqFilm.querySelectorAll(".faq-slide")];
const faqControls = document.querySelector(".faq-controls");
let faqIndex = 0;
function showFaqPosition(index) {
  if (index === faqIndex && !faqControls.hidden && faqControls.querySelector(".faq-position").textContent) return;
  faqIndex = index;
  faqControls.querySelector(".faq-position").textContent = `${formatIndex(index + 1)} / ${formatIndex(faqSlides.length)}`;
  faqControls.querySelector('[data-faq="-1"]').disabled = index === 0;
  faqControls.querySelector('[data-faq="1"]').disabled = index === faqSlides.length - 1;
}
function moveFaq(direction) {
  const next = Math.max(0, Math.min(faqSlides.length - 1, faqIndex + direction));
  faqFilm.scrollTo({ left: faqSlides[next].offsetLeft, behavior: reduceMotion.matches ? "instant" : "smooth" });
}
faqControls.hidden = false;
showFaqPosition(0);
faqControls.addEventListener("click", (event) => {
  const button = event.target.closest("[data-faq]");
  if (button) moveFaq(Number(button.dataset.faq));
});
faqFilm.addEventListener("keydown", (event) => {
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  event.preventDefault();
  moveFaq(event.key === "ArrowRight" ? 1 : -1);
});
faqFilm.addEventListener("scroll", () => {
  const index = Math.round(faqFilm.scrollLeft / Math.max(1, faqFilm.clientWidth));
  showFaqPosition(Math.min(index, faqSlides.length - 1));
}, { passive: true });

const drawer = document.querySelector(".shell-drawer");
const drawerTitle = drawer.querySelector("h2");
const drawerBody = drawer.querySelector(".shell-drawer-content");
const copy = (es, en) => english ? en : es;
const scrollBehavior = () => reduceMotion.matches ? "instant" : "smooth";
let lyricRows = [];
let lyricTrack;
let lyricsIndex = -2;

function showDrawer(title) {
  drawer.dataset.view = "";
  drawerTitle.textContent = title;
  drawerBody.replaceChildren();
  if (!drawer.open) drawer.showModal();
  return drawerBody;
}

function openStyles() {
  const body = showDrawer(copy("Estilo del reproductor", "Player style"));
  body.className = "shell-drawer-content shell-models";
  skins.forEach((skin, index) => {
    const control = document.createElement("button");
    const image = new Image();
    image.src = new URL(`skins/${skin.file}.webp`, assetRoot);
    image.alt = "";
    control.append(image, skin.name);
    control.type = "button";
    control.setAttribute("aria-pressed", String(index === activeSkin));
    control.addEventListener("click", () => {
      drawer.close();
      moveShell(index, Math.sign(index - activeSkin));
    });
    body.append(control);
  });
}
function openDeckPanel(name) {
  document.querySelector(".mix").open = true;
  const button = panelButtons.find((control) => control.dataset.deckPanel === name);
  if (button.getAttribute("aria-expanded") !== "true") button.click();
  button.focus({ preventScroll: true });
  button.scrollIntoView({ block: "center", behavior: scrollBehavior() });
}

function markLyric() {
  if (drawer.dataset.view !== "lyrics" || !drawer.open || !lyricRows.length) return;
  const current = lyricRows.findIndex(({ start, end }) => playback.currentTime >= start && playback.currentTime < end);
  if (current === lyricsIndex) return;
  lyricRows[lyricsIndex]?.node.classList.remove("is-current");
  lyricsIndex = current;
  if (current < 0) return;
  const node = lyricRows[current].node;
  node.classList.add("is-current");
  drawerBody.scrollTo({ top: node.offsetTop - drawerBody.offsetTop - drawerBody.clientHeight / 2 + node.offsetHeight / 2, behavior: scrollBehavior() });
}

async function showLyrics() {
  const track = tracks[trackIndex];
  const body = showDrawer(copy("Letra", "Lyrics"));
  const heading = document.createElement("strong");
  heading.textContent = track.querySelector("strong").textContent;
  body.className = "shell-drawer-content shell-lyrics";
  body.append(heading);
  lyricRows = [];
  lyricsIndex = -2;
  drawer.dataset.view = "lyrics";
  lyricTrack = track;
  if (track.dataset.track !== "la-donna-e-mobile") {
    body.append(document.createElement("p"));
    body.lastElementChild.textContent = copy("Pista instrumental", "Instrumental track");
    return;
  }
  try {
    const response = await fetch(new URL("classical/rigoletto-cues.json", assetRoot));
    if (!response.ok) throw new Error("Lyrics unavailable");
    const lines = await response.json();
    if (!drawer.open || drawer.dataset.view !== "lyrics" || lyricTrack !== track) return;
    lyricRows = lines.map(([start, end, text]) => {
      const node = document.createElement("button");
      node.type = "button";
      node.textContent = text;
      node.addEventListener("click", () => { if (Number.isFinite(playback.duration)) playback.currentTime = start; });
      body.append(node);
      return { start, end, node };
    });
    markLyric();
  } catch {
    if (drawer.dataset.view === "lyrics" && lyricTrack === track) body.append(copy("Letra no disponible", "Lyrics unavailable"));
  }
}

function adjustVolume(delta) {
  deckVolume.value = Math.max(0, Math.min(100, Number(deckVolume.value) + delta));
  deckVolume.dispatchEvent(new Event("input"));
}

function runShellKey(action) {
  if (action === "prev" || action === "next") {
    selectTrack((trackIndex + (action === "prev" ? -1 : 1) + tracks.length) % tracks.length);
  } else if (action === "up" || action === "down") {
    adjustVolume(action === "up" ? 6 : -6);
  } else if (action === "option" || action === "scene") {
    openDeckPanel(action === "option" ? "deck-queue" : "deck-atmospheres");
  } else if (action === "lyrics") {
    showLyrics();
  } else if (action === "src") {
    const body = showDrawer(copy("Fuente de audio", "Audio source"));
    body.className = "shell-drawer-content";
    const info = document.createElement("p");
    info.textContent = copy("Archivo MP3 de la colección de la demo", "MP3 from the demo collection");
    const link = deckDownload.cloneNode(true);
    link.removeAttribute("id");
    body.append(info, link);
  } else {
    const target = document.querySelector(action === "home" ? "#inicio" : ".deck-now");
    target.scrollIntoView({ block: "start", behavior: scrollBehavior() });
  }
}

let rotary;
function rotaryAngle(target, event) {
  const rect = target.closest(".player-device").querySelector(".wheel-play").getBoundingClientRect();
  return Math.atan2(event.clientY - rect.top - rect.height / 2, event.clientX - rect.left - rect.width / 2);
}
for (const unit of [device, galleryDevice]) {
  unit.addEventListener("pointerdown", (event) => {
    const key = event.target.closest("[data-shell-key]");
    if (!key || !["prev", "next", "up", "down"].includes(key.dataset.shellKey)) return;
    rotary = { id: event.pointerId, key, angle: rotaryAngle(key, event), moved: false, delta: 0 };
    key.setPointerCapture(event.pointerId);
  });
  unit.addEventListener("pointermove", (event) => {
    if (rotary?.id !== event.pointerId) return;
    const angle = rotaryAngle(rotary.key, event);
    const change = angle - rotary.angle;
    rotary.angle = angle;
    rotary.delta += Math.atan2(Math.sin(change), Math.cos(change));
    if (Math.abs(rotary.delta) < .19) return;
    adjustVolume(rotary.delta > 0 ? 2 : -2);
    rotary.delta = 0;
    rotary.moved = true;
  });
  unit.addEventListener("pointercancel", () => { rotary = undefined; });
  unit.addEventListener("pointerup", () => { setTimeout(() => { rotary = undefined; }, 0); });
}
galleryDevice.addEventListener("click", (event) => {
  if (rotary?.moved && event.target.closest("[data-shell-key]")) event.stopImmediatePropagation();
}, true);
device.addEventListener("click", (event) => {
  const key = event.target.closest("[data-shell-key]");
  if (key && !rotary?.moved) runShellKey(key.dataset.shellKey);
});
playback.addEventListener("timeupdate", () => {
  if (drawer.dataset.view === "lyrics" && drawer.open && lyricTrack !== tracks[trackIndex]) showLyrics();
  markLyric();
});

document.querySelectorAll("[data-deck-action]").forEach((button) => {
  button.addEventListener("click", () => runShellKey(button.dataset.deckAction));
});

for (const unit of [device, galleryDevice]) {
  unit.querySelector("progress").addEventListener("click", (event) => {
    if (!Number.isFinite(playback.duration)) return;
    const rail = event.currentTarget.getBoundingClientRect();
    const fraction = Math.max(0, Math.min(1, (event.clientX - rail.left) / rail.width));
    playback.currentTime = fraction * playback.duration;
  });
}

document.querySelector(".deck-shuffle").addEventListener("click", () => lcdShuffle.click());
const deckRepeat = document.querySelector(".deck-repeat");
deckRepeat.addEventListener("click", () => {
  playback.loop = !playback.loop;
  deckRepeat.setAttribute("aria-pressed", String(playback.loop));
});

// The interactive deck remains available without WebGL.
const studioFigure = galleryStage.closest("figure");
const stage3d = document.createElement("div");
stage3d.className = "studio-view";
stage3d.hidden = true;
stage3d.innerHTML = '<canvas></canvas><label>360° <input type="range" min="-180" max="180" value="-24"></label>';
const surface = stage3d.querySelector("canvas");
const rotateRange = stage3d.querySelector("input");
rotateRange.setAttribute("aria-label", english ? "Rotate player" : "Girar reproductor");
const switchView = document.createElement("button");
switchView.className = "studio-switch";
switchView.textContent = english ? "Explore in 3D" : "Explorar en 3D";
studioFigure.prepend(switchView,stage3d);
let renderShell, loadedSrc;
async function loadShell(){
  const src = playerPhoto.src;
  if (src === loadedSrc) return;
  loadedSrc = src;
  try {
    renderShell ??= (await import(new URL("3d/viewer.js",assetRoot))).studio(surface,assetRoot,rotateRange);
    await renderShell(skins[activeSkin].file,src);
    surface.setAttribute("aria-label",playerPhoto.alt);
  } catch {
    loadedSrc = null;
    viewMode(false);
    switchView.textContent = english ? "3D unavailable · Retry" : "3D no disponible · Reintentar";
  }
}
function viewMode(is3d){
  galleryStage.hidden = is3d;
  stage3d.hidden = !is3d;
  switchView.textContent = is3d ? (english ? "Use player" : "Usar reproductor") : (english ? "Explore in 3D" : "Explorar en 3D");
  if (is3d) loadShell();
}
switchView.onclick = () => viewMode(stage3d.hidden);
let skinTimer;
new MutationObserver(()=>{clearTimeout(skinTimer);skinTimer=setTimeout(()=>{if(!stage3d.hidden)loadShell()},120)}).observe(playerPhoto,{attributes:true,attributeFilter:["src"]});
const nearby = new IntersectionObserver(([entry])=>{
 if(!entry.isIntersecting)return;
 nearby.disconnect();
 if(!navigator.connection?.saveData && document.createElement("canvas").getContext("webgl2"))viewMode(true);
},{rootMargin:"150px"});
nearby.observe(studioFigure);
const explore = document.createElement("a");
explore.href="#reproductores";
explore.className="explore-link";
explore.textContent = english ? "Explore the 8 players in 3D ↓" : "Explora los 8 reproductores en 3D ↓";
document.querySelector(".hero-copy").append(explore);

// Pixel overlays use the original scenes, without resampling the artwork.
const still = matchMedia("(prefers-reduced-motion: reduce)");
const layers = new Set();
let timer;
function schedulePixels(){
 clearInterval(timer);
 if(still.matches || document.hidden || !layers.size)return;
 timer=setInterval(()=>{
  const t=performance.now()/1000;
  for(const layer of layers){
   const host=layer.parentElement;
   if(host.matches(".atmos-panel,.story-visual") && !host.classList.contains("is-current"))continue;
   const ctx=layer.getContext("2d"),w=layer.width,h=layer.height;
   ctx.clearRect(0,0,w,h);
   const scene=layer.dataset.effect;
   if(scene==="beach_boardwalk"){
    const x=w*(.5+.28*Math.sin(t*.4)),y=h*.49;
    const haze=ctx.createRadialGradient(x,y,0,x,y,w*.5);
    haze.addColorStop(0,"#93ceff29");haze.addColorStop(1,"#93ceff00");
    ctx.fillStyle=haze;ctx.fillRect(0,0,w,h);
   }
   for(let i=0;i<(scene==="rain"?w*.68:w*.16);i++){
    const u=(i*.618034)%1,v=((i+2)*.754877)%1;
    const glow=.5+.5*Math.sin(t*(1+i%4)+i*17);
    if(scene==="rain"){
     const y=Math.floor((v*h+t*(55+i%8*13))%(h+12));
     const x=Math.floor((u*w-y*.14+w)%w);
     ctx.fillStyle=i%3?"#aedfff33":"#b7dcff60";
     ctx.fillRect(x,y,1,3+i%5);
     if(i%3===0)ctx.fillRect(x-1,y+7,1,3);
    } else if(scene==="beach_boardwalk"){
     ctx.fillStyle="rgba(175,226,255,"+glow*.46+")";
     ctx.fillRect(Math.floor(u*w+Math.sin(t+i)*4),Math.floor((.48+v*.35)*h),2+i%5,1);
    } else {
     const club=scene==="club_arcade";
     ctx.fillStyle=club?(i%2?"#83f8ff":"#ff76eb"):"#ffdb88";
     ctx.globalAlpha=glow*.75;
     ctx.fillRect(Math.floor(u*w+Math.sin(t+i)*3),Math.floor((v*h-t*(club?6:2)+h*100000)%h),i%3?1:2,2);
     ctx.globalAlpha=1;
    }
   }
  }
 },65);
}
const monitorLayers=new IntersectionObserver(entries=>{
 for(const e of entries)e.isIntersecting?layers.add(e.target):layers.delete(e.target);
 schedulePixels();
});
const sizeLayers=new ResizeObserver(entries=>{
 for(const {target,contentRect} of entries){
  target.width=Math.ceil(contentRect.width/3);target.height=Math.ceil(contentRect.height/3);
 }
});
function ambient(host,effect){
 const layer=document.createElement("canvas");
 layer.className="ambient";layer.setAttribute("aria-hidden","true");
 layer.dataset.effect=effect;host.append(layer);
 monitorLayers.observe(layer);sizeLayers.observe(layer);
 return layer;
}
const moods=["rain","plaza","beach_boardwalk","club_arcade"];
ambient(document.querySelector(".hero"),"rain");
const deckWeather=ambient(deck,"rain");
deckScenes.forEach(b=>b.addEventListener("click",()=>deckWeather.dataset.effect=b.dataset.previewScene));
atmosPanels.forEach((el,i)=>ambient(el,moods[i]));
document.querySelectorAll(".story-visual").forEach(el=>ambient(el,moods.find(m=>el.style.cssText.includes(m+".webp"))));
still.addEventListener("change",schedulePixels);
document.addEventListener("visibilitychange",schedulePixels);
const navToggle = document.querySelector(".nav-toggle");
function expandMenu(expanded) {
  navToggle.setAttribute("aria-expanded", String(expanded));
}
navToggle.onclick = () => expandMenu(navToggle.getAttribute("aria-expanded") !== "true");
document.querySelector("#main-nav").addEventListener("click",()=>expandMenu(false));
document.addEventListener("keydown",e=>{
 if(e.key==="Escape" && navToggle.getAttribute("aria-expanded")==="true"){
   expandMenu(false);
   navToggle.focus();
 }
});
ambient(document.querySelector(".download-section"),"rain");

const shots = document.querySelector('.snaps');
if (shots) {
  const filters = shots.querySelectorAll('[data-group]');
  const screens = shots.querySelectorAll('[data-set]');
  const viewer = shots.querySelector('dialog');
  function selectGroup(active) {
    filters.forEach(button => button.setAttribute('aria-pressed', String(active === button)));
    screens.forEach(link => link.hidden = link.dataset.set !== active.dataset.group);
  }
  filters.forEach(button => button.onclick = () => selectGroup(button));
  selectGroup(filters[0]);
  screens.forEach(link => link.onclick = event => {
    if (!viewer.showModal || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    viewer.querySelector('img').src = link.href;
    viewer.querySelector('strong').textContent = link.textContent;
    viewer.setAttribute('aria-label',link.textContent);
    viewer.showModal();
  });
  viewer.onclick = () => viewer.close();
}
