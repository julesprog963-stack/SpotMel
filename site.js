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
  { file: "atomic", name: "Atomic // 98", ratio: 0.53966, screen: [6.459, 8.534, 85.969, 30.168], wheel: [49.444, 70.433] },
  { file: "walkman", name: "Walkman Obsidian", ratio: 0.54783, screen: [7.937, 10.559, 84.127, 29.317], wheel: [50.34, 70.559] },
  { file: "cassette", name: "Tape Deck 84", ratio: 0.53571, screen: [10.538, 9.677, 81.935, 38.134], wheel: [50.753, 72.811] },
  { file: "classic", name: "Classic Silver", ratio: 0.53358, screen: [6.865, 9.646, 85.355, 29.792], wheel: [49.657, 70.941] },
  { file: "cyber", name: "Cyber Glass", ratio: 0.55607, screen: [8.94, 10.289, 82.744, 29.133], wheel: [49.895, 69.712] },
  { file: "minimal", name: "Studio Modern", ratio: 0.50451, screen: [9.396, 8.916, 83.669, 45.034], wheel: [51.454, 76.298] },
  { file: "titanium", name: "Titanium Hi-Fi", ratio: 0.5447, screen: [10.503, 9.774, 82.276, 30.036], wheel: [50.766, 70.799] },
  { file: "dmg", name: "SpotMel DMG", ratio: 0.60388, screen: [18.182, 15.823, 63.815, 26.803], wheel: [50.089, 71.151] },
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

const scenes = english ? {
  rain: ["Rainy street", "A streetlamp lights an empty street in the rain"],
  plaza: ["Town square", "A lit gazebo beneath rows of paper flags"],
  beach_boardwalk: ["Seaside boardwalk", "A seaside boardwalk with palms and streetlamps"],
  club_arcade: ["Late-night arcade", "Arcade cabinets lit in purple and blue"],
} : {
  rain: ["Calle lluviosa", "Una farola ilumina una calle vacía bajo la lluvia"],
  plaza: ["Plaza y kiosco", "Un kiosco iluminado bajo banderines de papel picado"],
  beach_boardwalk: ["Malecón nocturno", "Un malecón con palmeras y faroles junto al mar"],
  club_arcade: ["Arcade nocturno", "Máquinas arcade iluminadas por luces violetas y azules"],
};

const sceneControls = document.querySelector(".scene-options");
const scenePhoto = document.querySelector("#scene-photo");
const sceneName = document.querySelector("#scene-name");

sceneControls.hidden = false;
sceneControls.addEventListener("click", (event) => {
  const button = event.target.closest("button[data-scene]");
  if (!button || button.getAttribute("aria-pressed") === "true") return;

  const scene = button.dataset.scene;
  const [name, description] = scenes[scene];
  sceneControls.querySelector("[aria-pressed='true']").setAttribute("aria-pressed", "false");
  button.setAttribute("aria-pressed", "true");
  scenePhoto.src = new URL(`${scene}.webp`, assetRoot);
  scenePhoto.alt = description;
  sceneName.textContent = name;
});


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
  details.push("Android ARM64");
  document.querySelector("#release-info").textContent = details.join(" · ");
}

// The links in the HTML already lead to GitHub's latest release if the API is unavailable.
loadLatestRelease().catch(() => {});

const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");
const tracks = ["ode-to-joy", "twinkle", "brother-john"];
const trackPicker = document.querySelector("#track-picker");
const trackTitle = document.querySelector("#track-title");
const deckDownload = document.querySelector("#deck-download");
const deckScene = document.querySelector("#deck-scene");
const deckSeek = document.querySelector("#deck-seek");
const deckVolume = document.querySelector("#deck-volume");
playback.volume = Number(deckVolume.value) / 100;

async function selectTrack() {
  const continuePlayback = !playback.paused;
  const file = new URL(`classical/${tracks[trackPicker.selectedIndex]}.mp3`, assetRoot);
  playback.src = file;
  deckDownload.href = file;
  trackTitle.textContent = trackPicker.selectedOptions[0].text;
  deckSeek.value = progress.value = 0;
  if (continuePlayback) {
    try {
      await playback.play();
    } catch {
      audioState.textContent = messages.audioError;
    }
  }
}

