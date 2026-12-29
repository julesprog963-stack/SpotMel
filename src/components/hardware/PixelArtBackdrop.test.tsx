import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import {
  PIXEL_SCENE_ASSETS,
  PIXEL_SCENE_VIDEOS,
  PixelArtBackdrop,
  shouldAnimateBackdrop,
} from "./PixelArtBackdrop";

afterEach(() => {
  cleanup();
  delete document.documentElement.dataset.lowSpec;
  vi.restoreAllMocks();
});

describe("PixelArtBackdrop animated scenes", () => {
  it("maps every built-in scene poster to a matching local MP4 path", () => {
    const assetKeys = Object.keys(PIXEL_SCENE_ASSETS).sort();
    const videoKeys = Object.keys(PIXEL_SCENE_VIDEOS).sort();
    expect(videoKeys).toEqual(assetKeys);
    expect(videoKeys).toHaveLength(24);
    for (const key of videoKeys) {
      expect(PIXEL_SCENE_VIDEOS[key as keyof typeof PIXEL_SCENE_VIDEOS]).toBe(`/scenes/${key}.mp4`);
    }
  });

  it("gates animation correctly for preview, custom, zero opacity, lowSpec, and reducedMotion", () => {
    expect(
      shouldAnimateBackdrop({
        preview: false,
        isCustom: false,
        opacity: 55,
        lowSpec: false,
        reducedMotion: false,
      }),
    ).toBe(true);
    expect(
      shouldAnimateBackdrop({
        preview: true,
        isCustom: false,
        opacity: 55,
        lowSpec: false,
        reducedMotion: false,
      }),
    ).toBe(false);
    expect(
      shouldAnimateBackdrop({
        preview: false,
        isCustom: true,
        opacity: 55,
        lowSpec: false,
        reducedMotion: false,
      }),
    ).toBe(false);
    expect(
      shouldAnimateBackdrop({
        preview: false,
        isCustom: false,
        opacity: 0,
        lowSpec: false,
        reducedMotion: false,
      }),
    ).toBe(false);
    expect(
      shouldAnimateBackdrop({
        preview: false,
        isCustom: false,
        opacity: 55,
        lowSpec: true,
        reducedMotion: false,
      }),
    ).toBe(false);
    expect(
      shouldAnimateBackdrop({
        preview: false,
        isCustom: false,
        opacity: 55,
        lowSpec: false,
        reducedMotion: true,
      }),
    ).toBe(false);
  });

  it("renders a single video for active built-in scene and hides it on preview or lowSpec", async () => {
    const playSpy = vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue();
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});

    const { container, rerender } = render(
      <PixelArtBackdrop scene="lake" theme="nocturno" opacity={55} />,
    );
    const video = container.querySelector("video");
    expect(video).not.toBeNull();
    expect(video?.getAttribute("src")).toBe("/scenes/lake.mp4");
    expect(video?.getAttribute("data-ready")).toBe("false");
    expect(playSpy).toHaveBeenCalled();

    fireEvent.loadedData(video!);
    expect(video?.getAttribute("data-ready")).toBe("true");
    expect(container.querySelector(".pixel-ambient-mist")).toBeNull();

    // Preview never mounts a video decoder
    rerender(<PixelArtBackdrop scene="lake" theme="nocturno" opacity={55} preview />);
    expect(container.querySelector("video")).toBeNull();

    // Low-spec devices fall back to static webp poster only
    document.documentElement.dataset.lowSpec = "true";
    rerender(<PixelArtBackdrop scene="rain" theme="nocturno" opacity={55} />);
    await waitFor(() => {
      expect(container.querySelector("video")).toBeNull();
    });
    expect(container.querySelector("img")).not.toBeNull();
  });

  it("falls back cleanly to static poster if video errors", () => {
    vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue();
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});

    const { container } = render(
      <PixelArtBackdrop scene="club_laser" theme="antros" opacity={60} />,
    );
    const video = container.querySelector("video");
    expect(video).not.toBeNull();
    fireEvent.error(video!);
    expect(container.querySelector("video")).toBeNull();
    expect(container.querySelector("img")).not.toBeNull();
  });
});
