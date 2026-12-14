import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { SplashScreen } from "./SplashScreen";

function stubMatchMedia(reducedMotion: boolean) {
  Object.defineProperty(window, "matchMedia", {
    writable: true,
    configurable: true,
    value: vi.fn().mockImplementation((query: string) => ({
      matches: reducedMotion && query === "(prefers-reduced-motion: reduce)",
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })),
  });
}

describe("SplashScreen", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("finishes cleanly after drawMs (1260ms) + exit fade (280ms) once initialized", () => {
    vi.useFakeTimers();
    stubMatchMedia(false);
    const onFinish = vi.fn();

    const { container } = render(
      <SplashScreen initialized={true} startingLabel="Starting..." onFinish={onFinish} />,
    );
    const root = container.querySelector(".splash-screen");
    expect(root).not.toBeNull();
    expect(root?.getAttribute("data-exiting")).toBe("false");

    act(() => {
      vi.advanceTimersByTime(1259);
    });
    expect(onFinish).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(root?.getAttribute("data-exiting")).toBe("true");
    expect(onFinish).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(280);
    });
    expect(onFinish).toHaveBeenCalledTimes(1);
  });

  it("uses 160ms draw timing when prefers-reduced-motion is enabled", () => {
    vi.useFakeTimers();
    stubMatchMedia(true);
    const onFinish = vi.fn();

    render(<SplashScreen initialized={true} startingLabel="Starting..." onFinish={onFinish} />);

    act(() => {
      vi.advanceTimersByTime(160);
    });
    expect(onFinish).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(279);
    });
    expect(onFinish).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(onFinish).toHaveBeenCalledTimes(1);
  });

  it("waits for initialized=true, shows startingLabel at 1450ms, and finishes after 280ms", () => {
    vi.useFakeTimers();
    stubMatchMedia(false);
    const onFinish = vi.fn();

    const { container, rerender } = render(
      <SplashScreen initialized={false} startingLabel="Cargando biblioteca..." onFinish={onFinish} />,
    );

    act(() => {
      vi.advanceTimersByTime(1449);
    });
    expect(screen.queryByText("Cargando biblioteca...")).toBeNull();
    expect(onFinish).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(screen.getByText("Cargando biblioteca...")).toBeTruthy();
    expect(container.querySelector(".splash-screen")?.getAttribute("data-exiting")).toBe("false");
    expect(onFinish).not.toHaveBeenCalled();

    rerender(
      <SplashScreen initialized={true} startingLabel="Cargando biblioteca..." onFinish={onFinish} />,
    );
    expect(screen.queryByText("Cargando biblioteca...")).toBeNull();
    expect(container.querySelector(".splash-screen")?.getAttribute("data-exiting")).toBe("true");
    expect(onFinish).not.toHaveBeenCalled();

    act(() => {
      vi.advanceTimersByTime(280);
    });
    expect(onFinish).toHaveBeenCalledTimes(1);
  });

  it("clears pending exit timers on unmount", () => {
    vi.useFakeTimers();
    stubMatchMedia(false);
    const onFinish = vi.fn();

    const { unmount } = render(
      <SplashScreen initialized={true} startingLabel="Starting..." onFinish={onFinish} />,
    );

    act(() => {
      vi.advanceTimersByTime(1260);
    });
    unmount();

    act(() => {
      vi.advanceTimersByTime(500);
    });
    expect(onFinish).not.toHaveBeenCalled();
  });
});
