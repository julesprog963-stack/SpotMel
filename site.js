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
  const previousSkin = activeSkin;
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
  galleryPhoto.src = picture;
  playerPhoto.alt = messages.skin(name);
  galleryPhoto.alt = playerPhoto.alt;
  skinCount.textContent = position;
  galleryCount.textContent = position;
  skinName.textContent = name;
  if (previousSkin !== index) {
    animateSwitch(device, index > previousSkin ? 18 : -18);
  }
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
    selectSkin(next);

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
    if (event.pointerType === "mouse" && index !== activeSkin) selectSkin(index);
  });
  thumbnail.addEventListener("click", () => selectSkin(index));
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
function animateSwitch(element, distance) {
  if (reduceMotion.matches || !element.animate) return;
  element.getAnimations().forEach((animation) => animation.cancel());
  element.animate(
    [{ opacity: .55, transform: `translateX(${distance}px) scale(.98)` },
      { opacity: 1, transform: "translateX(0) scale(1)" }],
    { duration: 280, easing: "cubic-bezier(.16,1,.3,1)" },
  );
}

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

const tour = document.querySelector(".feature-tour");
const tourButtons = [...tour.querySelectorAll("[data-tour]")];
const tourPanels = [...tour.querySelectorAll(".tour-panel")];
let tourIndex = 0;
const tourObserver = new IntersectionObserver(([entry]) => {
  const clip = tourPanels[tourIndex].querySelector("video");
  if (!clip) return;
  if (entry.isIntersecting && !reduceMotion.matches) clip.play().catch(() => {});
  else clip.pause();
}, { threshold: .2 });
tourObserver.observe(tour.querySelector(".tour-stage"));

tourButtons.forEach((button, index) => {
  button.addEventListener("click", () => {
    if (index === tourIndex) return;
    const previous = tourIndex;
    tourPanels[previous].querySelector("video")?.pause();
    tourPanels[previous].hidden = true;
    tourButtons[previous].setAttribute("aria-pressed", "false");
    tourIndex = index;
    const panel = tourPanels[index];
    panel.hidden = false;
    button.setAttribute("aria-pressed", "true");
    animateSwitch(panel.querySelector(".tour-phone"), index > previous ? 24 : -24);
    const clip = panel.querySelector("video");
    if (clip && !reduceMotion.matches) clip.play().catch(() => {});
  });
});
reduceMotion.addEventListener("change", () => {
  if (reduceMotion.matches) tourPanels[tourIndex].querySelector("video")?.pause();
});