trackPicker.addEventListener("change", selectTrack);
deckScene.addEventListener("change", () => {
  const artwork = new URL(`${deckScene.value}.webp`, assetRoot);
  document.querySelector(".player-display").style.setProperty("--deck-scene", `url("${artwork}")`);
});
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
  if (!event.isPrimary || event.button !== 0 || event.target.closest("button, input")) return;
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
const artists = ["Ludwig van Beethoven", english ? "Traditional French" : "Tradicional francesa", english ? "Traditional French" : "Tradicional francesa"];
const coverFiles = ["plaza", "beach_boardwalk", "rain"];
const timeLabel = (seconds) => `${Math.floor(seconds / 60)}:${formatIndex(Math.floor(seconds % 60))}`;
function updateLcd() {
  elapsed.textContent = timeLabel(playback.currentTime);
  remaining.textContent = `−${timeLabel(Number.isFinite(playback.duration) ? Math.max(0, playback.duration - playback.currentTime) : 0)}`;
  document.querySelector("#lcd-vol").textContent = `${Math.round(playback.volume * 100)}%`;
  document.querySelector("#lcd-count").textContent = `${formatIndex(trackPicker.selectedIndex + 1)} / 03`;
  document.querySelector("#lcd-artist").textContent = artists[trackPicker.selectedIndex];
  document.querySelector("#lcd-cover").src = new URL(`${coverFiles[trackPicker.selectedIndex]}.webp`, assetRoot);
  device.dataset.playing = String(!playback.paused && !playback.ended);
  syncGalleryLcd();
}
lcdShuffle.addEventListener("click", () => {
  const shuffle = lcdShuffle.getAttribute("aria-pressed") === "true";
  lcdShuffle.setAttribute("aria-pressed", String(!shuffle));
});
playback.addEventListener("ended", async () => {
  const random = lcdShuffle.getAttribute("aria-pressed") === "true";
  if (!random && trackPicker.selectedIndex === tracks.length - 1) return;
  trackPicker.selectedIndex = (trackPicker.selectedIndex + (random && Math.random() > .5 ? 2 : 1)) % tracks.length;
  await selectTrack();
  updateLcd();
  updateLike();
  playback.play().catch(() => {});
});
for (const event of ["play", "pause", "ended", "timeupdate", "volumechange", "loadedmetadata"]) playback.addEventListener(event, updateLcd);
trackPicker.addEventListener("change", () => {
  updateLcd();
  updateLike();
});
function updateLike() {
  const liked = likedTracks.has(trackPicker.selectedIndex);
  shellLike.setAttribute("aria-pressed", String(liked));
  const suffix = liked ? "_liked" : "";
  playerPhoto.src = new URL(`skins/${skins[activeSkin].file}${suffix}.webp`, assetRoot);
  galleryDevice.querySelector(".gallery-shell-photo").src = playerPhoto.src;
  galleryDevice.querySelector(".shell-like").setAttribute("aria-pressed", String(liked));
}
shellStyle.addEventListener("click", () => moveShell(wrapSkin(activeSkin + 1), 1));
shellLike.addEventListener("click", () => {
  const index = trackPicker.selectedIndex;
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
  if (button.matches('[data-mirror="lcd-shuffle"]')) {
    lcdShuffle.click();
    syncGalleryLcd();
  }
});
let galleryStart;
galleryStage.addEventListener("pointerdown", (event) => {
  if (event.isPrimary && event.button === 0 && !event.target.closest("button")) {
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

const story = document.querySelector(".scroll-story");
const chapters = [...story.querySelectorAll(".story-step")];
const visuals = [...story.querySelectorAll(".story-visual")];
const meter = story.querySelector(".story-meter span");
const stage = story.querySelector(".story-stage");
let chapter = -1;
let pendingFrame;
let inView = false;

function syncStoryVideo() {
  const clip = visuals[chapter]?.querySelector("video");
  if (!clip) return;
  if (inView && !reduceMotion.matches) clip.play().catch(() => {});
  else clip.pause();
}

function renderChapter() {
  pendingFrame = undefined;
  const layout = story.querySelector(".story-layout").getBoundingClientRect();
  const travel = Math.max(1, layout.height - stage.offsetHeight);
  const pinTop = Number.parseFloat(getComputedStyle(stage).top) || 0;
  const progress = Math.max(0, Math.min(1, (pinTop - layout.top) / travel));
  const position = progress * (chapters.length - 1);
  const next = Math.round(position);
  stage.style.setProperty("--story-drift", `${(position - next) * -40}px`);
  stage.style.setProperty("--story-angle", `${(position - next) * -14}deg`);
  meter.style.transform = `scaleX(${(position + 1) / chapters.length})`;
  if (next === chapter) return;
  const previous = chapter;
  chapter = next;
  visuals.forEach((panel, i) => {
    panel.inert = i !== next;
    panel.classList.toggle("is-current", i === next);
    chapters[i].classList.toggle("is-current", i === next);
    if (i !== next) panel.querySelector("video")?.pause();
  });
  stage.dataset.direction = next >= previous ? "forward" : "backward";
  syncStoryVideo();
}
function requestChapter() {
  if (pendingFrame === undefined) pendingFrame = requestAnimationFrame(renderChapter);
}
story.classList.add("story-ready");
addEventListener("scroll", requestChapter, { passive: true });
addEventListener("resize", requestChapter);
new IntersectionObserver(([entry]) => {
  inView = entry.isIntersecting;
  syncStoryVideo();
}, { threshold: .35 }).observe(stage);
reduceMotion.addEventListener("change", syncStoryVideo);
renderChapter();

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
