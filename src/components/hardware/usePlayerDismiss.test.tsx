import { cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { usePlayerDismiss } from "./usePlayerDismiss";

afterEach(cleanup);

describe.each(["retro", "normal"] as const)("dismiss %s player", mode => {
  function setup() {
    const close = vi.fn();
    function Sheet() {
      const { handlers, dragY, dragging } = usePlayerDismiss(mode, false, close);
      return <div {...handlers} data-offset={dragY} data-moving={dragging} />;
    }
    const node = render(<Sheet />).container.firstElementChild!;
    const touch = (y: number, x = 0) => ({ touches: [{ clientX: x, clientY: y }] });
    fireEvent.touchStart(node, touch(0));
    return { node, close, move: (y: number, x?: number) => fireEvent.touchMove(node, touch(y, x)) };
  }

  it("follows the first drag frame and clamps reversal at zero", () => {
    const { node, move, close } = setup();
    move(130);
    expect(node.getAttribute("data-offset")).toBe("130");
    move(-15);
    expect(node.getAttribute("data-offset")).toBe("0");
    fireEvent.touchEnd(node);
    expect(close).not.toHaveBeenCalled();
  });

  it("restores the sheet when the OS cancels a long drag", () => {
    const { node, move, close } = setup();
    move(165);
    fireEvent.touchCancel(node);
    expect(node.getAttribute("data-moving")).toBe("false");
    expect(node.getAttribute("data-offset")).toBe("0");
    expect(close).not.toHaveBeenCalled();
  });

  it("dismisses once on a downward swipe", () => {
    const { node, move, close } = setup();
    move(151);
    fireEvent.touchEnd(node);
    fireEvent.touchEnd(node);
    expect(close).toHaveBeenCalledTimes(1);
  });

  it("ignores horizontal gestures", () => {
    const { node, move, close } = setup();
    move(15, 60);
    move(160);
    fireEvent.touchEnd(node);
    expect(close).not.toHaveBeenCalled();
  });
});
